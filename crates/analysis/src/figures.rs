//! Count, errors, throughput, average and percentiles.

use std::collections::BTreeMap;

use datafusion::arrow::array::{Array, Int64Array};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::ScalarValue;
use redthread_core::{Figures, Millis, Percentile, SampleKind, SampleOf, TimeWindow, Timestamp};

use crate::read::{integers, texts, times};
use crate::run::{down_to_bucket, up_to_bucket};
use crate::{Error, Run};

/// How numbers are worked out. Tools disagree on percentiles, so a campaign chooses one.
pub trait Method {
    /// The figures of everything that has samples in this part of the run, which grows to whole
    /// buckets of 10 s. A sample belongs to where it starts. What starts in `left_out` doesn't
    /// count, nor does that time. It is on whole buckets, and none of it is there twice.
    fn figures(
        &self,
        run: &Run,
        part: TimeWindow,
        left_out: &[TimeWindow],
        percentiles: &[Percentile],
    ) -> impl Future<Output = Result<Vec<Figures>, Error>> + Send;
}

/// Exact, over every sample. A percentile is the smallest time that at least so many percent of
/// the samples took at most, so it is always one that was measured.
#[derive(Debug, Clone, Copy)]
pub struct DefaultMethod;

/// `left_out` is how many times are left out, from `$from0` to `$until0` and so on.
fn query(left_out: usize) -> String {
    let but = (0..left_out).map(|at| format!(" AND (bucket < $from{at} OR bucket >= $until{at})"));
    let but: String = but.collect();
    format!(
        "SELECT kind, element, label, elapsed, sum(samples) AS samples, sum(failures) AS failures
         FROM counts
         WHERE bucket >= $start AND bucket < $end{but}
         GROUP BY kind, element, label, elapsed
         ORDER BY kind, element, label, elapsed"
    )
}

impl Method for DefaultMethod {
    async fn figures(
        &self,
        run: &Run,
        part: TimeWindow,
        left_out: &[TimeWindow],
        percentiles: &[Percentile],
    ) -> Result<Vec<Figures>, Error> {
        let start = down_to_bucket(part.start().as_millis());
        let end = up_to_bucket(part.end().as_millis());
        let at = |time| ScalarValue::TimestampMillisecond(Some(time), Some("UTC".into()));
        let mut values = vec![("start".to_owned(), at(start)), ("end".to_owned(), at(end))];
        for (nth, one) in left_out.iter().enumerate() {
            values.push((format!("from{nth}"), at(one.start().as_millis())));
            values.push((format!("until{nth}"), at(one.end().as_millis())));
        }
        let table = run.context.sql(&query(left_out.len())).await?;
        let table = table.with_param_values(values)?;
        let without = left_out.iter().map(|one| {
            let (from, until) = (one.start().as_millis(), one.end().as_millis());
            length(run, start.max(from), end.min(until)).0
        });
        let length = Millis(length(run, start, end).0.saturating_sub(without.sum()));
        let mut figures = Vec::new();
        let mut open: Option<Counted> = None;
        for batch in table.collect().await? {
            for line in lines(&batch)? {
                if open.as_ref().is_some_and(|one| !one.is_of(&line)) {
                    figures.extend(open.take().map(|one| one.figures(length, percentiles)));
                }
                open.get_or_insert_with(|| Counted::new(&line)).add(&line);
            }
        }
        figures.extend(open.map(|one| one.figures(length, percentiles)));
        Ok(figures)
    }
}

const OVER_TIME: &str = "
    SELECT bucket, elapsed, samples
    FROM counts
    WHERE kind = $kind AND element IS NOT DISTINCT FROM $element
        AND label IS NOT DISTINCT FROM $label
    ORDER BY bucket, elapsed";

impl Run {
    /// A percentile of one element or label, for each 10 s in which samples of it started.
    pub(crate) async fn over_time(
        &self,
        of: &SampleOf,
        kind: SampleKind,
        percentile: Percentile,
    ) -> Result<BTreeMap<Timestamp, Millis>, Error> {
        let (element, label) = match of {
            SampleOf::Element(element) => (Some(element.to_string()), None),
            SampleOf::Label(label) => (None, Some(label.clone())),
        };
        let kind = match kind {
            SampleKind::UserAction => "transaction",
            SampleKind::Request => "request",
            SampleKind::Unknown => "unknown",
        };
        let values = vec![
            ("kind", ScalarValue::from(kind)),
            ("element", ScalarValue::Utf8(element)),
            ("label", ScalarValue::Utf8(label)),
        ];
        let table = self.context.sql(OVER_TIME).await?;
        let mut buckets: BTreeMap<Timestamp, Vec<(u64, u64)>> = BTreeMap::new();
        for batch in table.with_param_values(values)?.collect().await? {
            let at = times(&batch, 0)?;
            let (elapsed, samples) = (integers(&batch, 1)?, integers(&batch, 2)?);
            for row in 0..batch.num_rows() {
                let bucket = buckets.entry(Timestamp::from_millis(at.value(row)));
                let count = (count(&elapsed, row), count(&samples, row));
                bucket.or_default().push(count);
            }
        }
        let buckets = buckets.into_iter();
        Ok(buckets
            .map(|(at, times)| {
                let samples = times.iter().map(|(_, samples)| samples).sum();
                (at, Millis(nearest_rank(&times, samples, percentile)))
            })
            .collect())
    }
}

fn count(column: &Int64Array, row: usize) -> u64 {
    u64::try_from(column.value(row)).unwrap_or(0)
}

/// The time between the two in which the test ran. 0 when the end comes first.
fn length(run: &Run, start: i64, end: i64) -> Millis {
    let Some(span) = run.span() else {
        return Millis(0);
    };
    let start = start.max(span.start().as_millis());
    let end = end.min(span.end().as_millis());
    Millis(u64::try_from(end - start).unwrap_or(0))
}

struct Line {
    of: SampleOf,
    kind: SampleKind,
    elapsed: u64,
    samples: u64,
    failures: u64,
}

fn lines(batch: &RecordBatch) -> Result<Vec<Line>, Error> {
    let (kinds, elements, labels) = (texts(batch, 0)?, texts(batch, 1)?, texts(batch, 2)?);
    let (elapsed, samples, failures) = (
        integers(batch, 3)?,
        integers(batch, 4)?,
        integers(batch, 5)?,
    );
    let line = |row: usize| {
        let of = if elements.is_valid(row) {
            let id = elements.value(row).parse();
            SampleOf::Element(id.map_err(|_| Error::NotOurs("counts"))?)
        } else {
            SampleOf::Label(labels.value(row).to_owned())
        };
        Ok(Line {
            of,
            kind: match kinds.value(row) {
                "transaction" => SampleKind::UserAction,
                "request" => SampleKind::Request,
                _ => SampleKind::Unknown,
            },
            elapsed: count(&elapsed, row),
            samples: count(&samples, row),
            failures: count(&failures, row),
        })
    };
    (0..batch.num_rows()).map(line).collect()
}

/// The samples of one element or label, by the milliseconds they took.
struct Counted {
    of: SampleOf,
    kind: SampleKind,
    samples: u64,
    failures: u64,
    total: u64,
    /// From short to long.
    times: Vec<(u64, u64)>,
}

impl Counted {
    fn new(line: &Line) -> Self {
        Self {
            of: line.of.clone(),
            kind: line.kind,
            samples: 0,
            failures: 0,
            total: 0,
            times: Vec::new(),
        }
    }

    fn is_of(&self, line: &Line) -> bool {
        self.kind == line.kind && self.of == line.of
    }

    fn add(&mut self, line: &Line) {
        self.samples += line.samples;
        self.failures += line.failures;
        self.total += line.elapsed * line.samples;
        self.times.push((line.elapsed, line.samples));
    }

    fn figures(self, length: Millis, percentiles: &[Percentile]) -> Figures {
        let percentiles = percentiles
            .iter()
            .map(|&one| (one, Millis(nearest_rank(&self.times, self.samples, one))));
        Figures {
            percentiles: percentiles.collect::<BTreeMap<_, _>>(),
            of: self.of,
            kind: self.kind,
            samples: self.samples,
            failures: self.failures,
            consequences: 0,
            total: Millis(self.total),
            length,
        }
    }
}

/// The smallest time that so many of these samples took at most. `times` go from short to long.
pub(crate) fn nearest_rank<'a>(
    times: impl IntoIterator<Item = &'a (u64, u64)>,
    samples: u64,
    percentile: Percentile,
) -> u64 {
    let rank = (samples * u64::from(percentile.percent())).div_ceil(100);
    let mut up_to = 0;
    let reached = times.into_iter().find(|(_, samples)| {
        up_to += samples;
        up_to >= rank
    });
    reached.map_or(0, |(elapsed, _)| *elapsed)
}
