//! A run against the baseline.

use std::collections::{BTreeMap, HashMap};

use redthread_core::{
    AgainstBaseline, Amount, AsAWhole, Breaks, Cascades, Course, Difference, ElementId, Incident,
    Measure, Percentile, Phase, PhaseKind, SampleKind, SampleOf, Sign, TimeWindow,
};
use redthread_script::Script;
use serde::{Deserialize, Serialize};

use crate::incidents::{attributed, share, time};
use crate::left_out::is_left_out;
use crate::limits::{
    COMPARED_SAMPLES, MEDIAN, MORE_ERRORS, NOISE_LEVEL, NOISE_PARTS, NOISE_SAMPLES, WHOLE_LITTLE,
    WHOLE_MOVED, WHOLE_REQUESTS, WHOLE_SAME, WORSE, WORSE_TIMES,
};
use crate::series::{Bucket, Grid, Series, Times, is_level};
use crate::{Error, Run};

/// Names from the thread group down, and which one of those with the same names. An ID changes with
/// every edit of the script.
pub(crate) type Path = (Vec<String>, usize);

/// What two runs are compared by. It is stored, and one that can't be read any more counts as none.
#[derive(Serialize, Deserialize)]
pub struct Summary {
    pub(crate) phases: Vec<Phase>,
    /// In the order of the script.
    pub(crate) elements: Vec<(Path, Element)>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Element {
    pub id: ElementId,
    pub kind: SampleKind,
    /// One for each phase, without the time that is left out.
    pub parts: Vec<Part>,
    /// The same with all of the run, which incidents go by.
    pub everything: Vec<Part>,
    /// How far its median moves on its own, as a share of the lowest one.
    #[serde(default)]
    pub alone: Option<f64>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Part {
    pub samples: u64,
    /// Without those that go back to another failure.
    pub failures: u64,
    pub worked: u64,
    /// Of the samples that worked, in milliseconds.
    pub median: f64,
}

impl Run {
    /// `left_out` is on whole buckets, as the result says it.
    pub async fn summary(
        &self,
        script: &Script,
        phases: &[Phase],
        cascades: &Cascades,
        left_out: &[TimeWindow],
    ) -> Result<Summary, Error> {
        let mut found: HashMap<ElementId, Element> = HashMap::new();
        let median = Percentile::new(MEDIAN).ok();
        if let (Some(span), Some(median)) = (self.span(), median) {
            let grid = Grid::new(span, phases);
            let attributed = attributed(&grid, cascades, |_| true);
            let level = longest_level(&grid, phases, left_out);
            let each = |series: Series| {
                let SampleOf::Element(id) = series.of else {
                    return;
                };
                let part = |phase, left_out: &[TimeWindow]| {
                    let counts =
                        |at| grid.phases[at] == Some(phase) && !is_left_out(left_out, grid.at(at));
                    let buckets = series.buckets.iter().enumerate();
                    let buckets = buckets.filter(|(at, _)| counts(*at));
                    let elsewhere = |at| attributed.get(&(id, at)).copied().unwrap_or(0);
                    let own =
                        |(at, one): (usize, &Bucket)| one.failures.saturating_sub(elsewhere(at));
                    let worked = Times::of(buckets.clone().map(|(_, one)| &one.worked));
                    Part {
                        samples: buckets.clone().map(|(_, one)| one.samples()).sum(),
                        failures: buckets.map(own).sum(),
                        worked: worked.samples,
                        median: worked.percentile(median),
                    }
                };
                let parts = |left_out: &[TimeWindow]| -> Vec<Part> {
                    (0..phases.len()).map(|at| part(at, left_out)).collect()
                };
                let everything = parts(&[]);
                let element = Element {
                    id,
                    kind: series.kind,
                    parts: if left_out.is_empty() {
                        everything.clone()
                    } else {
                        parts(left_out)
                    },
                    everything,
                    alone: moved_alone(&series, &level, median),
                };
                found.insert(id, element);
            };
            self.each_series(&grid, each).await?;
        }
        let mut names: HashMap<ElementId, Vec<String>> = HashMap::new();
        let mut same: HashMap<Vec<String>, usize> = HashMap::new();
        let mut elements = Vec::new();
        // What is around an element comes before it.
        for one in &script.elements {
            let around = one.parent.and_then(|parent| names.get(&parent));
            let mut path = around.cloned().unwrap_or_default();
            path.push(one.name.clone());
            names.insert(one.id, path.clone());
            if let Some(element) = found.remove(&one.id) {
                let nth = same.entry(path.clone()).or_default();
                elements.push(((path, *nth), element));
                *nth += 1;
            }
        }
        Ok(Summary {
            phases: phases.to_vec(),
            elements,
        })
    }
}

impl Summary {
    /// Every phase against the same one of the baseline. Only incidents also go by the time that is
    /// left out, in both runs.
    pub fn against(&self, baseline: &Self) -> AgainstBaseline {
        let users = |phases: &[Phase]| phases.iter().map(|one| one.users).max().unwrap_or(0);
        let others: BTreeMap<&Path, &Element> = (baseline.elements.iter())
            .map(|(path, element)| (path, element))
            .collect();
        let (mut differences, mut incidents) = (Vec::new(), Vec::new());
        for (at, phase) in self.phases.iter().enumerate() {
            let Some(other) = same_phase(&baseline.phases, &self.phases, at) else {
                continue;
            };
            let mut found = Vec::new();
            for (path, element) in &self.elements {
                if let Some(before) = others.get(path) {
                    let shown = element.differences(
                        at,
                        (element.parts[at], before.parts[other]),
                        before.alone,
                    );
                    differences.extend(shown.into_iter().map(|(difference, _)| difference));
                    let (now, before) = (element.everything[at], before.everything[other]);
                    found.extend(element.differences(at, (now, before), None));
                }
            }
            incidents.extend(incident(at, phase, &found));
        }
        let is_compared = |(path, element): &(Path, Element), at: usize| {
            let same = same_phase(&baseline.phases, &self.phases, at);
            let parts = others.get(path).zip(same);
            parts.is_some_and(|(other, same)| is_enough(element.parts[at], other.parts[same]))
        };
        let as_a_whole = self.as_a_whole(baseline, &others);
        if as_a_whole.is_some() {
            for one in &mut differences {
                one.moved_alone = None;
            }
        }
        let phases = 0..self.phases.len();
        let in_any = |one: &&(Path, Element)| phases.clone().any(|at| is_compared(one, at));
        let has_any = |at: &usize| self.elements.iter().any(|one| is_compared(one, *at));
        AgainstBaseline {
            users: users(&self.phases),
            baseline_users: users(&baseline.phases),
            compared: self.elements.iter().filter(in_any).count(),
            elements: self.elements.len(),
            phases: phases.clone().filter(has_any).collect(),
            differences,
            incidents,
            noise: baseline.noise().filter(|_| as_a_whole.is_none()),
            as_a_whole,
        }
    }

    /// By the median of each request, in the phase with the most of its samples in both runs.
    fn as_a_whole(&self, baseline: &Self, others: &BTreeMap<&Path, &Element>) -> Option<AsAWhole> {
        let same: Vec<(usize, usize)> = (0..self.phases.len())
            .filter_map(|at| Some((at, same_phase(&baseline.phases, &self.phases, at)?)))
            .collect();
        let requests = self.elements.iter();
        let requests = requests.filter(|(_, one)| one.kind == SampleKind::Request);
        // Above 1 it is slower.
        let times = requests.filter_map(|(path, element)| {
            let before = others.get(path)?;
            let parts = same.iter();
            let parts = parts.map(|&(at, other)| (element.parts[at], before.parts[other]));
            let samples = |(now, before): &(Part, Part)| now.worked.min(before.worked);
            let most = parts.max_by_key(samples)?;
            let (now, before) = most;
            let is_known =
                samples(&most) >= COMPARED_SAMPLES && now.median > 0.0 && before.median > 0.0;
            // A few milliseconds are no change, however fast it is.
            let is_moved = (now.median - before.median).abs() >= WORSE;
            is_known.then_some(if is_moved {
                now.median / before.median
            } else {
                1.0
            })
        });
        let times: Vec<f64> = times.collect();
        if times.len() < WHOLE_REQUESTS {
            return None;
        }
        let nearly_all = |is_it: &dyn Fn(f64) -> bool| {
            let count = times.iter().filter(|times| is_it(**times)).count();
            count * 100 >= times.len() * WHOLE_SAME
        };
        if nearly_all(&|times| times > 1.0 + WHOLE_LITTLE) {
            return Some(AsAWhole::Slower);
        }
        if nearly_all(&|times| times * (1.0 + WHOLE_LITTLE) < 1.0) {
            return Some(AsAWhole::Faster);
        }
        let mut moved: Vec<f64> = times.iter().map(|one| one.max(1.0 / one) - 1.0).collect();
        moved.sort_unstable_by(f64::total_cmp);
        let typical = moved.get((moved.len() - 1) / 2)?;
        (*typical > WHOLE_MOVED).then_some(AsAWhole::Mixed)
    }

    /// The middle one of all requests. User actions hold their requests.
    fn noise(&self) -> Option<u32> {
        let requests = self.elements.iter().map(|(_, one)| one);
        let requests = requests.filter(|one| one.kind == SampleKind::Request);
        let mut moved: Vec<f64> = requests.filter_map(|one| one.alone).collect();
        moved.sort_unstable_by(f64::total_cmp);
        moved.get(moved.len() / 2).copied().map(percent)
    }
}

/// Never less than it is.
fn percent(share: f64) -> u32 {
    (share * 100.0).ceil() as u32
}

/// The buckets of the longest level that counts, or none when it is too short.
fn longest_level(grid: &Grid, phases: &[Phase], left_out: &[TimeWindow]) -> Vec<usize> {
    let levels = (0..phases.len()).filter(|at| is_level(&phases[*at]));
    let buckets = levels.map(|level| {
        let counts =
            |at: &usize| grid.phases[*at] == Some(level) && !is_left_out(left_out, grid.at(*at));
        (0..grid.buckets).filter(counts).collect::<Vec<_>>()
    });
    let longest = buckets.max_by_key(Vec::len);
    longest
        .filter(|level| level.len() >= NOISE_LEVEL)
        .unwrap_or_default()
}

/// Between equal parts of a level. `None` when one of them has too few samples.
fn moved_alone(series: &Series, level: &[usize], median: Percentile) -> Option<f64> {
    if level.is_empty() {
        return None;
    }
    let part = |nth: usize| {
        let (from, to) = (nth * level.len(), (nth + 1) * level.len());
        let buckets = &level[from / NOISE_PARTS..to / NOISE_PARTS];
        let times = Times::of(buckets.iter().map(|at| &series.buckets[*at].worked));
        (times.samples >= NOISE_SAMPLES).then(|| times.percentile(median))
    };
    let medians = (0..NOISE_PARTS).map(part).collect::<Option<Vec<f64>>>()?;
    let lowest = medians.iter().copied().reduce(f64::min)?;
    let highest = medians.iter().copied().reduce(f64::max)?;
    (lowest > 0.0).then_some(highest / lowest - 1.0)
}

impl Element {
    /// What is clearly better or worse in a phase, with its samples there. `alone` is how far the
    /// median moves in the baseline.
    fn differences(
        &self,
        phase: usize,
        (part, before): (Part, Part),
        alone: Option<f64>,
    ) -> Vec<(Difference, Part)> {
        let (low, high) = (
            part.median.min(before.median),
            part.median.max(before.median),
        );
        let is_less = |alone: &f64| high < low * (1.0 + alone);
        let alone = alone.filter(is_less).map(percent);
        let difference = |measure, before, now, is_better| {
            let difference = Difference {
                of: SampleOf::Element(self.id),
                kind: self.kind,
                measure,
                phase,
                before,
                now,
                is_better,
                moved_alone: alone.filter(|_| measure != Measure::Errors),
            };
            (difference, part)
        };
        let is_worse = worse(part, before).into_iter().flatten();
        let is_worse =
            is_worse.map(|(measure, before, now)| difference(measure, before, now, false));
        // Better is what would be worse the other way round.
        let is_better = worse(before, part).into_iter().flatten();
        let is_better =
            is_better.map(|(measure, now, before)| difference(measure, before, now, true));
        is_worse.chain(is_better).collect()
    }
}

/// `None` when nothing in the phase is worse.
fn incident(at: usize, phase: &Phase, found: &[(Difference, Part)]) -> Option<Incident> {
    let worse = found.iter().filter(|(one, _)| !one.is_better);
    let worse: Vec<&(Difference, Part)> = worse.collect();
    let signal = worse.iter().map(|(one, _)| one.measure.signal()).min()?;
    let samples = |of_requests: bool| -> u64 {
        let of_kind = worse.iter().filter(|(one, _)| {
            let is_request = one.kind != SampleKind::UserAction;
            one.measure.signal() == signal && is_request == of_requests
        });
        let samples = of_kind.map(|(one, part)| match one.measure {
            Measure::Errors => part.failures,
            _ => part.samples,
        });
        samples.sum()
    };
    let sign = |one: &Difference| Sign {
        of: one.of.clone(),
        measure: one.measure,
        window: phase.window,
        normal: one.before,
        worst: one.now,
        whole_level: false,
        whole_test: false,
    };
    Some(Incident {
        signal,
        course: Course::Shift,
        breaks: Breaks::Nothing,
        window: phase.window,
        ramp: None,
        phases: vec![at],
        samples: match samples(true) {
            0 => samples(false),
            requests => requests,
        },
        signs: worse.iter().map(|(one, _)| sign(one)).collect(),
        timeouts: Vec::new(),
        codes: Vec::new(),
        consequences: BTreeMap::new(),
        began: None,
    })
}

/// The first ramp-up is compared with the first ramp-up, the second step with the second step. A
/// single level is one, whatever it is called.
fn same_phase(baseline: &[Phase], phases: &[Phase], at: usize) -> Option<usize> {
    let kind = |phase: &Phase| match phase.kind {
        PhaseKind::Steady => PhaseKind::Step,
        kind => kind,
    };
    let wanted = kind(&phases[at]);
    let nth = phases[..at]
        .iter()
        .filter(|one| kind(one) == wanted)
        .count();
    let same = baseline.iter().enumerate();
    let mut same = same.filter(|(_, one)| kind(one) == wanted);
    same.nth(nth).map(|(at, _)| at)
}

type Worse = (Measure, Amount, Amount);

fn is_enough(part: Part, before: Part) -> bool {
    part.samples.min(before.samples) >= COMPARED_SAMPLES
}

/// The error rate and the median, where they are worse.
fn worse(part: Part, before: Part) -> [Option<Worse>; 2] {
    let rate = |part: Part| part.failures as f64 / part.samples as f64;
    let errors = (is_enough(part, before) && rate(part) >= rate(before) + MORE_ERRORS)
        .then(|| (Measure::Errors, share(rate(before)), share(rate(part))));
    let is_enough = part.worked.min(before.worked) >= COMPARED_SAMPLES;
    let limit = (before.median * WORSE_TIMES).max(before.median + WORSE);
    let median = Percentile::new(MEDIAN).ok().map(Measure::Percentile);
    let slower = median
        .filter(|_| is_enough && part.median >= limit)
        .map(|measure| (measure, time(before.median), time(part.median)));
    [errors, slower]
}
