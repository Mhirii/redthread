//! What went wrong and when, from signs that come at the same time.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use redthread_core::{
    Amount, Attributed, Breaks, Cascades, Cause, Course, Detected, ElementId, ElementKind,
    Incident, Limit, Limits, Measure, Millis, Note, NoteKind, Outage, Outcome, Percentile, Phase,
    PhaseKind, Ramp, Ratio, SampleKind, SampleOf, Sign, Signal, SlaVerdicts, Slas, TimeWindow,
};
use redthread_script::Script;

use crate::limits::{
    EDGE, ERROR_POINTS, ERROR_TIMES, ERRORS, FAILING, FAILURES, HIGH, HIGH_SAMPLES, HIGH_TIMES,
    IN_A_ROW, MEDIAN, MEDIAN_SAMPLES, MEDIAN_TIMES, MORE_USERS, NAMED, SHARED, SLA_SAMPLES,
    SLA_WINDOW, SLOWER, SPIKE, THROUGHPUT, WIDTHS, WINDOW,
};
use crate::run::BUCKET;
use crate::series::{Bucket, Grid, Series, Times, is_level};
use crate::slas::covered;
use crate::stretches::{Normal, stretches};
use crate::{Error, Run};

impl Run {
    /// By the rules in `docs/pipeline.md`, the most important first.
    pub async fn incidents(
        &self,
        script: &Script,
        slas: &Slas,
        phases: &[Phase],
        cascades: &Cascades,
        verdicts: &SlaVerdicts,
    ) -> Result<Detected, Error> {
        let Some(span) = self.span() else {
            return Ok(Detected::default());
        };
        let grid = Grid::new(span, phases);
        let mut finder = Finder {
            limits: covered(script, slas).into_iter().collect(),
            attributed: attributed(&grid, cascades, |_| true),
            from_outside: attributed(&grid, cascades, |one| match one.cause {
                Cause::Request(request) => !script.is_inside(request, one.element),
                Cause::Outage(_) => true,
            }),
            outages: outages(&grid, cascades),
            groups: groups(script),
            requests: HashMap::new(),
            failed: HashMap::new(),
            users: self.users(&grid, phases).await?,
            found: Vec::new(),
            phases,
            span,
            grid: &grid,
        };
        self.each_series(&grid, |series| finder.element(&series))
            .await?;
        finder.outages();
        for (group, requests) in std::mem::take(&mut finder.requests) {
            let threads = self.threads(Some(group)).await?;
            let threads = threads
                .into_iter()
                .filter_map(|(at, threads)| Some((grid.bucket(at.as_millis())?, threads)));
            finder.throughput(group, &requests, &threads.collect());
        }
        let order: HashMap<ElementId, usize> = (script.elements.iter().enumerate())
            .map(|(at, one)| (one.id, at))
            .collect();
        let broken = broken(script, verdicts);
        let mut detected = finder.detected(script, &order, cascades, &broken);
        detected.incidents.sort_by_key(|one| {
            (
                one.breaks,
                std::cmp::Reverse(one.samples),
                one.window.start(),
            )
        });
        detected.notes.sort_by_key(|one| one.window.start());
        Ok(detected)
    }

    /// The users in each bucket, or what the phase says where the results don't. 0 when nobody
    /// knows.
    async fn users(&self, grid: &Grid, phases: &[Phase]) -> Result<Vec<u64>, Error> {
        let threads = self.threads(None).await?;
        let users = |bucket: usize| {
            let phase = grid.phases[bucket].map_or(0, |phase| phases[phase].users);
            threads.get(&grid.at(bucket)).copied().unwrap_or(phase)
        };
        Ok((0..grid.buckets).map(users).collect())
    }
}

/// The failures of each element in each bucket that go back to another one.
pub(crate) fn attributed(
    grid: &Grid,
    cascades: &Cascades,
    wanted: impl Fn(&Attributed) -> bool,
) -> HashMap<(ElementId, usize), u64> {
    let mut attributed = HashMap::new();
    for one in cascades.attributed.iter().filter(|one| wanted(one)) {
        if let Some(bucket) = grid.bucket(one.at.as_millis()) {
            *attributed.entry((one.element, bucket)).or_default() += one.failures;
        }
    }
    attributed
}

fn outages(grid: &Grid, cascades: &Cascades) -> Vec<(Range<usize>, Vec<Found>)> {
    let buckets = |outage: &Outage| {
        let start = grid.bucket(outage.window.start().as_millis())?;
        let end = grid.bucket(outage.window.end().as_millis() - 1)?;
        Some((start..end + 1, Vec::new()))
    };
    cascades.outages.iter().filter_map(buckets).collect()
}

/// The thread group of each request.
fn groups(script: &Script) -> HashMap<ElementId, ElementId> {
    let mut groups: HashMap<ElementId, ElementId> = HashMap::new();
    // What is around an element comes before it.
    for one in &script.elements {
        let group = match one.kind {
            ElementKind::ThreadGroup => Some(one.id),
            _ => one.parent.and_then(|parent| groups.get(&parent).copied()),
        };
        groups.extend(group.map(|group| (one.id, group)));
    }
    groups
}

/// The elements with a limit that the whole run breaks, and all that is inside them.
fn broken(script: &Script, verdicts: &SlaVerdicts) -> HashSet<ElementId> {
    let broken = verdicts.verdicts.iter();
    let broken = broken.filter(|one| one.run.outcome == Outcome::Broken);
    let mut broken: HashSet<ElementId> = broken.map(|one| one.element).collect();
    for one in &script.elements {
        if one.parent.is_some_and(|parent| broken.contains(&parent)) {
            broken.insert(one.id);
        }
    }
    broken
}

/// The failures of a request that don't go back to another one.
struct Failed {
    /// With all samples, in each window.
    counts: Vec<(u64, u64)>,
    usual: f64,
}

/// A sign with the buckets it is in.
#[derive(Clone)]
struct Found {
    sign: Sign,
    buckets: Range<usize>,
    kind: SampleKind,
    samples: u64,
    load: Load,
}

/// Whether more users explain it.
#[derive(Clone, Copy, PartialEq)]
enum Load {
    No,
    Rises,
    /// For the step as a whole.
    Step,
}

struct Finder<'a> {
    grid: &'a Grid,
    span: TimeWindow,
    phases: &'a [Phase],
    limits: HashMap<ElementId, Limits>,
    attributed: HashMap<(ElementId, usize), u64>,
    /// Without those of a user action that go back to a request in it.
    from_outside: HashMap<(ElementId, usize), u64>,
    /// What failed in each outage.
    outages: Vec<(Range<usize>, Vec<Found>)>,
    groups: HashMap<ElementId, ElementId>,
    /// Requests of each thread group in each bucket, and how many failed.
    requests: HashMap<ElementId, Vec<(u64, u64)>>,
    /// The requests with failures.
    failed: HashMap<ElementId, Failed>,
    /// In each bucket.
    users: Vec<u64>,
    found: Vec<Found>,
}

impl Finder<'_> {
    fn element(&mut self, series: &Series) {
        if let SampleOf::Element(element) = series.of {
            if series.kind == SampleKind::Request
                && let Some(&group) = self.groups.get(&element)
            {
                let none = || vec![(0, 0); self.grid.buckets];
                let requests = self.requests.entry(group).or_insert_with(none);
                for (all, bucket) in requests.iter_mut().zip(&series.buckets) {
                    all.0 += bucket.samples();
                    all.1 += bucket.failures;
                }
            }
            if let Some(limits) = self.limits.get(&element).cloned() {
                self.slas(series, &limits);
            }
        }
        self.errors(series);
        self.latency(series, MEDIAN, MEDIAN_SAMPLES, MEDIAN_TIMES);
        self.latency(series, HIGH, HIGH_SAMPLES, HIGH_TIMES);
    }

    /// Failures that don't go back to another one, and all samples.
    fn own(&self, series: &Series, buckets: Range<usize>) -> (u64, u64) {
        Self::without(&self.attributed, series, buckets)
    }

    fn without(
        attributed: &HashMap<(ElementId, usize), u64>,
        series: &Series,
        buckets: Range<usize>,
    ) -> (u64, u64) {
        let (mut failures, mut samples) = (0, 0);
        for at in buckets {
            let bucket = &series.buckets[at];
            let elsewhere = match series.of {
                SampleOf::Element(element) => attributed.get(&(element, at)),
                SampleOf::Label(_) => None,
            };
            failures += (bucket.failures).saturating_sub(elsewhere.copied().unwrap_or(0));
            samples += bucket.samples();
        }
        (failures, samples)
    }

    fn windows(&self, width: usize) -> impl Iterator<Item = Range<usize>> + use<> {
        let buckets = self.grid.buckets;
        (0..buckets)
            .step_by(width)
            .map(move |start| start..(start + width).min(buckets))
    }

    /// What is normal in each step.
    fn normals(&self, values: &[Option<f64>], width: usize) -> Vec<Option<Normal>> {
        let of_step = |step: usize| {
            let is_in = |window| self.grid.step(window, width) == Some(step);
            Normal::of(&only(values, is_in), width)
        };
        (0..self.grid.steps()).map(of_step).collect()
    }

    /// What is normal for each window. In a ramp-down nothing is.
    fn normal_of_each(&self, values: &[Option<f64>], width: usize) -> Vec<Option<Normal>> {
        let normals = self.normals(values, width);
        let windows = 0..values.len();
        let normal = |window| normals[self.grid.step(window, width)?];
        windows.map(normal).collect()
    }

    fn latency(&mut self, series: &Series, percent: u8, fewest: u64, times: f64) {
        let Ok(percentile) = Percentile::new(percent) else {
            return;
        };
        let measured = |buckets: Range<usize>| {
            let times = Times::of(series.buckets[buckets].iter().map(|one| &one.worked));
            (times.samples >= fewest).then(|| times.percentile(percentile))
        };
        let widths = WIDTHS.into_iter().map(|width| {
            let values: Vec<_> = self.windows(width).map(measured).collect();
            (width, values)
        });
        // In most windows where it ran at all.
        let is_enough = |(width, values): &(usize, Vec<Option<f64>>)| {
            let ran = |buckets: Range<usize>| {
                let mut buckets = series.buckets[buckets].iter();
                buckets.any(|one| !one.worked.is_empty())
            };
            let ran = self.windows(*width).filter(|window| ran(window.clone()));
            let known = values.iter().flatten().count();
            known > 0 && known * 2 >= ran.count()
        };
        let Some((width, mut values)) = widths.into_iter().find(is_enough) else {
            return;
        };
        // What is slow can also be rare. Then a longer time counts as one window.
        let mut lengths = vec![1; values.len()];
        for length in [2, 4] {
            if length * width > WIDTHS[2] {
                continue;
            }
            for start in (0..values.len()).step_by(length) {
                let windows = start..(start + length).min(values.len());
                if values[windows.clone()].iter().any(Option::is_some) {
                    continue;
                }
                let end = (windows.end * width).min(self.grid.buckets);
                values[start] = measured(start * width..end);
                lengths[start] = windows.len();
            }
        }
        let length = |window: usize| lengths[window];
        let normals = self.normal_of_each(&values, width);
        let is_beyond = |_, value: f64, normal: Normal| {
            normal.is_far(value) && value > times * normal.middle && value > normal.middle + SLOWER
        };
        let is_off = |value, normal: Normal| normal.is_off(value);
        let found = stretches(&values, &normals, length, is_beyond, is_off);
        let mut measured = Measured {
            measure: Measure::Percentile(percentile),
            values,
            normals,
            width,
            amount: time,
        };
        // Against the best of their step, and against windows with as many users.
        let mut parts: Vec<(Range<usize>, Load)> = Vec::new();
        let mut same_users: Vec<Range<usize>> = Vec::new();
        let mut normals = measured.normals.clone();
        let mut of_users: HashMap<u64, Option<Normal>> = HashMap::new();
        for windows in found {
            if !self.has_more_users(&measured, &windows) {
                parts.push((windows, Load::No));
                continue;
            }
            for window in windows.clone() {
                let users = self.users_of(window, width);
                let normal = of_users.entry(users).or_insert_with(|| {
                    let is_same = |window| {
                        let other = self.users_of(window, width);
                        let is_up = self.grid.step(window, width).is_some();
                        is_up && !is_more(users, other) && !is_more(other, users)
                    };
                    Normal::of(&only(&measured.values, is_same), width)
                });
                normals[window] = *normal;
            }
            let inside = only(&measured.values, |window| windows.contains(&window));
            let slow = stretches(&inside, &normals, length, is_beyond, is_off);
            let length: usize = slow.iter().map(ExactSizeIterator::len).sum();
            if length * 2 >= windows.len() {
                parts.push((windows, Load::No));
            } else {
                parts.push((windows, Load::Rises));
                same_users.extend(slow);
            }
        }
        for (windows, load) in parts {
            let samples = samples(series, measured.buckets(&windows));
            self.add(series, &measured, windows, samples, load);
        }
        measured.normals = normals;
        for windows in same_users {
            let samples = samples(series, measured.buckets(&windows));
            self.add(series, &measured, windows, samples, Load::No);
        }
        if percent == MEDIAN {
            self.slower_steps(series, &measured);
        }
    }

    /// Whether there are more of them than when it was normal.
    fn has_more_users(&self, measured: &Measured, windows: &Range<usize>) -> bool {
        let mut users: Vec<u64> = windows
            .clone()
            .map(|window| self.users_of(window, measured.width))
            .collect();
        users.sort_unstable();
        let normal = measured.normals[windows.start];
        let normal = normal.map_or(0, |normal| self.users_of(normal.at, measured.width));
        normal > 0 && is_more(users[users.len() / 2], normal)
    }

    /// In the middle of a window.
    fn users_of(&self, window: usize, width: usize) -> u64 {
        let middle = window * width + width / 2;
        let last = self.users.len().saturating_sub(1);
        self.users.get(middle.min(last)).copied().unwrap_or(0)
    }

    /// Steps that are slower than the one before.
    fn slower_steps(&mut self, series: &Series, measured: &Measured) {
        let levels = self.phases.iter().enumerate();
        let levels: Vec<(usize, u64)> = levels
            .filter(|(_, phase)| is_level(phase))
            .map(|(at, phase)| (at, phase.users))
            .collect();
        let normals = self.normals(&measured.values, measured.width);
        let steps: Vec<_> = levels.into_iter().zip(normals).collect();
        for (at, two) in steps.windows(2).enumerate() {
            let &[((_, before), Some(usual)), ((level, users), Some(normal))] = two else {
                continue;
            };
            let limit = (MEDIAN_TIMES * usual.middle).max(usual.middle + SLOWER);
            let Some(buckets) = self.of_phase(level).filter(|_| normal.middle > limit) else {
                continue;
            };
            // Users don't explain what is over with at least as many of them.
            let is_over = steps[at + 2..].iter().any(|&((_, later), normal)| {
                later >= users && normal.is_some_and(|normal| normal.middle <= limit)
            });
            let load = if is_more(users, before) && !is_over {
                Load::Step
            } else {
                Load::No
            };
            let samples = samples(series, buckets.clone());
            let amounts = (time(usual.middle), time(normal.middle));
            self.push(series, measured.measure, buckets, amounts, samples, load);
        }
    }

    fn errors(&mut self, series: &Series) {
        let counts: Vec<(u64, u64)> = self
            .windows(WINDOW)
            .map(|buckets| self.own(series, buckets))
            .collect();
        let rate = |&(failures, samples): &(u64, u64)| {
            (samples > 0).then_some(failures as f64 / samples as f64)
        };
        let mut values: Vec<_> = counts.iter().map(rate).collect();
        // The best step says what is normal in all of them.
        let normals = self.normals(&values, WINDOW).into_iter().flatten();
        let best = normals.min_by(|one, other| one.middle.total_cmp(&other.middle));
        let usual = best.map_or(0.0, |best| best.middle);
        self.in_outages(series, usual);
        if let SampleOf::Element(element) = series.of
            && series.kind == SampleKind::Request
            && counts.iter().any(|(failures, _)| *failures > 0)
        {
            let counts = counts.clone();
            self.failed.insert(element, Failed { counts, usual });
        }
        if counts.iter().all(|(failures, _)| *failures < FAILURES) {
            return;
        }
        let normals = vec![best; values.len()];
        // A single failure among many isn't the start of it.
        let is_off = |value, normal: Normal| value >= ERRORS && normal.is_off(value);
        let is_beyond = |window: usize, value: f64, normal: Normal| {
            let limit = (ERROR_TIMES * normal.middle).min(normal.middle + ERROR_POINTS);
            counts[window].0 >= FAILURES && value >= ERRORS && value > limit
        };
        let mut allowed = best;
        if usual >= FAILING {
            allowed = allowed.map(|best| Normal {
                middle: 0.0,
                spread: 0.0,
                ..best
            });
            // Too few failures to count don't mean that it works again.
            for (value, (failures, _)) in values.iter_mut().zip(&counts) {
                *value = value.filter(|_| !(1..FAILURES).contains(failures));
            }
        }
        let allowed = vec![allowed; values.len()];
        let found = stretches(&values, &allowed, |_| 1, is_beyond, is_off);
        let measured = Measured {
            measure: Measure::Errors,
            values,
            normals,
            width: WINDOW,
            amount: share,
        };
        for windows in found {
            let failures = counts[windows.clone()].iter().map(|(failures, _)| failures);
            self.add(series, &measured, windows.clone(), failures.sum(), Load::No);
        }
    }

    /// Remembers what failed in each outage, with what is usual.
    fn in_outages(&mut self, series: &Series, usual: f64) {
        for at in 0..self.outages.len() {
            let buckets = self.outages[at].0.clone();
            let (failures, samples) = self.own(series, buckets.clone());
            if failures > 0 {
                let amounts = (share(usual), share(failures as f64 / samples as f64));
                let found = self.found(
                    series,
                    Measure::Errors,
                    buckets,
                    amounts,
                    failures,
                    Load::No,
                );
                self.outages[at].1.extend(found);
            }
        }
    }

    /// An outage in which no request alone has enough failures is an incident too.
    fn outages(&mut self) {
        for (buckets, failed) in std::mem::take(&mut self.outages) {
            let is_known = |one: &Found| {
                let (start, end) = (one.buckets.start, one.buckets.end);
                one.sign.measure == Measure::Errors && start < buckets.end && buckets.start < end
            };
            if !self.found.iter().any(is_known) {
                self.found.extend(failed);
            }
        }
    }

    /// Requests per second and active thread. Fewer are worse, so they count as negative.
    fn throughput(
        &mut self,
        group: ElementId,
        requests: &[(u64, u64)],
        threads: &HashMap<usize, u64>,
    ) {
        let value = |buckets: Range<usize>| {
            let (mut started, mut failed, mut active) = (0, 0, 0);
            for at in buckets.clone() {
                let phase = self.phases.get(self.grid.phases[at]?)?;
                if !is_level(phase) {
                    return None;
                }
                started += requests[at].0;
                failed += requests[at].1;
                active += threads.get(&at)?;
            }
            // A server that refuses at once gets many more requests.
            let is_mostly_failing = failed * 2 > started;
            (active > 0 && buckets.len() == WINDOW && !is_mostly_failing)
                .then(|| -(started as f64) * 1_000.0 / (active * BUCKET as u64) as f64)
        };
        let values: Vec<_> = self.windows(WINDOW).map(value).collect();
        let normals = self.normal_of_each(&values, WINDOW);
        let is_beyond = |_, value: f64, normal: Normal| {
            normal.is_far(value) && value > THROUGHPUT * normal.middle
        };
        let is_off = |value, normal: Normal| normal.is_off(value);
        let found = stretches(&values, &normals, |_| 1, is_beyond, is_off);
        let measured = Measured {
            measure: Measure::Throughput,
            values,
            normals,
            width: WINDOW,
            amount: |value| Amount::PerSecond {
                thousandths: (-value * 1_000.0).round() as u64,
            },
        };
        let series = Series {
            of: SampleOf::Element(group),
            kind: SampleKind::Unknown,
            buckets: Vec::new(),
        };
        for windows in found {
            let requests = &requests[self.within(measured.buckets(&windows))];
            let samples = requests.iter().map(|(started, _)| started).sum();
            self.add(&series, &measured, windows, samples, Load::No);
        }
    }

    fn slas(&mut self, series: &Series, limits: &Limits) {
        for limit in limits.list() {
            let value = |buckets: Range<usize>| {
                let times = Times::of(series.buckets[buckets.clone()].iter().map(|one| &one.all));
                if times.samples < SLA_SAMPLES {
                    return None;
                }
                Some(match limit {
                    Limit::Average(_) => times.average(),
                    Limit::Percentile(percentile, _) => times.percentile(percentile),
                    // Failures that go back to another one are listed there.
                    Limit::ErrorRate(_) => {
                        let (failures, samples) =
                            Self::without(&self.from_outside, series, buckets);
                        if failures < FAILURES {
                            return None;
                        }
                        failures as f64 / samples as f64
                    }
                })
            };
            let values: Vec<_> = self.windows(SLA_WINDOW).map(value).collect();
            let allowed = match limit {
                Limit::Average(limit) | Limit::Percentile(_, limit) => limit.0 as f64,
                Limit::ErrorRate(limit) => f64::from(limit.millionths()) / 1e6,
            };
            let normal = Normal {
                middle: allowed,
                spread: 0.0,
                at: 0,
            };
            let is_over = |window: &usize| values[*window].is_some_and(|value| value > allowed);
            let over: Vec<usize> = (0..values.len()).filter(is_over).collect();
            let measured = Measured {
                measure: Measure::Limit(limit),
                normals: vec![Some(normal); values.len()],
                values,
                width: SLA_WINDOW,
                amount: match limit {
                    Limit::Average(_) | Limit::Percentile(..) => time,
                    Limit::ErrorRate(_) => share,
                },
            };
            for windows in over.chunk_by(|one, next| next - one <= IN_A_ROW) {
                let windows = windows[0]..windows[windows.len() - 1] + 1;
                let buckets = self.within(measured.buckets(&windows));
                let samples = match limit {
                    Limit::ErrorRate(_) => Self::without(&self.from_outside, series, buckets).0,
                    _ => samples(series, buckets),
                };
                self.add(series, &measured, windows, samples, Load::No);
            }
        }
    }

    fn within(&self, buckets: Range<usize>) -> Range<usize> {
        buckets.start..buckets.end.min(self.grid.buckets)
    }

    fn add(
        &mut self,
        series: &Series,
        measured: &Measured,
        windows: Range<usize>,
        samples: u64,
        load: Load,
    ) {
        let buckets = self.within(measured.buckets(&windows));
        let values = measured.values[windows.clone()].iter().flatten();
        let worst = values.copied().max_by(f64::total_cmp).unwrap_or_default();
        let normal = measured.normals[windows].iter().flatten().next();
        let normal = normal.map_or(0.0, |normal| normal.middle);
        let amounts = ((measured.amount)(normal), (measured.amount)(worst));
        self.push(series, measured.measure, buckets, amounts, samples, load);
    }

    fn push(
        &mut self,
        series: &Series,
        measure: Measure,
        buckets: Range<usize>,
        amounts: (Amount, Amount),
        samples: u64,
        load: Load,
    ) {
        let found = self.found(series, measure, buckets, amounts, samples, load);
        self.found.extend(found);
    }

    fn found(
        &self,
        series: &Series,
        measure: Measure,
        buckets: Range<usize>,
        (normal, worst): (Amount, Amount),
        samples: u64,
        load: Load,
    ) -> Option<Found> {
        let start = self.grid.at(buckets.start).max(self.span.start());
        let end = self.grid.at(buckets.end).min(self.span.end());
        let window = TimeWindow::new(start, end).ok()?;
        Some(Found {
            sign: Sign {
                of: series.of.clone(),
                measure,
                window,
                normal,
                worst,
            },
            buckets,
            kind: series.kind,
            samples,
            load,
        })
    }

    /// Whether this lasts for a whole level. Windows don't begin and end with the levels.
    fn is_whole(&self, buckets: &Range<usize>) -> bool {
        let level = |(at, phase): (usize, &Phase)| {
            let level = self.of_phase(at)?;
            Some(is_level(phase) && covers(buckets, &level))
        };
        let mut levels = self.phases.iter().enumerate().filter_map(level);
        levels.any(|is_whole| is_whole)
    }

    /// The buckets of a phase.
    fn of_phase(&self, phase: usize) -> Option<Range<usize>> {
        let is_in = |one: &Option<usize>| *one == Some(phase);
        let first = self.grid.phases.iter().position(is_in)?;
        let last = self.grid.phases.iter().rposition(is_in)?;
        Some(first..last + 1)
    }

    /// The failures of requests that broke the error limit of a user action around them, when they
    /// explain most of it. Such a limit is the same problem again.
    fn follows(
        &self,
        one: &Found,
        found: &[Found],
        script: &Script,
        cascades: &Cascades,
    ) -> Option<usize> {
        if !matches!(one.sign.measure, Measure::Limit(Limit::ErrorRate(_))) {
            return None;
        }
        let mut explained: BTreeMap<usize, u64> = BTreeMap::new();
        for (request, at, failures) in self.inside(&one.sign.of, &one.buckets, script, cascades) {
            let is_from = |other: &Found| {
                other.sign.measure == Measure::Errors
                    && other.sign.of == SampleOf::Element(request)
                    && other.buckets.contains(&at)
            };
            if let Some(from) = found.iter().position(is_from) {
                *explained.entry(from).or_default() += failures;
            }
        }
        let all: u64 = explained.values().sum();
        let most = explained.into_iter().max_by_key(|(_, failures)| *failures);
        most.filter(|_| all * 2 >= one.samples)
            .map(|(from, _)| from)
    }

    /// The requests in a user action that made it fail, with the bucket and how often.
    fn inside(
        &self,
        of: &SampleOf,
        buckets: &Range<usize>,
        script: &Script,
        cascades: &Cascades,
    ) -> impl Iterator<Item = (ElementId, usize, u64)> {
        cascades.attributed.iter().filter_map(move |one| {
            let Cause::Request(request) = one.cause else {
                return None;
            };
            let at = self.grid.bucket(one.at.as_millis())?;
            let is_inside = *of == SampleOf::Element(one.element)
                && buckets.contains(&at)
                && script.is_inside(request, one.element);
            let at = self.grid.bucket(one.cause_at.as_millis())?;
            is_inside.then_some((request, at, one.failures))
        })
    }

    /// The requests behind a broken error limit, when they aren't signs of their own.
    fn named(&self, signs: &[Sign], script: &Script, cascades: &Cascades) -> Vec<Sign> {
        let mut named: Vec<Sign> = Vec::new();
        for one in signs {
            let is_rate = matches!(one.measure, Measure::Limit(Limit::ErrorRate(_)));
            let Some(buckets) = self.buckets_of(&one.window).filter(|_| is_rate) else {
                continue;
            };
            let mut requests: BTreeMap<ElementId, u64> = BTreeMap::new();
            for (request, _, failures) in self.inside(&one.of, &buckets, script, cascades) {
                *requests.entry(request).or_default() += failures;
            }
            let all: u64 = requests.values().sum();
            for (request, failures) in requests {
                let of = SampleOf::Element(request);
                let mut known = signs.iter().chain(&named);
                let is_known = known.any(|one| one.of == of && one.measure == Measure::Errors);
                if is_known || failures * NAMED < all {
                    continue;
                }
                let Some(failed) = self.failed.get(&request) else {
                    continue;
                };
                let windows = buckets.start / WINDOW..buckets.end.div_ceil(WINDOW);
                let counts = &failed.counts[windows];
                let failures: u64 = counts.iter().map(|(failures, _)| failures).sum();
                let samples: u64 = counts.iter().map(|(_, samples)| samples).sum();
                named.push(Sign {
                    of,
                    measure: Measure::Errors,
                    window: one.window,
                    normal: share(failed.usual),
                    worst: share(failures as f64 / samples.max(1) as f64),
                });
            }
        }
        named
    }

    fn buckets_of(&self, window: &TimeWindow) -> Option<Range<usize>> {
        let start = self.grid.bucket(window.start().as_millis())?;
        let end = self.grid.bucket(window.end().as_millis() - 1)?;
        Some(start..end + 1)
    }

    fn detected(
        &mut self,
        script: &Script,
        order: &HashMap<ElementId, usize>,
        cascades: &Cascades,
        broken: &HashSet<ElementId>,
    ) -> Detected {
        let found = std::mem::take(&mut self.found);
        let whole: Vec<bool> = found
            .iter()
            .map(|one| self.is_whole(&one.buckets))
            .collect();
        let follows = |one: &Found| self.follows(one, &found, script, cascades);
        let follows: Vec<Option<usize>> = found.iter().map(follows).collect();
        // Each sign has the number of its incident.
        let mut numbers: Vec<usize> = (0..found.len()).collect();
        for one in 0..found.len() {
            for other in 0..one {
                if follows[one].is_some() || follows[other].is_some() {
                    continue;
                }
                let (into, from) = (numbers[other], numbers[one]);
                if into != from && whole[one] == whole[other] && are_one(&found[one], &found[other])
                {
                    for number in &mut numbers {
                        if *number == from {
                            *number = into;
                        }
                    }
                }
            }
        }
        for (one, from) in follows.iter().enumerate() {
            if let Some(from) = from {
                numbers[one] = numbers[*from];
            }
        }
        let mut incidents: BTreeMap<usize, Vec<Found>> = BTreeMap::new();
        for (number, one) in numbers.into_iter().zip(found) {
            incidents.entry(number).or_default().push(one);
        }
        let place = |of: &SampleOf| match of {
            SampleOf::Element(element) => (order.get(element).copied(), String::new()),
            SampleOf::Label(label) => (Some(usize::MAX), label.clone()),
        };
        let mut detected = Detected::default();
        for mut signs in incidents.into_values() {
            signs.sort_by_cached_key(|one| {
                (place(&one.sign.of), one.sign.measure, one.buckets.start)
            });
            match self.note(&signs) {
                Some(note) => detected.notes.push(note),
                None => (detected.incidents).extend(self.incident(signs, cascades, broken)),
            }
        }
        for one in &mut detected.incidents {
            let named = self.named(&one.signs, script, cascades);
            one.signs.extend(named);
            (one.signs).sort_by_cached_key(|one| (place(&one.of), one.measure));
        }
        // What an incident says already is no note.
        let incidents = &detected.incidents;
        for note in &mut detected.notes {
            note.signs.retain(|sign| {
                let is_same = |other: &Sign| {
                    let shared = shared(&other.window, &sign.window);
                    other.of == sign.of && shared * SHARED >= length(&sign.window)
                };
                !incidents.iter().flat_map(|one| &one.signs).any(is_same)
            });
        }
        detected.notes.retain(|note| !note.signs.is_empty());
        detected
    }

    /// Slowness that more users explain, or that fades while users are added.
    fn note(&self, signs: &[Found]) -> Option<Note> {
        let first = signs.first()?;
        let start = signs.iter().map(|one| one.buckets.start).min()?;
        let end = signs.iter().map(|one| one.buckets.end).max()?;
        let is_all = |load| signs.iter().all(|one| one.load == load);
        let is_slow = |one: &Found| one.sign.measure.signal() == Signal::Latency;
        let kind = if is_all(Load::Step) {
            NoteKind::SlowerStep
        } else if signs.iter().all(is_slow) && self.ramp(&(start..end)) == Some(Ramp::WarmUp) {
            NoteKind::WarmUp
        } else if is_all(Load::Rises) {
            NoteKind::RisesWithUsers
        } else {
            return None;
        };
        let windows = signs.iter().map(|one| one.sign.window);
        let window = TimeWindow::new(
            windows.clone().map(TimeWindow::start).min()?,
            windows.map(TimeWindow::end).max()?,
        );
        Some(Note {
            kind,
            window: window.unwrap_or(first.sign.window),
            users: self.users.get(start).copied().unwrap_or(0),
            signs: signs.iter().map(|one| one.sign.clone()).collect(),
        })
    }

    /// For what begins while users are added.
    fn ramp(&self, buckets: &Range<usize>) -> Option<Ramp> {
        let at = (*self.grid.phases.get(buckets.start)?)?;
        if !matches!(self.phases[at].kind, PhaseKind::RampUp | PhaseKind::Climb) {
            return None;
        }
        if buckets.end < self.of_phase(at)?.end {
            return Some(Ramp::WarmUp);
        }
        let level = self.of_phase(at + 1);
        Some(Ramp::Break {
            users: self.users[buckets.start],
            recovers: level.is_some_and(|level| buckets.end + WINDOW <= level.end),
        })
    }

    fn incident(
        &self,
        mut signs: Vec<Found>,
        cascades: &Cascades,
        broken: &HashSet<ElementId>,
    ) -> Option<Incident> {
        let signal = signs.iter().map(|one| one.sign.measure.signal()).min()?;
        // The windows of the limits are longer, so the others say better when it was.
        let is_exact = |one: &&Found| one.sign.measure.signal() != Signal::Sla;
        let mut exact: Vec<&Found> = signs.iter().filter(is_exact).collect();
        if exact.is_empty() {
            exact = signs.iter().collect();
        }
        let start = exact.iter().map(|one| one.sign.window.start()).min()?;
        let end = exact.iter().map(|one| one.sign.window.end()).max()?;
        let window = TimeWindow::new(start, end).ok()?;
        let first = exact.iter().map(|one| one.buckets.start).min()?;
        let last = exact.iter().map(|one| one.buckets.end).max()?;
        let phases = (0..self.phases.len()).filter_map(|at| Some((at, self.of_phase(at)?)));
        let phases = phases.filter(|(_, phase)| phase.start < last && first < phase.end);
        let phases: Vec<(usize, Range<usize>)> = phases.collect();
        let is_until_its_end = |(at, phase): &(usize, Range<usize>)| {
            // More users follow a ramp-up, so its end says nothing.
            let is_rising = matches!(self.phases[*at].kind, PhaseKind::RampUp | PhaseKind::Climb);
            let is_last = *at + 1 == self.phases.len();
            (!is_rising || is_last) && first < phase.end && last.abs_diff(phase.end) < WINDOW
        };
        let course = if phases.iter().any(is_until_its_end) {
            Course::Shift
        } else if last - first <= SPIKE {
            Course::Spike
        } else {
            Course::Burst
        };

        let failing = |element: ElementId, at: i64| {
            let bucket = self.grid.bucket(at);
            signs.iter().any(|one| {
                one.sign.measure == Measure::Errors
                    && one.sign.of == SampleOf::Element(element)
                    && bucket.is_some_and(|bucket| one.buckets.contains(&bucket))
            })
        };
        let mut consequences: BTreeMap<ElementId, u64> = BTreeMap::new();
        for one in &cascades.attributed {
            let is_from_this = match one.cause {
                Cause::Request(request) => failing(request, one.cause_at.as_millis()),
                Cause::Outage(outage) => signal == Signal::Errors && is_together(&outage, &window),
            };
            if is_from_this {
                *consequences.entry(one.element).or_default() += one.failures;
            }
        }

        let elements = signs.iter().filter_map(|one| match one.sign.of {
            SampleOf::Element(element) => Some(element),
            SampleOf::Label(_) => None,
        });
        let mut elements = elements.chain(consequences.keys().copied());
        let breaks = if elements.any(|element| broken.contains(&element)) {
            Breaks::Run
        } else if signs.iter().any(|one| !is_exact(&one)) {
            Breaks::Window
        } else {
            Breaks::Nothing
        };
        // The user action of a request that is listed already.
        signs.retain(|one| {
            let is_rate = matches!(one.sign.measure, Measure::Limit(Limit::ErrorRate(_)));
            let is_known = |element| consequences.contains_key(element);
            !(is_rate && matches!(&one.sign.of, SampleOf::Element(element) if is_known(element)))
        });
        Some(Incident {
            signal,
            course,
            breaks,
            window,
            // A limit needs so many samples that its first window says nothing about the users.
            ramp: (signs.iter().any(|one| is_exact(&one)))
                .then(|| self.ramp(&(first..last)))
                .flatten(),
            phases: phases.into_iter().map(|(at, _)| at).collect(),
            samples: affected(&signs, signal),
            signs: once(signs),
            consequences,
        })
    }
}

/// The samples of the worst signal. A user action holds its requests, so it only counts when no
/// request is affected.
fn affected(signs: &[Found], signal: Signal) -> u64 {
    let of = |actions: bool| {
        let mut most: HashMap<&SampleOf, u64> = HashMap::new();
        for one in signs {
            let is_action = one.kind == SampleKind::UserAction;
            if one.sign.measure.signal() == signal && is_action == actions {
                let most = most.entry(&one.sign.of).or_default();
                *most = one.samples.max(*most);
            }
        }
        most.into_values().sum::<u64>()
    };
    match of(false) {
        0 => of(true),
        requests => requests,
    }
}

/// Each number once, with its worst value, also when it was out of line several times.
fn once(found: Vec<Found>) -> Vec<Sign> {
    let mut signs: Vec<Sign> = Vec::new();
    for Found { sign, .. } in found {
        let same = |one: &&mut Sign| one.of == sign.of && one.measure == sign.measure;
        let Some(same) = signs.iter_mut().find(same) else {
            signs.push(sign);
            continue;
        };
        let start = same.window.start().min(sign.window.start());
        let end = same.window.end().max(sign.window.end());
        let (one, other) = (size(sign.worst), size(same.worst));
        let is_worse = match sign.measure {
            Measure::Throughput => one < other,
            _ => one > other,
        };
        if is_worse {
            *same = sign;
        }
        if let Ok(window) = TimeWindow::new(start, end) {
            same.window = window;
        }
    }
    signs
}

/// To compare two of the same measure.
fn size(amount: Amount) -> u64 {
    match amount {
        Amount::Time { millis } => millis.0,
        Amount::Share { ratio } => ratio.millionths().into(),
        Amount::PerSecond { thousandths } => thousandths,
    }
}

fn are_one(one: &Found, other: &Found) -> bool {
    let (first, second) = (&one.sign.window, &other.sign.window);
    let is_limit = |one: &Found| one.sign.measure.signal() == Signal::Sla;
    // A limit that is broken for much longer has a cause of its own. Its windows can begin before
    // the others, and end after them.
    let around = 2 * SLA_WINDOW as i64 * BUCKET;
    let longer = match (is_limit(one), is_limit(other)) {
        (true, false) => length(first) - around,
        (false, true) => length(second) - around,
        _ => 0,
    };
    if longer > shared(first, second) * SHARED {
        return false;
    }
    match (one.load, other.load) {
        (one, other) if one == other => is_together(first, second),
        (Load::Step, _) | (_, Load::Step) => false,
        // More users can explain a long time, and something short in it has a cause of its own.
        _ => shared(first, second) * SHARED >= length(first).max(length(second)),
    }
}

/// Whether they share enough of the shorter one.
fn is_together(one: &TimeWindow, other: &TimeWindow) -> bool {
    let shared = shared(one, other);
    shared > 0 && shared * SHARED >= length(one).min(length(other))
}

fn length(window: &TimeWindow) -> i64 {
    window.end().as_millis() - window.start().as_millis()
}

fn shared(one: &TimeWindow, other: &TimeWindow) -> i64 {
    let start = one.start().max(other.start()).as_millis();
    let end = one.end().min(other.end()).as_millis();
    (end - start).max(0)
}

/// Whether these are over 10% more users than the others.
fn is_more(users: u64, others: u64) -> bool {
    users * 100 > others * MORE_USERS
}

/// The values of these windows, and none for the others.
fn only(values: &[Option<f64>], wanted: impl Fn(usize) -> bool) -> Vec<Option<f64>> {
    let values = values.iter().enumerate();
    let value = |(window, value): (usize, &Option<f64>)| value.filter(|_| wanted(window));
    values.map(value).collect()
}

fn covers(buckets: &Range<usize>, level: &Range<usize>) -> bool {
    let shared = level
        .end
        .min(buckets.end)
        .saturating_sub(level.start.max(buckets.start));
    buckets.start <= level.start + EDGE
        && level.end <= buckets.end + EDGE
        && shared * 4 >= level.len() * 3
}

/// A number in every window.
struct Measured {
    measure: Measure,
    values: Vec<Option<f64>>,
    normals: Vec<Option<Normal>>,
    /// In buckets.
    width: usize,
    amount: fn(f64) -> Amount,
}

impl Measured {
    fn buckets(&self, windows: &Range<usize>) -> Range<usize> {
        windows.start * self.width..windows.end * self.width
    }
}

pub(crate) fn samples(series: &Series, buckets: Range<usize>) -> u64 {
    let buckets = buckets.start..buckets.end.min(series.buckets.len());
    series.buckets[buckets].iter().map(Bucket::samples).sum()
}

pub(crate) fn time(value: f64) -> Amount {
    let millis = Millis(value.round() as u64);
    Amount::Time { millis }
}

pub(crate) fn share(value: f64) -> Amount {
    let ratio = Ratio::new((value * 1e6).round() as u32).unwrap_or_default();
    Amount::Share { ratio }
}

impl Bucket {
    pub(crate) fn samples(&self) -> u64 {
        self.all.iter().map(|(_, samples)| samples).sum()
    }
}
