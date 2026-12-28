//! A run against the baseline.

use std::collections::{BTreeMap, HashMap};

use redthread_core::{
    AgainstBaseline, Amount, Breaks, Cascades, Course, ElementId, Incident, Measure, Percentile,
    Phase, PhaseKind, SampleKind, SampleOf, Sign,
};
use redthread_script::Script;

use crate::incidents::{attributed, share, time};
use crate::limits::{COMPARED_SAMPLES, MEDIAN, MORE_ERRORS, WORSE, WORSE_TIMES};
use crate::series::{Bucket, Grid, Series, Times};
use crate::{Error, Run};

/// Names from the thread group down, and which one of those with the same names. An ID changes with
/// every edit of the script.
type Path = (Vec<String>, usize);

/// What two runs are compared by.
pub struct Summary {
    phases: Vec<Phase>,
    /// In the order of the script.
    elements: Vec<(Path, Element)>,
}

struct Element {
    id: ElementId,
    kind: SampleKind,
    /// One for each phase.
    parts: Vec<Part>,
}

#[derive(Clone, Copy)]
struct Part {
    samples: u64,
    /// Without those that go back to another failure.
    failures: u64,
    worked: u64,
    /// Of the samples that worked, in milliseconds.
    median: f64,
}

impl Run {
    pub async fn summary(
        &self,
        script: &Script,
        phases: &[Phase],
        cascades: &Cascades,
    ) -> Result<Summary, Error> {
        let mut found: HashMap<ElementId, Element> = HashMap::new();
        let median = Percentile::new(MEDIAN).ok();
        if let (Some(span), Some(median)) = (self.span(), median) {
            let grid = Grid::new(span, phases);
            let attributed = attributed(&grid, cascades, |_| true);
            let each = |series: Series| {
                let SampleOf::Element(id) = series.of else {
                    return;
                };
                let part = |phase| {
                    let buckets = series.buckets.iter().enumerate();
                    let buckets = buckets.filter(|(at, _)| grid.phases[*at] == Some(phase));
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
                let element = Element {
                    id,
                    kind: series.kind,
                    parts: (0..phases.len()).map(part).collect(),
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
    /// Every phase against the same one of the baseline.
    pub fn against(&self, baseline: &Self) -> AgainstBaseline {
        let users = |phases: &[Phase]| phases.iter().map(|one| one.users).max().unwrap_or(0);
        let others: BTreeMap<&Path, &Element> = (baseline.elements.iter())
            .map(|(path, element)| (path, element))
            .collect();
        let incident = |(at, phase): (usize, &Phase)| {
            let other = same_phase(&baseline.phases, &self.phases, at)?;
            let worse = self.elements.iter().flat_map(|(path, element)| {
                let before = others.get(path).map(|element| element.parts[other]);
                let part = element.parts[at];
                let signs = before.map_or([None, None], |before| worse(part, before));
                let sign = move |(measure, normal, worst)| Sign {
                    of: SampleOf::Element(element.id),
                    measure,
                    window: phase.window,
                    normal,
                    worst,
                };
                let signs = signs.into_iter().flatten().map(sign);
                signs.map(move |sign| (sign, element.kind, part))
            });
            let worse: Vec<_> = worse.collect();
            let signal = worse.iter().map(|(sign, ..)| sign.measure.signal()).min()?;
            let requests = |wanted: bool| -> u64 {
                let of_kind = worse.iter().filter(|(sign, kind, _)| {
                    let is_request = *kind != SampleKind::UserAction;
                    sign.measure.signal() == signal && is_request == wanted
                });
                let samples = of_kind.map(|(sign, _, part)| match sign.measure {
                    Measure::Errors => part.failures,
                    _ => part.samples,
                });
                samples.sum()
            };
            Some(Incident {
                signal,
                course: Course::Shift,
                breaks: Breaks::Nothing,
                window: phase.window,
                ramp: None,
                phases: vec![at],
                samples: match requests(true) {
                    0 => requests(false),
                    requests => requests,
                },
                signs: worse.into_iter().map(|(sign, ..)| sign).collect(),
                consequences: BTreeMap::new(),
            })
        };
        let is_compared = |(path, element): &(Path, Element), at: usize| {
            let same = same_phase(&baseline.phases, &self.phases, at);
            let parts = others.get(path).zip(same);
            parts.is_some_and(|(other, same)| is_enough(element.parts[at], other.parts[same]))
        };
        let phases = 0..self.phases.len();
        let in_any = |one: &&(Path, Element)| phases.clone().any(|at| is_compared(one, at));
        let has_any = |at: &usize| self.elements.iter().any(|one| is_compared(one, *at));
        AgainstBaseline {
            users: users(&self.phases),
            baseline_users: users(&baseline.phases),
            compared: self.elements.iter().filter(in_any).count(),
            elements: self.elements.len(),
            phases: phases.clone().filter(has_any).collect(),
            incidents: (self.phases.iter().enumerate())
                .filter_map(incident)
                .collect(),
        }
    }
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
