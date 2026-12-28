//! What each element did in every 10 s of a run.

use std::collections::BTreeMap;

use datafusion::arrow::array::Array;
use futures_util::TryStreamExt;
use redthread_core::{
    ElementId, Percentile, Phase, PhaseKind, SampleKind, SampleOf, TimeWindow, Timestamp,
};

use crate::figures::nearest_rank;
use crate::read::{integers, texts, times};
use crate::run::{BUCKET, down_to_bucket, up_to_bucket};
use crate::{Error, Run};

/// The buckets of a run, from the first to the last.
pub(crate) struct Grid {
    pub start: i64,
    pub buckets: usize,
    /// The position of the phase that each one is in.
    pub phases: Vec<Option<usize>>,
    /// The step of each phase: a level with the climb before it, and all after the last one but
    /// the ramp-down.
    steps: Vec<Option<usize>>,
}

impl Grid {
    pub(crate) fn new(span: TimeWindow, phases: &[Phase]) -> Self {
        let start = down_to_bucket(span.start().as_millis());
        let end = up_to_bucket(span.end().as_millis() + 1);
        let buckets = usize::try_from((end - start) / BUCKET).unwrap_or(0);
        let mut grid = Self {
            start,
            buckets,
            phases: Vec::new(),
            steps: steps(phases),
        };
        let phase = |at| {
            let holds = |phase: &Phase| phase.window.start() <= at && at < phase.window.end();
            phases.iter().position(holds)
        };
        grid.phases = (0..buckets).map(|bucket| phase(grid.at(bucket))).collect();
        grid
    }

    pub(crate) fn at(&self, bucket: usize) -> Timestamp {
        let after = i64::try_from(bucket).unwrap_or(i64::MAX / BUCKET);
        Timestamp::from_millis(self.start + after * BUCKET)
    }

    pub(crate) fn bucket(&self, millis: i64) -> Option<usize> {
        let bucket = usize::try_from((millis - self.start).div_euclid(BUCKET)).ok()?;
        (bucket < self.buckets).then_some(bucket)
    }

    /// The step of a window, by its middle.
    pub(crate) fn step(&self, window: usize, width: usize) -> Option<usize> {
        let middle = window * width + width / 2;
        let phase = *self.phases.get(middle.min(self.buckets.checked_sub(1)?))?;
        self.steps[phase?]
    }

    pub(crate) fn steps(&self) -> usize {
        self.steps.iter().flatten().max().map_or(0, |last| last + 1)
    }
}

fn steps(phases: &[Phase]) -> Vec<Option<usize>> {
    let levels = phases.iter().filter(|phase| is_level(phase)).count();
    let mut before = 0;
    let step = |phase: &Phase| {
        let step = before.min(levels.saturating_sub(1));
        before += usize::from(is_level(phase));
        (phase.kind != PhaseKind::RampDown).then_some(step)
    };
    phases.iter().map(step).collect()
}

/// The samples of one element in a bucket.
#[derive(Default, Clone)]
pub(crate) struct Bucket {
    pub failures: u64,
    /// How many took each number of milliseconds, from short to long.
    pub all: Vec<(u64, u64)>,
    pub worked: Vec<(u64, u64)>,
}

pub(crate) struct Series {
    pub of: SampleOf,
    pub kind: SampleKind,
    pub buckets: Vec<Bucket>,
}

/// Samples by the milliseconds they took, from several buckets.
pub(crate) struct Times {
    /// From short to long.
    times: Vec<(u64, u64)>,
    pub samples: u64,
}

impl Times {
    pub(crate) fn of<'a>(buckets: impl Iterator<Item = &'a Vec<(u64, u64)>>) -> Self {
        let mut times: Vec<(u64, u64)> = buckets.flatten().copied().collect();
        times.sort_unstable();
        let samples = times.iter().map(|(_, samples)| samples).sum();
        Self { times, samples }
    }

    pub(crate) fn average(&self) -> f64 {
        let times = self.times.iter();
        let total: u64 = times.map(|(elapsed, samples)| elapsed * samples).sum();
        total as f64 / self.samples as f64
    }

    pub(crate) fn percentile(&self, percentile: Percentile) -> f64 {
        nearest_rank(&self.times, self.samples, percentile) as f64
    }
}

const QUERY: &str = "
    SELECT kind, element, label, bucket, elapsed, samples, failures
    FROM counts
    ORDER BY kind, element, label, bucket, elapsed";

/// User actions that were still running when their thread group ended. JMeter counts their pauses
/// as response time when they have a parent sample.
const CUT_OFF: &str = "
    WITH ends AS (
        SELECT timed.file, elements.thread_group, max(timed.ended_in) AS ended_in
        FROM timed JOIN elements ON elements.element = timed.element
        GROUP BY 1, 2
    ), last AS (
        SELECT file, thread, max(ended) AS ended FROM timed GROUP BY 1, 2
    )
    SELECT timed.element, timed.started_in, timed.elapsed,
           count(*) AS samples, count(*) FILTER (WHERE NOT timed.success) AS failures
    FROM timed
    JOIN elements ON elements.element = timed.element
    JOIN last ON last.file = timed.file AND last.thread = timed.thread
              AND last.ended = timed.ended
    JOIN ends ON ends.file = timed.file AND ends.thread_group = elements.thread_group
    WHERE elements.kind = 'transaction'
      AND timed.ended_in >= ends.ended_in - INTERVAL '10 seconds'
    GROUP BY 1, 2, 3";

impl Run {
    /// Calls `each` for every element and label, so that only one is in memory. User actions that
    /// were cut off at the end are left out.
    pub(crate) async fn each_series(
        &self,
        grid: &Grid,
        each: impl FnMut(Series),
    ) -> Result<(), Error> {
        let cut_off = self.cut_off(grid).await?;
        self.each_series_without(&cut_off, grid, each).await
    }

    /// The same with every sample, as the figures count them.
    pub(crate) async fn each_whole_series(
        &self,
        grid: &Grid,
        each: impl FnMut(Series),
    ) -> Result<(), Error> {
        self.each_series_without(&CutOff::new(), grid, each).await
    }

    async fn each_series_without(
        &self,
        cut_off: &CutOff,
        grid: &Grid,
        mut each: impl FnMut(Series),
    ) -> Result<(), Error> {
        let mut batches = self.context.sql(QUERY).await?.execute_stream().await?;
        let mut open: Option<Series> = None;
        while let Some(batch) = batches.try_next().await? {
            let (kinds, elements, labels) =
                (texts(&batch, 0)?, texts(&batch, 1)?, texts(&batch, 2)?);
            let at = times(&batch, 3)?;
            let (elapsed, samples, failures) = (
                integers(&batch, 4)?,
                integers(&batch, 5)?,
                integers(&batch, 6)?,
            );
            for row in 0..batch.num_rows() {
                let of = if elements.is_valid(row) {
                    let id = elements.value(row).parse();
                    SampleOf::Element(id.map_err(|_| Error::NotOurs("counts"))?)
                } else {
                    SampleOf::Label(labels.value(row).to_owned())
                };
                let kind = match kinds.value(row) {
                    "transaction" => SampleKind::UserAction,
                    "request" => SampleKind::Request,
                    _ => SampleKind::Unknown,
                };
                if (open.as_ref()).is_some_and(|open| open.of != of || open.kind != kind)
                    && let Some(done) = open.take()
                {
                    each(done);
                }
                let open = open.get_or_insert_with(|| Series {
                    of,
                    kind,
                    buckets: vec![Bucket::default(); grid.buckets],
                });
                let Some(bucket) = grid.bucket(at.value(row)) else {
                    continue;
                };
                let mut count = Count {
                    samples: samples.value(row).unsigned_abs(),
                    failures: failures.value(row).unsigned_abs(),
                };
                let elapsed = elapsed.value(row).unsigned_abs();
                if let SampleOf::Element(element) = open.of
                    && let Some(cut_off) = cut_off.get(&(element, bucket, elapsed))
                {
                    count.samples = count.samples.saturating_sub(cut_off.samples);
                    count.failures = count.failures.saturating_sub(cut_off.failures);
                }
                let bucket = &mut open.buckets[bucket];
                bucket.failures += count.failures;
                if count.samples > 0 {
                    bucket.all.push((elapsed, count.samples));
                }
                let worked = count.samples.saturating_sub(count.failures);
                if worked > 0 {
                    bucket.worked.push((elapsed, worked));
                }
            }
        }
        if let Some(done) = open {
            each(done);
        }
        Ok(())
    }

    async fn cut_off(&self, grid: &Grid) -> Result<CutOff, Error> {
        let mut found = CutOff::new();
        for batch in self.context.sql(CUT_OFF).await?.collect().await? {
            let (elements, at) = (texts(&batch, 0)?, times(&batch, 1)?);
            let (elapsed, samples, failures) = (
                integers(&batch, 2)?,
                integers(&batch, 3)?,
                integers(&batch, 4)?,
            );
            for row in 0..batch.num_rows() {
                let element = elements.value(row).parse();
                let element = element.map_err(|_| Error::NotOurs("rows"))?;
                let Some(bucket) = grid.bucket(at.value(row)) else {
                    continue;
                };
                let one = (element, bucket, elapsed.value(row).unsigned_abs());
                let count = found.entry(one).or_default();
                count.samples += samples.value(row).unsigned_abs();
                count.failures += failures.value(row).unsigned_abs();
            }
        }
        Ok(found)
    }
}

/// By element, bucket and milliseconds.
type CutOff = BTreeMap<(ElementId, usize, u64), Count>;

#[derive(Default)]
struct Count {
    samples: u64,
    failures: u64,
}

/// Steady load and steps, where the users stay the same.
pub(crate) fn is_level(phase: &Phase) -> bool {
    matches!(phase.kind, PhaseKind::Steady | PhaseKind::Step)
}
