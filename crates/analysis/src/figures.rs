//! Count, errors, throughput, average and percentiles.

use std::collections::BTreeMap;

use datafusion::arrow::array::{Array, AsArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Int64Type};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::ScalarValue;
use redthread_core::{Figures, Millis, Percentile, SampleKind, SampleOf, TimeWindow};

use crate::run::BUCKET;
use crate::{Error, Run};

/// How numbers are worked out. Tools disagree on percentiles, so a campaign chooses one.
pub trait Method {
    /// The figures of everything that has samples in this part of the run, which grows to whole
    /// buckets of 10 s. A sample belongs to where it starts.
    fn figures(
        &self,
        run: &Run,
        part: TimeWindow,
        percentiles: &[Percentile],
    ) -> impl Future<Output = Result<Vec<Figures>, Error>> + Send;
}

/// Exact, over every sample. A percentile is the smallest time that at least so many percent of
/// the samples took at most, so it is always one that was measured.
#[derive(Debug, Clone, Copy)]
pub struct DefaultMethod;

const QUERY: &str = "
    SELECT kind, element, label, elapsed, sum(samples) AS samples, sum(failures) AS failures
    FROM counts
    WHERE bucket >= $start AND bucket < $end
    GROUP BY kind, element, label, elapsed
    ORDER BY kind, element, label, elapsed";

impl Method for DefaultMethod {
    async fn figures(
        &self,
        run: &Run,
        part: TimeWindow,
        percentiles: &[Percentile],
    ) -> Result<Vec<Figures>, Error> {
        let start = part.start().as_millis().div_euclid(BUCKET) * BUCKET;
        let end = -(-part.end().as_millis()).div_euclid(BUCKET) * BUCKET;
        let at = |time| ScalarValue::TimestampMillisecond(Some(time), Some("UTC".into()));
        let values = vec![("start", at(start)), ("end", at(end))];
        let table = run.context.sql(QUERY).await?.with_param_values(values)?;
        let length = length(run, start, end);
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

/// The time between the two in which the test ran.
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
    let text = |column: usize| cast(batch.column(column), &DataType::Utf8);
    let number = |column: usize| cast(batch.column(column), &DataType::Int64);
    let (kinds, elements, labels) = (text(0)?, text(1)?, text(2)?);
    let (kinds, elements, labels) = (
        kinds.as_string::<i32>(),
        elements.as_string::<i32>(),
        labels.as_string::<i32>(),
    );
    let (elapsed, samples, failures) = (number(3)?, number(4)?, number(5)?);
    let count = |column: &dyn Array, row: usize| {
        u64::try_from(column.as_primitive::<Int64Type>().value(row)).unwrap_or(0)
    };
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
        let percentiles = percentiles.iter().map(|&one| (one, self.percentile(one)));
        Figures {
            percentiles: percentiles.collect::<BTreeMap<_, _>>(),
            of: self.of,
            kind: self.kind,
            samples: self.samples,
            failures: self.failures,
            total: Millis(self.total),
            length,
        }
    }

    /// Nearest rank.
    fn percentile(&self, percentile: Percentile) -> Millis {
        let rank = (self.samples * u64::from(percentile.percent())).div_ceil(100);
        let mut up_to = 0;
        let reached = self.times.iter().find(|(_, samples)| {
            up_to += samples;
            up_to >= rank
        });
        Millis(reached.map_or(0, |(elapsed, _)| *elapsed))
    }
}
