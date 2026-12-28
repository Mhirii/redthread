//! Where the time of the slowest requests goes: connecting, waiting for the first byte, or after it.

use datafusion::arrow::array::Array;
use redthread_core::{Millis, SampleOf, TimeSplit, TimeWindow};

use crate::limits::{SPLIT, SPLIT_SAMPLES};
use crate::read::{integers, texts};
use crate::{Error, Run};

/// JMeter writes a latency of 0 for what has none, such as a script. The latency holds the time to
/// connect.
fn query(left_out: &[TimeWindow]) -> String {
    let but = left_out.iter().map(|one| {
        let (from, until) = (one.start().as_millis(), one.end().as_millis());
        format!(" AND (at < {from} OR at >= {until})")
    });
    let but: String = but.collect();
    format!(
        "SELECT element, CASE WHEN element IS NULL THEN label END AS label, count(*) AS samples,
                count(*) FILTER (WHERE known) AS split,
                sum(elapsed) FILTER (WHERE known) AS whole,
                sum(least(latency, elapsed)) FILTER (WHERE known) AS first,
                sum(least(connect, latency, elapsed)) FILTER (WHERE known) AS connecting
         FROM (
             SELECT *, coalesce(latency > 0 AND connect IS NOT NULL, false) AS known
             FROM (
                 SELECT timed.element, timed.label,
                        arrow_cast(timed.started_in, 'Int64') AS at,
                        arrow_cast(timed.elapsed, 'Int64') AS elapsed,
                        arrow_cast(timed.latency, 'Int64') AS latency,
                        arrow_cast(timed.connect, 'Int64') AS connect
                 FROM timed LEFT JOIN elements ON elements.element = timed.element
                 WHERE timed.success AND coalesce(elements.kind, timed.kind) <> 'transaction'
             )
         )
         WHERE true{but}
         GROUP BY 1, 2
         HAVING split * 100 >= count(*) * {SPLIT_SAMPLES}
         ORDER BY whole DESC, element, label
         LIMIT {SPLIT}"
    )
}

impl Run {
    pub(crate) async fn time_split(
        &self,
        left_out: &[TimeWindow],
    ) -> Result<Vec<TimeSplit>, Error> {
        let mut split = Vec::new();
        for batch in self.context.sql(&query(left_out)).await?.collect().await? {
            let (elements, labels) = (texts(&batch, 0)?, texts(&batch, 1)?);
            let samples = integers(&batch, 3)?;
            let (elapsed, latency, connect) = (
                integers(&batch, 4)?,
                integers(&batch, 5)?,
                integers(&batch, 6)?,
            );
            for row in 0..batch.num_rows() {
                let of = if elements.is_valid(row) {
                    let id = elements.value(row).parse();
                    SampleOf::Element(id.map_err(|_| Error::NotOurs("rows"))?)
                } else {
                    SampleOf::Label(labels.value(row).to_owned())
                };
                let count = samples.value(row).max(1);
                // Rounded before they are taken apart, so that the parts still add up.
                let average = |total: i64| (total.max(0) + count / 2) / count;
                let (all, first, connecting) = (
                    average(elapsed.value(row)),
                    average(latency.value(row)),
                    average(connect.value(row)),
                );
                let millis = |value: i64| Millis(u64::try_from(value).unwrap_or(0));
                split.push(TimeSplit {
                    of,
                    samples: u64::try_from(count).unwrap_or(0),
                    connecting: millis(connecting),
                    waiting: millis(first - connecting),
                    receiving: millis(all - first),
                });
            }
        }
        Ok(split)
    }
}
