//! The JTL and the metrics CSV.

use jiff::tz::Offset;
use jiff::{SignedDuration, Timestamp};

use crate::Error;
use crate::random::Random;
use crate::script::ThreadGroup;
use crate::simulate::{Run, Thread};

const JTL_HEADER: [&str; 17] = [
    "timeStamp",
    "elapsed",
    "label",
    "responseCode",
    "responseMessage",
    "threadName",
    "dataType",
    "success",
    "failureMessage",
    "bytes",
    "sentBytes",
    "grpThreads",
    "allThreads",
    "URL",
    "Latency",
    "IdleTime",
    "Connect",
];

const METRICS_HEADER: [&str; 4] = ["time", "app_cpu_percent", "app_heap_mb", "db_pool_active"];
const METRICS_STEP: SignedDuration = SignedDuration::from_secs(10);
/// The metrics come from a tool set to local time, which it doesn't write down.
const METRICS_OFFSET: Offset = Offset::constant(1);
const METRICS_STREAM: u64 = u64::MAX;

fn bytes(writer: csv::Writer<Vec<u8>>) -> Result<Vec<u8>, Error> {
    writer
        .into_inner()
        .map_err(|error| Error::Io(error.into_error()))
}

fn active(thread: &Thread, end: Timestamp, at: Timestamp) -> bool {
    thread.start <= at && (at < end || at <= thread.stop)
}

pub(crate) fn jtl(groups: &[ThreadGroup], run: &Run, end: Timestamp) -> Result<Vec<u8>, Error> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(JTL_HEADER)?;
    for row in &run.rows {
        let mut in_group = 0_u32;
        let mut all = 0_u32;
        for thread in &run.threads {
            if active(thread, end, row.finish) {
                all += 1;
                in_group += u32::from(thread.group == row.group);
            }
        }
        let name = groups.get(row.group).map_or("", |group| group.name);
        writer.write_record([
            row.start.as_millisecond().to_string().as_str(),
            &row.elapsed.as_millis().to_string(),
            &row.label,
            row.code,
            &row.message,
            &format!("{name} {}-{}", row.group + 1, row.thread),
            row.data_type,
            if row.success { "true" } else { "false" },
            "",
            &row.bytes.to_string(),
            &row.sent_bytes.to_string(),
            &in_group.to_string(),
            &all.to_string(),
            row.url.as_deref().unwrap_or("null"),
            &row.latency.as_millis().to_string(),
            &row.idle.as_millis().to_string(),
            &row.connect.as_millis().to_string(),
        ])?;
    }
    bytes(writer)
}

/// Follows the number of running threads, with a little noise and nothing else.
pub(crate) fn metrics(
    run: &Run,
    begin: Timestamp,
    end: Timestamp,
    seed: u64,
) -> Result<Vec<u8>, Error> {
    let mut random = Random::new(seed, METRICS_STREAM);
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer.write_record(METRICS_HEADER)?;
    let mut at = begin;
    while at <= end {
        let threads = run
            .threads
            .iter()
            .filter(|thread| thread.start <= at)
            .count() as u64;
        let cpu_tenths = 60 + 11 * threads + random.up_to(30);
        let heap = 420 + 6 * threads + random.up_to(20);
        let pool = 1 + threads / 5 + random.up_to(1);
        writer.write_record([
            METRICS_OFFSET
                .to_datetime(at)
                .strftime("%Y-%m-%d %H:%M:%S")
                .to_string(),
            format!("{}.{}", cpu_tenths / 10, cpu_tenths % 10),
            heap.to_string(),
            pool.to_string(),
        ])?;
        at = at.checked_add(METRICS_STEP)?;
    }
    bytes(writer)
}
