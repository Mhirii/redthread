//! How the same test went from run to run, and what gets slower step by step.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use redthread_core::{
    CampaignId, Millis, NearlyAllSlower, Release, ReleaseLine, ReleaseRun, RunId, SampleKind,
    SlowerByStep, Timestamp,
};

use crate::baseline::{Element, Path, Summary};
use crate::limits::{COMPARED_SAMPLES, WORSE, WORSE_TIMES};
use crate::series::is_level;

/// From so many runs on, a test has a history. An action needs as many.
const LEAST_RUNS: usize = 3;
/// The newest ones of a test.
const MOST_RUNS: usize = 12;
const MOST_TESTS: usize = 2;
const MOST_LINES: usize = 10;
const MOST_SLOWER: usize = 3;
/// In percent, of the user actions of each of two runs.
const SAME_ACTIONS: usize = 80;
/// In percent.
const SAME_USERS: u64 = 110;
/// From so many runs in a row on, something can get slower step by step.
const LEAST_STEPS: usize = 4;
/// In percent of all lines.
const NEARLY_ALL: usize = 80;

/// A run of the project, with what is stored of it.
pub struct PastRun {
    pub id: RunId,
    pub campaign: CampaignId,
    pub campaign_name: String,
    pub number: i32,
    pub name: Option<String>,
    pub scripts: Vec<String>,
    pub summary: Summary,
}

/// The level that is drawn, and the outermost user actions.
struct Known<'a> {
    run: &'a PastRun,
    at: Timestamp,
    level: usize,
    users: u64,
    actions: Vec<(&'a Path, &'a Element)>,
}

/// The tests with the newest runs, the newest first. Runs that began at the same time stay in the
/// order in which they are given.
pub fn releases(runs: &[PastRun]) -> Vec<Release> {
    let mut runs: Vec<Known> = runs.iter().filter_map(Known::new).collect();
    runs.sort_by_key(|run| run.at);
    let mut found = Vec::new();
    while let Some(newest) = runs.pop() {
        let (mut same, others): (Vec<_>, Vec<_>) =
            runs.into_iter().partition(|run| run.is_like(&newest));
        runs = others;
        same.push(newest);
        if same.len() >= LEAST_RUNS {
            let shown = same.len().saturating_sub(MOST_RUNS);
            found.push(release(&same[shown..]));
        }
        if found.len() == MOST_TESTS {
            break;
        }
    }
    found
}

impl<'a> Known<'a> {
    /// `None` without a level, or without a script.
    fn new(run: &'a PastRun) -> Option<Self> {
        let Summary { phases, elements } = &run.summary;
        let levels = phases.iter().enumerate();
        let levels = levels.filter(|(_, phase)| is_level(phase) && phase.users > 0);
        // The last one of several.
        let (level, phase) = levels.max_by_key(|(_, phase)| phase.users)?;
        let of = |is_action: bool| {
            let elements = elements.iter();
            let elements =
                elements.filter(move |(_, it)| (it.kind == SampleKind::UserAction) == is_action);
            elements.map(|(path, element)| (path, element))
        };
        let names: BTreeSet<&[String]> = of(true).map(|(path, _)| path.0.as_slice()).collect();
        let is_outermost =
            |path: &Path| (1..path.0.len()).all(|length| !names.contains(&path.0[..length]));
        let mut actions: Vec<_> = of(true).filter(|(path, _)| is_outermost(path)).collect();
        if actions.is_empty() {
            actions = of(false).collect();
        }
        (!actions.is_empty()).then_some(Self {
            run,
            at: phases.first()?.window.start(),
            level,
            users: phase.users,
            actions,
        })
    }

    fn is_like(&self, other: &Self) -> bool {
        let paths = |run: &Self| run.actions.iter().map(|it| it.0).collect::<BTreeSet<_>>();
        let (ours, theirs) = (paths(self), paths(other));
        let same = ours.intersection(&theirs).count() * 100;
        let (least, most) = (self.users.min(other.users), self.users.max(other.users));
        most * 100 <= least * SAME_USERS
            && same >= ours.len() * SAME_ACTIONS
            && same >= theirs.len() * SAME_ACTIONS
    }

    /// Its median, and how far that moves on its own.
    fn value(&self, path: &Path) -> Option<(f64, Option<f64>)> {
        let (_, element) = self.actions.iter().find(|it| it.0 == path)?;
        let part = element.parts.get(self.level)?;
        (part.worked >= COMPARED_SAMPLES).then_some((part.median, element.alone))
    }
}

struct Line<'a> {
    path: &'a Path,
    values: Vec<Option<(f64, Option<f64>)>>,
}

/// In percent, never without a first value.
fn change(from: f64, to: f64) -> f64 {
    (to / from.max(1.0) - 1.0) * 100.0
}

/// `runs` go from the oldest to the newest.
fn release(runs: &[Known]) -> Release {
    let ran: Vec<ReleaseRun> = (0..runs.len())
        .map(|at| {
            let Known { run, at: began, .. } = &runs[at];
            ReleaseRun {
                id: run.id,
                campaign: run.campaign,
                campaign_name: run.campaign_name.clone(),
                number: run.number,
                name: run.name.clone(),
                at: *began,
                has_new_script: at > 0 && runs[at - 1].run.scripts != run.scripts,
            }
        })
        .collect();
    let mut seen = BTreeSet::new();
    // In the order of the newest script.
    let paths = runs.iter().rev().flat_map(|run| &run.actions);
    let paths = paths.map(|it| it.0).filter(|path| seen.insert(*path));
    let lines = paths.map(|path| Line {
        path,
        values: runs.iter().map(|run| run.value(path)).collect(),
    });
    let mut lines: Vec<(f64, Line)> = lines
        .filter_map(|line| {
            let mut known = line.values.iter().flatten().map(|it| it.0);
            let first = known.next()?;
            let last = known.next_back()?;
            (line.values.iter().flatten().count() >= LEAST_RUNS)
                .then_some((change(first, last), line))
        })
        .collect();
    lines.sort_by(|(one, _), (other, _)| other.abs().total_cmp(&one.abs()));
    let mut slower: Vec<SlowerByStep> = lines
        .iter()
        .filter_map(|(_, line)| line.slower(&ran))
        .collect();
    slower.sort_by_key(|it| Reverse(it.percent));
    let is_nearly_all = lines.len() >= LEAST_RUNS && slower.len() * 100 >= lines.len() * NEARLY_ALL;
    let nearly_all = is_nearly_all.then(|| {
        let typical = &slower[slower.len() / 2];
        NearlyAllSlower {
            percent: typical.percent,
            since: typical.since,
            has_new_script: slower.iter().any(|it| it.has_new_script),
            is_noise_known: slower.iter().all(|it| it.is_noise_known),
        }
    });
    let more_slower = slower.len().saturating_sub(MOST_SLOWER);
    slower.truncate(MOST_SLOWER);
    let more_lines = lines.len().saturating_sub(MOST_LINES);
    lines.truncate(MOST_LINES);
    Release {
        users: runs.last().map_or(0, |run| run.users),
        runs: ran,
        lines: lines.into_iter().map(|(_, line)| line.shown()).collect(),
        more_lines,
        slower,
        more_slower,
        nearly_all,
    }
}

impl Line<'_> {
    fn shown(&self) -> ReleaseLine {
        let values = self.values.iter();
        ReleaseLine {
            names: self.path.0.clone(),
            medians: values
                .map(|it| it.map(|it| Millis(rounded(it.0))))
                .collect(),
        }
    }

    /// Over the longest stretch of runs up to the newest one in which it does.
    fn slower(&self, runs: &[ReleaseRun]) -> Option<SlowerByStep> {
        let known = self.values.iter().rev();
        let known = known.map_while(|value| *value).count();
        let from = self.values.len() - known;
        let last = (self.values.len() + 1).checked_sub(LEAST_STEPS)?;
        let start = (from..last).find(|&start| {
            let values: Vec<_> = self.values[start..].iter().flatten().copied().collect();
            is_step_by_step(&values)
        })?;
        let values: Vec<_> = self.values[start..].iter().flatten().collect();
        let (first, last) = (values.first()?, values.last()?);
        Some(SlowerByStep {
            names: self.path.0.clone(),
            medians: values.iter().map(|it| Millis(rounded(it.0))).collect(),
            percent: rounded(change(first.0, last.0)),
            since: runs[start].at,
            has_new_script: runs[start + 1..].iter().any(|run| run.has_new_script),
            is_noise_known: first.1.or(last.1).is_some(),
        })
    }
}

fn rounded(value: f64) -> u64 {
    value.round() as u64
}

/// Whether one is clearly slower than the other, so that a comparison of two runs says it.
fn is_worse(before: f64, now: f64) -> bool {
    now >= before * WORSE_TIMES && now - before >= WORSE
}

fn is_step_by_step(values: &[(f64, Option<f64>)]) -> bool {
    let (Some(first), Some(last)) = (values.first(), values.last()) else {
        return false;
    };
    let rise = last.0 - first.0;
    let alone = first.1.unwrap_or(0.0).max(last.1.unwrap_or(0.0));
    let steps: Vec<(f64, f64)> = values.windows(2).map(|it| (it[0].0, it[1].0)).collect();
    let up = steps.iter().filter(|(before, now)| now > before).count();
    is_worse(first.0, last.0)
        && rise >= first.0 * alone * 2.0
        && up * 4 >= steps.len() * 3
        && steps.last().is_some_and(|(before, now)| now > before)
        && steps.iter().all(|&(before, now)| {
            now - before <= rise / 2.0 && !is_worse(before, now) && !is_worse(now, before)
        })
}

#[cfg(test)]
mod tests {
    use redthread_core::{ElementId, Phase, PhaseKind, TimeWindow};

    use super::*;
    use crate::baseline::Part;

    const DAY: i64 = 86_400_000;

    /// A run on a day, with user actions and their medians. Each has a request in it.
    fn run(day: i64, users: u64, actions: &[(&str, f64)]) -> PastRun {
        let at = |millis| Timestamp::from_millis(day * DAY + millis);
        let phase = |kind, from, to, users| Phase {
            kind,
            window: TimeWindow::new(at(from), at(to)).unwrap(),
            users,
        };
        let element = |kind, median| {
            let part = |worked| Part {
                samples: worked,
                failures: 0,
                worked,
                median,
            };
            Element {
                id: ElementId(1),
                kind,
                parts: vec![part(10), part(500)],
                everything: vec![part(10), part(500)],
                alone: Some(0.05),
            }
        };
        let path = |names: &[&str]| {
            let names = names.iter().map(|&it| it.to_owned()).collect();
            (names, 0)
        };
        let elements = actions.iter().flat_map(|&(name, median)| {
            let action = element(SampleKind::UserAction, median);
            let request = element(SampleKind::Request, median);
            [
                (path(&["Shop", name]), action),
                (path(&["Shop", name, "GET"]), request),
            ]
        });
        PastRun {
            id: RunId(day as u128),
            campaign: CampaignId(day as u128 / 2),
            campaign_name: "Spring".to_owned(),
            number: 1,
            name: None,
            scripts: vec!["one".to_owned()],
            summary: Summary {
                phases: vec![
                    phase(PhaseKind::RampUp, 0, 60_000, users),
                    phase(PhaseKind::Steady, 60_000, 660_000, users),
                ],
                elements: elements.collect(),
            },
        }
    }

    const OTHERS: [(&str, f64); 4] = [
        ("Search", 120.0),
        ("Login", 90.0),
        ("Cart", 80.0),
        ("Pay", 200.0),
    ];

    fn with(checkout: f64) -> Vec<(&'static str, f64)> {
        [&[("Checkout", checkout)], &OTHERS[..]].concat()
    }

    fn history(checkout: &[f64]) -> Vec<PastRun> {
        let days = checkout.iter().zip(1..);
        days.map(|(&median, day)| run(day, 800, &with(median)))
            .collect()
    }

    fn ids(release: &Release) -> Vec<u128> {
        release.runs.iter().map(|run| run.id.0).collect()
    }

    const SLOWER: [f64; 5] = [410.0, 440.0, 480.0, 520.0, 570.0];

    #[test]
    fn runs_of_one_test_stand_in_the_order_in_which_they_ran() {
        let mut runs = history(&SLOWER);
        runs.reverse();
        runs.swap(0, 2);
        // Twice the users, and other user actions.
        runs.push(run(6, 1_600, &with(400.0)));
        runs.push(run(7, 800, &[("Export", 90.0), ("Search", 90.0)]));
        let [one] = &releases(&runs)[..] else {
            panic!("not one test");
        };
        assert_eq!(ids(one), [1, 2, 3, 4, 5]);
        assert_eq!((one.users, one.lines.len()), (800, 5));
        // Only the outermost ones, and the one that changed most first.
        assert_eq!(one.lines[0].names, ["Shop", "Checkout"]);
        assert_eq!(
            one.lines[0].medians,
            [410, 440, 480, 520, 570].map(|it| Some(Millis(it)))
        );
        assert_eq!(releases(&runs[..2]), []);
    }

    #[test]
    fn a_script_that_changed_a_little_stays_the_same_test() {
        let mut runs = history(&[400.0; 4]);
        runs[2] = run(3, 850, &[&with(400.0)[..], &[("Refund", 70.0)]].concat());
        runs[2].scripts = vec!["two".to_owned()];
        runs[3].scripts = vec!["two".to_owned()];
        let found = releases(&runs);
        let changed: Vec<bool> = found[0].runs.iter().map(|it| it.has_new_script).collect();
        assert_eq!(changed, [false, false, true, false]);
        // It is only in one of them.
        assert_eq!(found[0].lines.len(), 5);
        // Too few of its samples worked.
        runs[0].summary.elements[0].1.parts[1].worked = 199;
        let found = releases(&runs);
        let mut lines = found[0].lines.iter();
        let checkout = lines.find(|it| it.names[1] == "Checkout").unwrap();
        assert_eq!(checkout.medians[0], None);
    }

    #[test]
    fn the_two_tests_with_the_newest_runs_show() {
        let of = |from: i64, users| {
            let days = from..from + 3;
            days.map(move |day| run(day, users, &with(400.0)))
        };
        let runs: Vec<PastRun> = of(1, 100).chain(of(10, 300)).chain(of(20, 900)).collect();
        let users: Vec<u64> = releases(&runs).iter().map(|it| it.users).collect();
        assert_eq!(users, [900, 300]);
        let runs: Vec<PastRun> = (1..=14).map(|day| run(day, 100, &with(400.0))).collect();
        assert_eq!(ids(&releases(&runs)[0]), (3..=14).collect::<Vec<_>>());
    }

    #[test]
    fn small_steps_that_add_up_are_named() {
        let slower = |medians: &[f64], alone: Option<f64>| {
            let mut runs = history(medians);
            for run in &mut runs {
                run.summary.elements[0].1.alone = alone;
            }
            let found = releases(&runs).remove(0);
            found.slower.into_iter().next()
        };
        let known = Some(0.05);
        let one = slower(&SLOWER, known).unwrap();
        assert_eq!((one.percent, one.is_noise_known), (39, true));
        assert_eq!(one.medians, [410, 440, 480, 520, 570].map(Millis));
        assert_eq!(one.since, Timestamp::from_millis(DAY));
        // One step says it already, or the last one goes down again.
        assert_eq!(slower(&[410.0, 415.0, 405.0, 412.0, 570.0], known), None);
        assert_eq!(slower(&[410.0, 480.0, 560.0, 640.0, 600.0], known), None);
        assert_eq!(slower(&SLOWER[..3], known), None);
        // Before it only went up and down.
        let later = [&[500.0, 420.0], &SLOWER[..]].concat();
        assert_eq!(slower(&later, known).unwrap().medians.len(), 6);
        assert_eq!(slower(&SLOWER, Some(0.25)), None);
        assert!(!slower(&SLOWER, None).unwrap().is_noise_known);
    }

    #[test]
    fn one_sentence_stands_for_nearly_all() {
        let day = |day: i64, more: f64| {
            let actions: Vec<_> = with(400.0)
                .iter()
                .map(|&(name, median)| (name, (median + 200.0) * more))
                .collect();
            run(day, 800, &actions)
        };
        let runs = [(1, 1.0), (2, 1.08), (3, 1.16), (4, 1.24)].map(|(at, more)| day(at, more));
        let found = releases(&runs).remove(0);
        assert_eq!((found.slower.len(), found.more_slower), (3, 2));
        assert_eq!(found.nearly_all.unwrap().percent, 24);
        assert_eq!(releases(&history(&SLOWER))[0].nearly_all, None);
    }
}
