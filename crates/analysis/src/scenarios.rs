//! The numbers of the whole run and of each main thread group.

use std::collections::{BTreeMap, HashMap};

use redthread_core::{
    ElementId, ElementKind, GroupedBy, Limit, Millis, Outcome, Percentile, Ratio, SampleKind,
    SampleOf, Scenario, ScenarioPoint, ScenarioRow, SlaVerdicts, Stage, TimeWindow, Totals,
};
use redthread_script::Script;

use crate::figures::nearest_rank;
use crate::left_out::is_left_out;
use crate::series::{Grid, Series};
use crate::slas::inside_actions;
use crate::{Error, Run};

impl Run {
    /// The whole run first, then each main thread group in the order of the script. Empty without
    /// rows. The totals go without the time in `left_out`, the points don't.
    pub(crate) async fn scenarios(
        &self,
        script: &Script,
        grouped_by: GroupedBy,
        verdicts: Option<&SlaVerdicts>,
        left_out: &[TimeWindow],
    ) -> Result<Vec<Scenario>, Error> {
        let Some(span) = self.span() else {
            return Ok(Vec::new());
        };
        let grid = Grid::new(span, &[]);
        let counts = (0..grid.buckets).map(|bucket| !is_left_out(left_out, grid.at(bucket)));
        let counts: Vec<bool> = counts.collect();
        let places = places(script);
        let inside = inside_actions(script);
        let broken = broken(verdicts);
        let mut parts = parts(script, &places, grid.buckets);
        self.each_whole_series(&grid, |series| {
            let kind = series.kind;
            let sum = Sum::of(&series, &counts);
            let element = match series.of {
                SampleOf::Element(element) => Some(element),
                SampleOf::Label(_) => None,
            };
            let place = element.and_then(|element| places.get(&element));
            // None when it only ran in the time that is left out.
            let row = sum.totals().map(|totals| ScenarioRow {
                of: series.of,
                kind: series.kind,
                totals,
                broke: (element.and_then(|element| broken.get(&element)).cloned())
                    .unwrap_or_default(),
            });
            let is_inside = element.is_some_and(|element| inside.contains(&element));
            let group = place.map(|place| place.group);
            let fitting = parts
                .iter_mut()
                .filter(|part| part.group.is_none() || part.group == group);
            for part in fitting {
                match kind {
                    // Its time is already in the one around it.
                    SampleKind::UserAction if is_inside => {}
                    SampleKind::UserAction => part.actions.add(&sum),
                    SampleKind::Request | SampleKind::Unknown => part.requests.add(&sum),
                }
                let at = place.map_or(usize::MAX, |place| place.at);
                part.rows.extend(row.clone().map(|row| (at, row)));
            }
        })
        .await?;

        let mut scenarios = Vec::new();
        for mut part in parts {
            let users = self.threads(part.group).await?;
            // Labels keep their order.
            part.rows.sort_by_key(|(at, _)| *at);
            let rows: Vec<ScenarioRow> = part.rows.into_iter().map(|(_, row)| row).collect();
            let actions = match grouped_by {
                GroupedBy::Script => part.in_script,
                GroupedBy::Label => {
                    let is_action = |row: &&ScenarioRow| row.kind == SampleKind::UserAction;
                    rows.iter().filter(is_action).count() as u64
                }
            };
            let of_actions = part.actions.totals();
            let (sum, all) = match of_actions {
                Some(_) => (part.actions, of_actions),
                None => {
                    let all = part.requests.totals();
                    (part.requests, all)
                }
            };
            let points = sum.points.iter().enumerate().map(|(bucket, point)| {
                let at = grid.at(bucket);
                ScenarioPoint {
                    at,
                    users: users.get(&at).copied(),
                    average: average(point.total, point.samples),
                    samples: point.samples,
                    failures: point.failures,
                }
            });
            scenarios.push(Scenario {
                name: part.name,
                actions,
                share: part.share,
                points: points.collect(),
                all,
                rows,
            });
        }
        Ok(scenarios)
    }
}

/// Where an element is in the script.
struct Place {
    at: usize,
    group: ElementId,
}

fn places(script: &Script) -> HashMap<ElementId, Place> {
    let mut places: HashMap<ElementId, Place> = HashMap::new();
    // What is around an element comes before it.
    for (at, one) in script.elements.iter().enumerate() {
        let around = one.parent.and_then(|parent| places.get(&parent));
        let group = around.map_or(one.id, |around| around.group);
        places.insert(one.id, Place { at, group });
    }
    places
}

/// The limits that each element broke in the whole run.
fn broken(verdicts: Option<&SlaVerdicts>) -> HashMap<ElementId, Vec<Limit>> {
    let mut broken: HashMap<ElementId, Vec<Limit>> = HashMap::new();
    let verdicts = verdicts.into_iter().flat_map(|one| &one.verdicts);
    for one in verdicts.filter(|one| one.run.outcome == Outcome::Broken) {
        broken.entry(one.element).or_default().push(one.limit);
    }
    broken
}

/// A scenario whose samples are still being added up.
struct Part {
    /// `None` for the whole run.
    group: Option<ElementId>,
    name: Option<String>,
    /// Its user actions in the script.
    in_script: u64,
    share: Option<Ratio>,
    actions: Sum,
    requests: Sum,
    rows: Vec<(usize, ScenarioRow)>,
}

fn parts(script: &Script, places: &HashMap<ElementId, Place>, buckets: usize) -> Vec<Part> {
    let part = |group: Option<ElementId>| {
        let elements = script.elements.iter().enumerate();
        let actions = elements.filter(|(at, one)| {
            let is_in = group.is_none_or(|group| places[&one.id].group == group);
            let is_action = matches!(one.kind, ElementKind::Transaction { .. });
            is_in && is_action && one.enabled && script.has_rows(*at)
        });
        let name = group.map(|group| script.elements[places[&group].at].name.clone());
        Part {
            group,
            name,
            in_script: actions.count() as u64,
            share: group.and_then(|group| share(script, group)),
            actions: Sum::new(buckets),
            requests: Sum::new(buckets),
            rows: Vec::new(),
        }
    };
    let main = script.load.iter().filter(|load| load.stage == Stage::Main);
    let groups = main.map(|load| Some(load.element));
    [None].into_iter().chain(groups).map(part).collect()
}

/// `None` when the script doesn't say for sure how many users each main thread group has.
fn share(script: &Script, group: ElementId) -> Option<Ratio> {
    let (mut own, mut all) = (0, 0);
    for load in script.load.iter().filter(|load| load.stage == Stage::Main) {
        if script.load_may_differ.contains(&load.element) {
            return None;
        }
        let threads = u64::from(load.shape.as_ref()?.threads.value?);
        all += threads;
        if load.element == group {
            own = threads;
        }
    }
    let millionths = (own * 1_000_000).checked_div(all)?;
    Ratio::new(u32::try_from(millionths).ok()?).ok()
}

#[derive(Clone, Copy, Default)]
struct Point {
    samples: u64,
    failures: u64,
    total: u64,
}

impl Point {
    fn add(&mut self, more: Self) {
        self.samples += more.samples;
        self.failures += more.failures;
        self.total += more.total;
    }
}

struct Sum {
    /// One for each bucket.
    points: Vec<Point>,
    /// Without the buckets that are left out, as are the times.
    counted: Point,
    /// How many took each number of milliseconds.
    times: BTreeMap<u64, u64>,
}

impl Sum {
    fn new(buckets: usize) -> Self {
        Self {
            points: vec![Point::default(); buckets],
            counted: Point::default(),
            times: BTreeMap::new(),
        }
    }

    fn of(series: &Series, counts: &[bool]) -> Self {
        let mut counted = Point::default();
        let mut times: BTreeMap<u64, u64> = BTreeMap::new();
        let points = series.buckets.iter().zip(counts).map(|(bucket, counts)| {
            let mut point = Point {
                failures: bucket.failures,
                ..Point::default()
            };
            for &(elapsed, samples) in &bucket.all {
                point.samples += samples;
                point.total += elapsed * samples;
                if *counts {
                    *times.entry(elapsed).or_default() += samples;
                }
            }
            if *counts {
                counted.add(point);
            }
            point
        });
        let points = points.collect();
        Self {
            points,
            counted,
            times,
        }
    }

    fn add(&mut self, other: &Self) {
        for (point, more) in self.points.iter_mut().zip(&other.points) {
            point.add(*more);
        }
        self.counted.add(other.counted);
        for (&elapsed, samples) in &other.times {
            *self.times.entry(elapsed).or_default() += samples;
        }
    }

    /// `None` without samples.
    fn totals(&self) -> Option<Totals> {
        let samples = self.counted.samples;
        let average = average(self.counted.total, samples)?;
        let times: Vec<(u64, u64)> = self
            .times
            .iter()
            .map(|(&time, &count)| (time, count))
            .collect();
        let percentile = |one| Millis(nearest_rank(&times, samples, one));
        Some(Totals {
            samples,
            failures: self.counted.failures,
            average,
            p90: percentile(Percentile::P90),
            p95: percentile(Percentile::P95),
            p99: percentile(Percentile::P99),
        })
    }
}

/// To the nearest millisecond. `None` without samples.
fn average(total: u64, samples: u64) -> Option<Millis> {
    (total + samples / 2).checked_div(samples).map(Millis)
}
