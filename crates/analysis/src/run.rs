//! A run whose rows are written, ready for questions in SQL.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use datafusion::arrow::array::{ArrayRef, Int64Builder, StringBuilder};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::ScalarValue;
use datafusion::common::cast::{as_string_array, as_timestamp_millisecond_array, as_uint32_array};
use datafusion::dataframe::DataFrameWriteOptions;
use datafusion::execution::memory_pool::{FairSpillPool, PeakRecordingPool};
use datafusion::execution::runtime_env::RuntimeEnvBuilder;
use datafusion::prelude::{ParquetReadOptions, SessionConfig, SessionContext};
use redthread_core::{ElementId, ElementKind, TimeWindow, Timestamp};
use redthread_script::Script;

use crate::Error;
use crate::load::{self, Threads};
use crate::read::times;

/// In milliseconds. All that is counted over time is counted in whole ones.
pub(crate) const BUCKET: i64 = 10_000;

/// The start of the bucket that this time is in.
pub(crate) fn down_to_bucket(millis: i64) -> i64 {
    millis.div_euclid(BUCKET) * BUCKET
}

pub(crate) fn up_to_bucket(millis: i64) -> i64 {
    -down_to_bucket(-millis)
}

/// What all questions about a run may use together. What needs more goes into temporary files.
#[derive(Debug, Clone)]
pub struct Resources {
    /// In bytes, as is the disk.
    pub memory: usize,
    pub disk: u64,
    pub partitions: usize,
    pub temporary: PathBuf,
}

impl Default for Resources {
    fn default() -> Self {
        Self {
            memory: 512 * 1024 * 1024,
            disk: 20 * 1024 * 1024 * 1024,
            partitions: 4,
            temporary: std::env::temp_dir(),
        }
    }
}

pub struct Run {
    pub(crate) context: SessionContext,
    memory: Arc<PeakRecordingPool>,
    span: Option<TimeWindow>,
    pub(crate) names: Threads,
}

/// Those of each file and load generator. Without a script, or when only one made the file, it has
/// no name.
pub(crate) type Injectors = BTreeMap<(u32, String), Counts>;

/// The most threads and the last number of them in each 10 s in which a sample ends.
#[derive(Default)]
pub(crate) struct Counts(BTreeMap<i64, (u64, u64)>);

impl Counts {
    /// Only the end of a sample says how many there are, so in between it stays the same.
    pub(crate) fn at(&self, bucket: i64) -> u64 {
        match self.0.range(..=bucket).next_back() {
            Some((&at, &(most, _))) if at == bucket => most,
            Some((_, &(_, last))) => last,
            None => 0,
        }
    }

    fn add(&mut self, at: i64, most: u64, last: u64) {
        let counts = self.0.entry(at).or_default();
        *counts = (counts.0.max(most), counts.1.max(last));
    }
}

impl Run {
    /// `rows` is written by a [`RunWriter`](crate::RunWriter) with the same script. Two more files
    /// are written into `folder`: how many samples took each number of milliseconds, per element
    /// and 10 s, and the most active threads of each 10 s.
    pub async fn new(
        script: &Script,
        rows: &Path,
        folder: &Path,
        resources: &Resources,
    ) -> Result<Self, Error> {
        let memory = FairSpillPool::new(resources.memory);
        let memory = Arc::new(PeakRecordingPool::new(Arc::new(memory)));
        let runtime = RuntimeEnvBuilder::new()
            .with_memory_pool(memory.clone())
            .with_temp_file_path(&resources.temporary)
            .with_max_temp_directory_size(resources.disk)
            .build_arc()?;
        let config = SessionConfig::new().with_target_partitions(resources.partitions);
        let context = SessionContext::new_with_config_rt(config, runtime);
        context.register_batch("elements", elements(script)?)?;
        register(&context, "rows", rows).await?;
        let timed = context.sql(TIMED).await?.into_view();
        context.register_table("timed", timed)?;
        for (name, query) in [("counts", COUNTS), ("threads", THREADS)] {
            let path = folder.join(format!("{name}.parquet"));
            let options = DataFrameWriteOptions::new().with_single_file_output(true);
            let table = context.sql(query).await?;
            table
                .write_parquet(&path.to_string_lossy(), options, None)
                .await?;
            register(&context, name, &path).await?;
        }
        let span = span(&context, SPAN).await?;
        let names = load::threads(&context, &injectors(&context, None).await?).await?;
        Ok(Self {
            context,
            memory,
            span,
            names,
        })
    }

    /// The most bytes that the queries have used at once so far, as far as DataFusion counts them.
    pub fn peak_memory(&self) -> u64 {
        self.memory.max_reserved() as u64
    }

    /// Whether some files of the run only begin after the others have ended.
    pub async fn has_a_gap_between_files(&self) -> Result<bool, Error> {
        let answer = self.context.sql(FILES).await?.collect().await?;
        let mut last: Option<i64> = None;
        for batch in &answer {
            let (start, end) = (times(batch, 0)?, times(batch, 1)?);
            for row in 0..batch.num_rows() {
                if last.is_some_and(|last| last < start.value(row)) {
                    return Ok(true);
                }
                last = last.max(Some(end.value(row)));
            }
        }
        Ok(false)
    }

    /// From the first start to the last end, with its pauses. `None` without rows.
    pub fn span(&self) -> Option<TimeWindow> {
        self.span
    }

    /// From the first start to the last end in this thread group.
    pub(crate) async fn span_of(&self, group: ElementId) -> Result<Option<TimeWindow>, Error> {
        // An `ElementId` is a UUID, so it can't break out of the quotes.
        let query = format!(
            "{SPAN} JOIN elements ON elements.element = timed.element WHERE elements.thread_group = '{group}'"
        );
        span(&self.context, &query).await
    }

    /// The most active threads in each bucket of 10 s, of one thread group or of the whole test.
    /// Only the end of a sample says how many there are, so in between it stays the same. JMeter
    /// counts those of one injector, so all injectors are added up. In a file that already holds the
    /// total in every row, they count once.
    pub async fn threads(
        &self,
        group: Option<ElementId>,
    ) -> Result<BTreeMap<Timestamp, u64>, Error> {
        let mut injectors: Injectors = BTreeMap::new();
        for ((file, injector), counts) in self::injectors(&self.context, group).await? {
            let is_total = self.names.totals.contains(&file);
            let injector = if is_total { String::new() } else { injector };
            let together = injectors.entry((file, injector)).or_default();
            for (at, (most, last)) in counts.0 {
                together.add(at, most, last);
            }
        }
        let mut threads: BTreeMap<Timestamp, u64> = BTreeMap::new();
        for counts in injectors.into_values() {
            let counts = counts.0;
            let mut following = counts.keys().copied().skip(1);
            for (&at, &(most, last)) in &counts {
                *threads.entry(Timestamp::from_millis(at)).or_default() += most;
                let until = following.next().unwrap_or(at + BUCKET);
                for at in (at + BUCKET..until).step_by(BUCKET as usize) {
                    *threads.entry(Timestamp::from_millis(at)).or_default() += last;
                }
            }
        }
        Ok(threads)
    }
}

async fn injectors(context: &SessionContext, group: Option<ElementId>) -> Result<Injectors, Error> {
    let table = context.sql(THREADS_OF).await?;
    let group = ScalarValue::Utf8(group.map(|group| group.to_string()));
    let table = table.with_param_values(vec![("group", group)])?;
    let mut injectors: Injectors = BTreeMap::new();
    for batch in table.collect().await? {
        let file = as_uint32_array(batch.column(0))?;
        let injector = as_string_array(batch.column(1))?;
        let at = as_timestamp_millisecond_array(batch.column(2))?;
        let most = as_uint32_array(batch.column(3))?;
        let last = as_uint32_array(batch.column(4))?;
        for row in 0..batch.num_rows() {
            let injector = (file.value(row), injector.value(row).to_owned());
            let counts = injectors.entry(injector).or_default();
            counts.add(
                at.value(row),
                most.value(row).into(),
                last.value(row).into(),
            );
        }
    }
    Ok(injectors)
}

/// Every row with its end, which comes after the pauses that its time leaves out, and with the
/// 10 s in which it starts and ends.
const TIMED: &str = "
    SELECT *,
           arrow_cast(date_bin(INTERVAL '10 seconds', start),
                      'Timestamp(Millisecond, Some(\"UTC\"))') AS started_in,
           arrow_cast(date_bin(INTERVAL '10 seconds', ended),
                      'Timestamp(Millisecond, Some(\"UTC\"))') AS ended_in
    FROM (
        SELECT *,
               start + elapsed + coalesce(pauses, arrow_cast(0, 'Duration(Millisecond)')) AS ended
        FROM rows
    )";

const COUNTS: &str = "
    SELECT started_in AS bucket,
           coalesce(elements.kind, timed.kind) AS kind,
           timed.element,
           CASE WHEN timed.element IS NULL THEN timed.label END AS label,
           timed.elapsed,
           count(*) AS samples,
           count(*) FILTER (WHERE NOT timed.success) AS failures
    FROM timed LEFT JOIN elements ON elements.element = timed.element
    GROUP BY 1, 2, 3, 4, 5";

/// JMeter counts the threads when a sample ends. Without a thread group, it is the whole test.
const THREADS: &str = "
    SELECT file, injector, bucket, thread_group, threads, last
    FROM (
        SELECT timed.file, coalesce(timed.injector, '') AS injector, timed.ended_in AS bucket, elements.thread_group,
               max(timed.group_threads) AS threads,
               last_value(timed.group_threads ORDER BY timed.ended) AS last
        FROM timed JOIN elements ON elements.element = timed.element
        GROUP BY 1, 2, 3, 4
        UNION ALL
        SELECT file, coalesce(injector, '') AS injector, ended_in AS bucket, NULL AS thread_group, max(all_threads) AS threads,
               last_value(all_threads ORDER BY ended) AS last
        FROM timed
        GROUP BY 1, 2, 3
    )
    WHERE last IS NOT NULL";

const THREADS_OF: &str = "
    SELECT file, arrow_cast(injector, 'Utf8'), bucket, threads, last
    FROM threads
    WHERE thread_group IS NOT DISTINCT FROM $group";

/// The kind and the thread group of each element that has rows, its place in the script, and what it
/// is in directly inside the thread group, or itself. The kind is in the words of `rows`.
fn elements(script: &Script) -> Result<RecordBatch, Error> {
    let mut groups: HashMap<ElementId, ElementId> = HashMap::new();
    let mut ids = StringBuilder::new();
    let mut kinds = StringBuilder::new();
    let mut thread_groups = StringBuilder::new();
    let (mut places, mut parts) = (Int64Builder::new(), StringBuilder::new());
    let mut part_of: HashMap<ElementId, ElementId> = HashMap::new();
    // What is around an element comes before it.
    for (place, one) in (0_i64..).zip(&script.elements) {
        let around = one.parent.and_then(|parent| groups.get(&parent));
        let group = around.copied().unwrap_or(one.id);
        groups.insert(one.id, group);
        let part = one.parent.and_then(|parent| part_of.get(&parent).copied());
        let part = part.unwrap_or(one.id);
        if one.parent.is_some() {
            part_of.insert(one.id, part);
        }
        let kind = match one.kind {
            ElementKind::Transaction { .. } => "transaction",
            ElementKind::Sampler => "request",
            ElementKind::ThreadGroup | ElementKind::Controller => continue,
        };
        ids.append_value(one.id.to_string());
        kinds.append_value(kind);
        thread_groups.append_value(group.to_string());
        places.append_value(place);
        parts.append_value(part.to_string());
    }
    let columns: [(&str, ArrayRef); 5] = [
        ("element", Arc::new(ids.finish())),
        ("kind", Arc::new(kinds.finish())),
        ("thread_group", Arc::new(thread_groups.finish())),
        ("place", Arc::new(places.finish())),
        ("part", Arc::new(parts.finish())),
    ];
    Ok(RecordBatch::try_from_iter(columns)?)
}

async fn register(context: &SessionContext, name: &str, path: &Path) -> Result<(), Error> {
    let path = path.to_string_lossy();
    let options = ParquetReadOptions::default().file_extension("");
    Ok(context.register_parquet(name, path, options).await?)
}

const FILES: &str =
    "SELECT min(start) AS start, max(ended) FROM timed GROUP BY file ORDER BY start";

const SPAN: &str = "SELECT min(start), max(ended) FROM timed";

async fn span(context: &SessionContext, query: &str) -> Result<Option<TimeWindow>, Error> {
    let answer = context.sql(query).await?.collect().await?;
    let Some(first) = answer.first() else {
        return Ok(None);
    };
    let time = |column: usize| -> Result<Option<Timestamp>, Error> {
        let times = as_timestamp_millisecond_array(first.column(column))?;
        Ok(times.iter().next().flatten().map(Timestamp::from_millis))
    };
    let (Some(start), Some(end)) = (time(0)?, time(1)?) else {
        return Ok(None);
    };
    Ok(TimeWindow::new(start, end).ok())
}
