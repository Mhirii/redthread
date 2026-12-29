//! What a JTL row holds, and the metrics CSV.

use jiff::tz::Offset;
use jiff::{SignedDuration, Timestamp};

use crate::Error;
use crate::random::Random;
use crate::script::ThreadGroup;
use crate::simulate::{Row, Run, Thread};

pub(crate) const JTL_HEADER: [&str; 17] = [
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
/// Connections to the database.
const POOL_SIZE: u64 = 20;
const METRICS_STREAM: u64 = u64::MAX;

pub(crate) fn bytes(writer: csv::Writer<Vec<u8>>) -> Result<Vec<u8>, Error> {
    writer
        .into_inner()
        .map_err(|error| Error::Io(error.into_error()))
}

fn active(thread: &Thread, end: Timestamp, at: Timestamp) -> bool {
    thread.start <= at && (at < end || at <= thread.stop)
}

/// The values of one row, in the order of [`JTL_HEADER`], with the time in milliseconds.
/// With `second_from`, a second load generator has the threads of each group from this one on. Each
/// only counts its own.
pub(crate) fn values(
    groups: &[ThreadGroup],
    run: &Run,
    end: Timestamp,
    row: &Row,
    second_from: Option<u32>,
) -> [String; 17] {
    let is_second = |thread: u32| second_from.is_some_and(|from| thread >= from);
    let generator = match second_from {
        Some(_) if is_second(row.thread) => "load-b-",
        Some(_) => "load-a-",
        None => "",
    };
    let mut in_group = 0_u32;
    let mut all = 0_u32;
    for thread in &run.threads {
        let is_same = is_second(thread.number) == is_second(row.thread);
        if is_same && active(thread, end, row.finish) {
            all += 1;
            in_group += u32::from(thread.group == row.group);
        }
    }
    let name = groups.get(row.group).map_or("", |group| group.name);
    [
        row.start.as_millisecond().to_string(),
        row.elapsed.as_millis().to_string(),
        row.label.clone(),
        row.code.to_owned(),
        row.message.clone(),
        format!("{generator}{name} {}-{}", row.group + 1, row.thread),
        row.data_type.to_owned(),
        row.success.to_string(),
        String::new(),
        row.bytes.to_string(),
        row.sent_bytes.to_string(),
        in_group.to_string(),
        all.to_string(),
        row.url.clone().unwrap_or_else(|| "null".to_owned()),
        row.latency.as_millis().to_string(),
        row.idle.as_millis().to_string(),
        row.connect.as_millis().to_string(),
    ]
}

/// Follows the number of running threads, with a little noise. The pool may be full from some time
/// on.
pub(crate) fn metrics(
    run: &Run,
    begin: Timestamp,
    end: Timestamp,
    seed: u64,
    pool_full_from: Option<Timestamp>,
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
        let usual = 1 + threads / 5 + random.up_to(1);
        let pool = match pool_full_from {
            Some(full) if full <= at => POOL_SIZE,
            _ => usual,
        };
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
