//! A run whose rows are written, ready for questions in SQL.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use datafusion::arrow::array::{ArrayRef, StringBuilder};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::ScalarValue;
use datafusion::common::cast::{as_timestamp_millisecond_array, as_uint32_array};
use datafusion::dataframe::DataFrameWriteOptions;
use datafusion::execution::memory_pool::FairSpillPool;
use datafusion::execution::runtime_env::RuntimeEnvBuilder;
use datafusion::prelude::{ParquetReadOptions, SessionConfig, SessionContext};
use redthread_core::{ElementId, ElementKind, TimeWindow, Timestamp};
use redthread_script::Script;

use crate::Error;

/// In milliseconds. All that is counted over time is counted in whole ones.
pub(crate) const BUCKET: i64 = 10_000;

/// What all questions about a run may use together. What needs more goes into temporary files.
#[derive(Debug, Clone)]
pub struct Resources {
    /// In bytes.
    pub memory: usize,
    pub partitions: usize,
    pub temporary: PathBuf,
}

impl Default for Resources {
    fn default() -> Self {
        Self {
            memory: 512 * 1024 * 1024,
            partitions: 4,
            temporary: std::env::temp_dir(),
        }
    }
}

pub struct Run {
    pub(crate) context: SessionContext,
    span: Option<TimeWindow>,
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
        let runtime = RuntimeEnvBuilder::new()
            .with_memory_pool(Arc::new(FairSpillPool::new(resources.memory)))
            .with_temp_file_path(&resources.temporary)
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
        let span = span(&context).await?;
        Ok(Self { context, span })
    }

    /// From the first start to the last end, with its pauses. `None` without rows.
    pub fn span(&self) -> Option<TimeWindow> {
        self.span
    }

    /// The most active threads in each bucket of 10 s, of one thread group or of the whole test.
    /// Only the end of a sample says how many there are, so in between it stays the same.
    pub async fn threads(
        &self,
        group: Option<ElementId>,
    ) -> Result<BTreeMap<Timestamp, u64>, Error> {
        let table = self.context.sql(THREADS_OF).await?;
        let group = ScalarValue::Utf8(group.map(|group| group.to_string()));
        let table = table.with_param_values(vec![("group", group)])?;
        let mut files: BTreeMap<u32, BTreeMap<i64, u64>> = BTreeMap::new();
        for batch in table.collect().await? {
            let file = as_uint32_array(batch.column(0))?;
            let at = as_timestamp_millisecond_array(batch.column(1))?;
            let count = as_uint32_array(batch.column(2))?;
            for row in 0..batch.num_rows() {
                let counts = files.entry(file.value(row)).or_default();
                counts.insert(at.value(row), count.value(row).into());
            }
        }
        let mut threads: BTreeMap<Timestamp, u64> = BTreeMap::new();
        for counts in files.into_values() {
            let mut following = counts.keys().copied().skip(1);
            for (&at, count) in &counts {
                let until = following.next().unwrap_or(at + BUCKET);
                for at in (at..until).step_by(BUCKET as usize) {
                    *threads.entry(Timestamp::from_millis(at)).or_default() += count;
                }
            }
        }
        Ok(threads)
    }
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
    SELECT file, bucket, thread_group, threads
    FROM (
        SELECT timed.file, timed.ended_in AS bucket, elements.thread_group,
               max(timed.group_threads) AS threads
        FROM timed JOIN elements ON elements.element = timed.element
        GROUP BY 1, 2, 3
        UNION ALL
        SELECT file, ended_in AS bucket, NULL AS thread_group, max(all_threads) AS threads
        FROM timed
        GROUP BY 1, 2
    )
    WHERE threads IS NOT NULL";

const THREADS_OF: &str = "
    SELECT file, bucket, threads FROM threads WHERE thread_group IS NOT DISTINCT FROM $group";

/// The kind and the thread group of each element that has rows. The kind is in the words of `rows`.
fn elements(script: &Script) -> Result<RecordBatch, Error> {
    let mut groups: HashMap<ElementId, ElementId> = HashMap::new();
    let mut ids = StringBuilder::new();
    let mut kinds = StringBuilder::new();
    let mut thread_groups = StringBuilder::new();
    // What is around an element comes before it.
    for one in &script.elements {
        let around = one.parent.and_then(|parent| groups.get(&parent));
        let group = around.copied().unwrap_or(one.id);
        groups.insert(one.id, group);
        let kind = match one.kind {
            ElementKind::Transaction { .. } => "transaction",
            ElementKind::Sampler => "request",
            ElementKind::ThreadGroup | ElementKind::Controller => continue,
        };
        ids.append_value(one.id.to_string());
        kinds.append_value(kind);
        thread_groups.append_value(group.to_string());
    }
    let columns: [(&str, ArrayRef); 3] = [
        ("element", Arc::new(ids.finish())),
        ("kind", Arc::new(kinds.finish())),
        ("thread_group", Arc::new(thread_groups.finish())),
    ];
    Ok(RecordBatch::try_from_iter(columns)?)
}

async fn register(context: &SessionContext, name: &str, path: &Path) -> Result<(), Error> {
    let path = path.to_string_lossy();
    let options = ParquetReadOptions::default().file_extension("");
    Ok(context.register_parquet(name, path, options).await?)
}

async fn span(context: &SessionContext) -> Result<Option<TimeWindow>, Error> {
    let table = context
        .sql("SELECT min(start), max(ended) FROM timed")
        .await?;
    let answer = table.collect().await?;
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
