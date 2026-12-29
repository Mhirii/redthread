//! The highest load at which a run still kept its limits, and what broke first above it.

use redthread_core::{
    AnalysisResult, Broke, Capacity, Course, GroupedBy, HeldLoad, HowItBroke, Incident, Judged,
    MeasuredPhase, NamedElement, Outcome, PhaseKind, SampleKind, SampleOf, Seen, Signal,
    TimeWindow, WhyUnknown,
};

use crate::result::times_over;

/// Levels whose users differ by no more than this, in percent, are one load.
const SAME: u64 = 5;
/// What ends this shortly before a level still lasted until its end, in milliseconds. What begins
/// this shortly before it belongs to the next one, because incidents start on whole windows.
const NEAR_THE_END: i64 = 60_000;

/// What happened on a level.
enum Went {
    Kept,
    Bad(HowItBroke, Vec<(u64, SampleOf)>),
    /// Too little was measured.
    Unknown,
}

struct Level {
    load: HeldLoad,
    went: Went,
}

/// `is_held` says whether the users really stayed on a level. `None` without phases.
pub(crate) fn capacity(result: &AnalysisResult, is_held: bool) -> Option<Capacity> {
    if result.phases.is_empty() {
        return None;
    }
    let unknown = |why| Some(Capacity::Unknown { why });
    if result.own_failures_decide {
        return unknown(WhyUnknown::LoadGenerator);
    }
    // Without users in the results, the phases can still have those that were planned.
    if result.load.is_none() || result.phases.iter().all(|it| it.phase.users == 0) {
        return unknown(WhyUnknown::NoUsers);
    }
    let levels = levels(&result.phases);
    if !is_held || levels.is_empty() {
        return unknown(WhyUnknown::NoLevel);
    }
    let judged = match (&result.judged, result.grouped_by) {
        (Some(_), GroupedBy::Label) => return unknown(WhyUnknown::NoScript),
        (judged, _) => judged.as_ref(),
    };
    let levels: Vec<Level> = levels
        .into_iter()
        .map(|at| Level::new(result, judged, at))
        .collect();
    let loads = loads(levels);
    Some(match judged {
        Some(_) => answer(&loads),
        None => Capacity::WithoutLimits {
            highest: loads.last()?.load,
        },
    })
}

/// The positions of the levels up to the last one near the most users. What comes on the way down
/// can still suffer from before.
fn levels(phases: &[MeasuredPhase]) -> Vec<usize> {
    let is_level = |at: &usize| {
        let phase = &phases[*at].phase;
        matches!(phase.kind, PhaseKind::Steady | PhaseKind::Step) && phase.users > 0
    };
    let mut levels: Vec<usize> = (0..phases.len()).filter(is_level).collect();
    let users = |at: usize| phases[at].phase.users;
    let most = levels.iter().map(|&at| users(at)).max().unwrap_or(0);
    let is_near = |&at: &usize| users(at) * 100 >= most * (100 - SAME);
    levels.truncate(levels.iter().rposition(is_near).map_or(0, |last| last + 1));
    levels
}

/// From the fewest users to the most, those with about the same users as one. It is as bad as the
/// worst of them.
fn loads(mut levels: Vec<Level>) -> Vec<Level> {
    levels.sort_by_key(|level| level.load.users);
    let mut loads: Vec<Level> = Vec::new();
    for level in levels {
        match loads.last_mut() {
            Some(load) if level.load.users * 100 <= load.load.users * (100 + SAME) => {
                load.join(level);
            }
            _ => loads.push(level),
        }
    }
    loads
}

impl Level {
    fn new(result: &AnalysisResult, judged: Option<&Judged>, at: usize) -> Self {
        let phase = &result.phases[at];
        let requests = phase.figures.iter();
        let requests = requests.filter(|it| it.kind != SampleKind::UserAction);
        let (samples, length) = requests.fold((0_u64, 0_u64), |(samples, length), it| {
            (samples + it.samples, length.max(it.length.0))
        });
        let throughput = (samples > 0 && length > 0).then(|| samples * 1_000_000 / length);
        let mut checked = Checked::default();
        if let Some(judged) = judged {
            checked = Checked::new(judged, at);
        }
        let load = HeldLoad {
            users: phase.phase.users,
            throughput,
            unchecked: checked.missing,
        };
        let window = phase.phase.window;
        let went = if checked.over.is_empty() {
            unsteady(result, judged, window).unwrap_or(
                if checked.kept > 0 && checked.missing <= checked.kept {
                    Went::Kept
                } else {
                    Went::Unknown
                },
            )
        } else {
            Went::Bad(HowItBroke::OverLimit, checked.over)
        };
        Self { load, went }
    }

    /// The users stay those of the one with the fewest.
    fn join(&mut self, other: Self) {
        self.went = match (std::mem::replace(&mut self.went, Went::Unknown), other.went) {
            (Went::Bad(how, mut of), Went::Bad(other, more)) => {
                // A broken limit says more than what was detected.
                if how == other {
                    of.extend(more);
                    Went::Bad(how, of)
                } else if other == HowItBroke::OverLimit {
                    Went::Bad(other, more)
                } else {
                    Went::Bad(how, of)
                }
            }
            (bad @ Went::Bad(..), _) | (_, bad @ Went::Bad(..)) => bad,
            (Went::Unknown, Went::Kept) => {
                let users = self.load.users;
                self.load = HeldLoad {
                    users,
                    ..other.load
                };
                Went::Kept
            }
            (went, _) => went,
        };
    }

    fn broke(&self) -> Option<Broke> {
        let Went::Bad(how, of) = &self.went else {
            return None;
        };
        let mut worst: Vec<&(u64, SampleOf)> = of.iter().collect();
        worst.sort_by_key(|(times, _)| std::cmp::Reverse(*times));
        let mut of: Vec<SampleOf> = Vec::new();
        for (_, one) in worst {
            if !of.contains(one) {
                of.push(one.clone());
            }
        }
        Some(Broke {
            users: self.load.users,
            how: *how,
            of,
        })
    }

    fn is_kept(&self) -> bool {
        matches!(self.went, Went::Kept)
    }
}

/// The limits on one level.
#[derive(Default)]
struct Checked {
    kept: usize,
    /// Too few samples, or none.
    missing: usize,
    /// With how many times the limit it was, in thousandths.
    over: Vec<(u64, SampleOf)>,
}

impl Checked {
    fn new(judged: &Judged, at: usize) -> Self {
        let mut checked = Self {
            missing: judged.verdicts.without_samples.len(),
            ..Self::default()
        };
        for verdict in &judged.verdicts.verdicts {
            match verdict.phases.get(at).and_then(Option::as_ref) {
                Some(check) if check.outcome == Outcome::Broken => {
                    let times = times_over(verdict.limit, check);
                    checked
                        .over
                        .push((times, SampleOf::Element(verdict.element)));
                }
                Some(check) if check.outcome == Outcome::Kept => checked.kept += 1,
                _ => checked.missing += 1,
            }
        }
        checked
    }
}

/// What was detected until the end of a level, without a broken limit.
fn unsteady(result: &AnalysisResult, judged: Option<&Judged>, level: TimeWindow) -> Option<Went> {
    let incidents = judged.iter().flat_map(|it| &it.detected.incidents);
    let lasted = |it: &&Incident| {
        it.course == Course::Shift
            && it.signal != Signal::Throughput
            && is_in(it.window, level)
            && it.window.end().as_millis() + NEAR_THE_END > level.end().as_millis()
            && !is_mostly_left_out(it.window, &result.left_out)
    };
    let lasting: Vec<&Incident> = incidents.filter(lasted).collect();
    if !lasting.is_empty() {
        let signs = lasting.iter().flat_map(|it| {
            // What gave the incident its name comes first.
            let is_main = |main: bool| {
                let signs = it.signs.iter();
                signs.filter(move |sign| (sign.measure.signal() == it.signal) == main)
            };
            is_main(true).chain(is_main(false))
        });
        let signs = signs.filter(|sign| sign.measure.signal() != Signal::Throughput);
        let of = signs.map(|sign| (0, around(&sign.of, &result.elements)));
        return Some(Went::Bad(HowItBroke::UntilTheEnd, of.collect()));
    }
    let drift = result.clues.iter().find_map(|clue| match &clue.seen {
        Seen::Drift { of, window, .. }
            if is_in(*window, level) && !is_mostly_left_out(*window, &result.left_out) =>
        {
            Some(around(of, &result.elements))
        }
        _ => None,
    })?;
    Some(Went::Bad(HowItBroke::Drift, vec![(0, drift)]))
}

/// In milliseconds.
fn overlap(one: TimeWindow, other: TimeWindow) -> i64 {
    let start = one.start().max(other.start()).as_millis();
    let end = one.end().min(other.end()).as_millis();
    (end - start).max(0)
}

/// For more than its last moments.
fn is_in(window: TimeWindow, level: TimeWindow) -> bool {
    let half = overlap(level, level) / 2;
    overlap(window, level) > half.min(NEAR_THE_END)
}

fn is_mostly_left_out(window: TimeWindow, left_out: &[TimeWindow]) -> bool {
    let out: i64 = left_out.iter().map(|it| overlap(*it, window)).sum();
    out * 2 > window.end().as_millis() - window.start().as_millis()
}

/// The user action around a request says more than the request.
fn around(of: &SampleOf, elements: &[NamedElement]) -> SampleOf {
    let SampleOf::Element(id) = of else {
        return of.clone();
    };
    let Some(at) = elements.iter().position(|it| it.id == *id) else {
        return of.clone();
    };
    // Each element comes after what it is in.
    let mut before = elements[..=at].iter().rev();
    let action = before.find(|it| it.is_transaction && elements[at].names.starts_with(&it.names));
    action.map_or_else(|| of.clone(), |it| SampleOf::Element(it.id))
}

/// `loads` go from the fewest users to the most.
fn answer(loads: &[Level]) -> Capacity {
    let bad = loads.iter().enumerate();
    let bad = bad
        .filter_map(|(at, load)| Some((at, load.broke()?)))
        .next();
    let below = bad.as_ref().map_or(loads, |(at, _)| &loads[..*at]);
    let kept = below.iter().rposition(Level::is_kept);
    let again = |at: usize| {
        let mut above = loads[at..].iter();
        above.find(|it| it.is_kept()).map(|it| it.load.users)
    };
    match (kept, bad) {
        (Some(kept), Some((at, broke))) => Capacity::UpTo {
            kept: loads[kept].load,
            broke,
            kept_again: again(at),
        },
        (Some(kept), None) => Capacity::AtLeast {
            kept: loads[kept].load,
            is_highest: kept + 1 == loads.len(),
        },
        (None, Some((at, broke))) => Capacity::NotAt {
            broke,
            is_lowest: at == 0,
            kept_again: again(at),
        },
        (None, None) => Capacity::Unknown {
            why: WhyUnknown::TooFewSamples,
        },
    }
}

#[cfg(test)]
mod tests {
    use redthread_core::*;

    use super::capacity;

    const PAY: ElementId = ElementId(1);
    const SEARCH: ElementId = ElementId(2);
    const MINUTE: i64 = 60_000;

    /// What a limit of Pay and one of Search came to on a level, in milliseconds. Both may take
    /// 1,000, and `None` has too few samples.
    type Checks = [Option<u64>; 2];
    const FAST: Checks = [Some(500), Some(500)];
    const SLOW: Checks = [Some(2_000), Some(500)];
    const FEW: Checks = [None, None];

    fn window(from: i64, to: i64) -> TimeWindow {
        let at = |minute| Timestamp::from_millis(minute * MINUTE);
        TimeWindow::new(at(from), at(to)).unwrap()
    }

    fn named(id: ElementId, name: &str) -> NamedElement {
        NamedElement {
            id,
            names: vec!["Users".to_owned(), name.to_owned()],
            is_transaction: true,
        }
    }

    /// Levels of 10 minutes, one after the other, with as many requests per second as users.
    fn run(levels: &[(u64, Checks)]) -> AnalysisResult {
        let phases = levels.iter().enumerate().map(|(at, (users, _))| {
            let at = i64::try_from(at).unwrap();
            let figures = |kind| Figures {
                of: SampleOf::Element(PAY),
                kind,
                samples: users * 600,
                failures: 0,
                consequences: 0,
                total: Millis(0),
                length: Millis(600_000),
                percentiles: [].into(),
            };
            MeasuredPhase {
                phase: Phase {
                    kind: PhaseKind::Step,
                    window: window(at * 10, at * 10 + 10),
                    users: *users,
                },
                figures: vec![
                    figures(SampleKind::Request),
                    figures(SampleKind::UserAction),
                ],
            }
        });
        let check = |millis: Option<u64>| {
            let outcome = match millis {
                Some(millis) if millis > 1_000 => Outcome::Broken,
                Some(_) => Outcome::Kept,
                None => Outcome::TooFew,
            };
            LimitCheck {
                samples: 100,
                measured: Amount::Time {
                    millis: Millis(millis.unwrap_or(0)),
                },
                outcome,
            }
        };
        let verdict = |place: usize, element| SlaVerdict {
            element,
            limit: Limit::Average(Millis(1_000)),
            run: check(None),
            phases: levels
                .iter()
                .map(|(_, checks)| Some(check(checks[place])))
                .collect(),
        };
        AnalysisResult {
            grouped_by: GroupedBy::Script,
            source: PhaseSource::Plan,
            phases: phases.collect(),
            edges: Edges::Guessed,
            guess: Vec::new(),
            left_out: Vec::new(),
            figures: Vec::new(),
            own_failures: 0,
            own_failures_decide: false,
            main: None,
            judged: Some(Judged {
                verdicts: SlaVerdicts {
                    verdicts: vec![verdict(0, PAY), verdict(1, SEARCH)],
                    without_samples: Vec::new(),
                    unknown: Vec::new(),
                },
                detected: Detected::default(),
                against: None,
            }),
            elements: vec![named(PAY, "Pay"), named(SEARCH, "Search")],
            scenarios: Vec::new(),
            clues: Vec::new(),
            recorded: None,
            time_split: Vec::new(),
            load: Some(RunLoad {
                generators: 1,
                counted_once: false,
                planned: None,
                most_users: 1,
                without_request: None,
            }),
            capacity: None,
        }
    }

    fn of(levels: &[(u64, Checks)]) -> Capacity {
        capacity(&run(levels), true).unwrap()
    }

    fn held(users: u64) -> HeldLoad {
        HeldLoad {
            users,
            throughput: Some(users * 1_000),
            unchecked: 0,
        }
    }

    fn broke(users: u64, how: HowItBroke, of: &[ElementId]) -> Broke {
        let of = of.iter().map(|id| SampleOf::Element(*id));
        Broke {
            users,
            how,
            of: of.collect(),
        }
    }

    fn unknown(why: WhyUnknown) -> Option<Capacity> {
        Some(Capacity::Unknown { why })
    }

    #[test]
    fn the_last_load_before_a_broken_limit_is_the_answer() {
        let over = |users, of: &[ElementId]| broke(users, HowItBroke::OverLimit, of);
        let steps = [(200, FAST), (400, FAST), (600, FAST), (800, SLOW)];
        let up_to = |users, broke, kept_again| Capacity::UpTo {
            kept: held(users),
            broke,
            kept_again,
        };
        assert_eq!(of(&steps), up_to(600, over(800, &[PAY]), None));
        // The one furthest over comes first.
        let both = [Some(1_100), Some(3_000)];
        assert_eq!(
            of(&[(200, FAST), (400, both)]),
            up_to(200, over(400, &[SEARCH, PAY]), None)
        );
        // A higher one never raises it.
        assert_eq!(
            of(&[(200, FAST), (400, SLOW), (600, FAST)]),
            up_to(200, over(400, &[PAY]), Some(600))
        );
        // About the same users are one load, as bad as the worst of them.
        assert_eq!(
            of(&[(200, FAST), (500, FAST), (510, SLOW)]),
            up_to(200, over(500, &[PAY]), None)
        );
    }

    #[test]
    fn a_load_that_was_kept_everywhere_may_not_be_the_most() {
        let at_least = |users, is_highest| Capacity::AtLeast {
            kept: held(users),
            is_highest,
        };
        assert_eq!(of(&[(500, FAST)]), at_least(500, true));
        // What comes on the way down can still suffer from before.
        assert_eq!(
            of(&[(100, FAST), (500, FAST), (100, SLOW)]),
            at_least(500, true)
        );
        assert_eq!(of(&[(100, FAST), (500, FEW)]), at_least(100, false));
        let mut half = held(500);
        half.unchecked = 1;
        let one = of(&[(500, [Some(500), None])]);
        assert_eq!(
            one,
            Capacity::AtLeast {
                kept: half,
                is_highest: true
            }
        );
    }

    #[test]
    fn a_broken_lowest_load_names_none_that_was_kept() {
        let not_at = |users, is_lowest, kept_again| Capacity::NotAt {
            broke: broke(users, HowItBroke::OverLimit, &[PAY]),
            is_lowest,
            kept_again,
        };
        assert_eq!(of(&[(500, SLOW)]), not_at(500, true, None));
        assert_eq!(
            of(&[(500, SLOW), (900, FAST)]),
            not_at(500, true, Some(900))
        );
        assert_eq!(of(&[(100, FEW), (500, SLOW)]), not_at(500, false, None));
    }

    #[test]
    fn a_level_with_trouble_until_its_end_is_not_the_answer() {
        let sign = |measure| Sign {
            of: SampleOf::Element(SEARCH),
            measure,
            window: window(14, 20),
            normal: Amount::Time { millis: Millis(1) },
            worst: Amount::Time { millis: Millis(9) },
            whole_level: false,
            whole_test: false,
        };
        let incident = |course, signal, measure| Incident {
            signal,
            course,
            breaks: Breaks::Nothing,
            window: window(14, 20),
            ramp: None,
            phases: vec![1],
            signs: vec![sign(measure)],
            timeouts: Vec::new(),
            codes: Vec::new(),
            consequences: [].into(),
            began: None,
            samples: 100,
        };
        let steps = run(&[(200, FAST), (400, FAST)]);
        let with = |one: Incident, left_out: &[TimeWindow]| {
            let mut result = steps.clone();
            result.left_out = left_out.to_vec();
            result.judged.as_mut().unwrap().detected.incidents = vec![one];
            capacity(&result, true).unwrap()
        };
        let slower = Measure::Percentile(Percentile::P90);
        let shift = incident(Course::Shift, Signal::Latency, slower);
        let at_400 = |how, of| Capacity::UpTo {
            kept: held(200),
            broke: broke(400, how, &[of]),
            kept_again: None,
        };
        assert_eq!(
            with(shift.clone(), &[]),
            at_400(HowItBroke::UntilTheEnd, SEARCH)
        );
        let both = Capacity::AtLeast {
            kept: held(400),
            is_highest: true,
        };
        // It began with the next load, in a window that is a little longer.
        let mut next = shift.clone();
        next.window = TimeWindow::new(
            Timestamp::from_millis(10 * MINUTE - 50_000),
            Timestamp::from_millis(20 * MINUTE),
        )
        .unwrap();
        assert_eq!(with(next, &[]), at_400(HowItBroke::UntilTheEnd, SEARCH));
        assert_eq!(with(shift, &[window(15, 20)]), both);
        let burst = incident(Course::Burst, Signal::Latency, slower);
        assert_eq!(with(burst, &[]), both);
        let fewer = incident(Course::Shift, Signal::Throughput, Measure::Throughput);
        assert_eq!(with(fewer, &[]), both);

        let mut drifts = steps.clone();
        drifts.clues = vec![Clue {
            seen: Seen::Drift {
                of: SampleOf::Element(PAY),
                from: Millis(100),
                to: Millis(200),
                window: window(10, 20),
                others: 0,
            },
            window: None,
            confidence: Confidence::Medium,
        }];
        assert_eq!(
            capacity(&drifts, true).unwrap(),
            at_400(HowItBroke::Drift, PAY)
        );
    }

    #[test]
    fn without_enough_to_judge_it_says_why() {
        let steps = run(&[(200, FAST), (400, FAST)]);
        let with = |change: fn(&mut AnalysisResult)| {
            let mut result = steps.clone();
            change(&mut result);
            capacity(&result, true)
        };
        let highest = held(400);
        assert_eq!(
            with(|it| it.judged = None),
            Some(Capacity::WithoutLimits { highest })
        );
        assert_eq!(capacity(&steps, false), unknown(WhyUnknown::NoLevel));
        assert_eq!(
            with(|it| it.grouped_by = GroupedBy::Label),
            unknown(WhyUnknown::NoScript)
        );
        assert_eq!(
            with(|it| it.own_failures_decide = true),
            unknown(WhyUnknown::LoadGenerator)
        );
        assert_eq!(with(|it| it.load = None), unknown(WhyUnknown::NoUsers));
        let nobody = |it: &mut AnalysisResult| {
            for one in &mut it.phases {
                one.phase.users = 0;
            }
        };
        assert_eq!(with(nobody), unknown(WhyUnknown::NoUsers));
        assert_eq!(Some(of(&[(500, FEW)])), unknown(WhyUnknown::TooFewSamples));
        assert_eq!(with(|it| it.phases.clear()), None);
    }
}
