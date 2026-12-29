//! One question in SQL about a run, asked by an agent or by a card. It only reads, and it has
//! limits.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use datafusion::arrow::array::{Array, ArrayRef, AsArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{
    DataType, Float64Type, Int64Type, TimeUnit, TimestampMillisecondType, UInt64Type,
};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::arrow::util::display::{ArrayFormatter, FormatOptions};
use datafusion::common::ScalarValue;
use datafusion::common::tree_node::{Transformed, TreeNode};
use datafusion::error::DataFusionError;
use datafusion::execution::context::SQLOptions;
use datafusion::execution::memory_pool::FairSpillPool;
use datafusion::execution::object_store::ObjectStoreUrl;
use datafusion::execution::runtime_env::RuntimeEnvBuilder;
use datafusion::logical_expr::{
    ColumnarValue, Expr, LogicalPlan, LogicalPlanBuilder, ScalarUDF, Volatility, and, create_udf,
};
use datafusion::physical_plan::coop::CooperativeExec;
use datafusion::physical_plan::{ExecutionPlan, execute_stream};
use datafusion::prelude::{ParquetReadOptions, SessionConfig, SessionContext, col, lit};
use datafusion::sql::parser::Statement;
use datafusion::sql::resolve::resolve_table_references;
use datafusion::sql::sqlparser::ast::Statement as Sql;
use futures_util::StreamExt;
use redthread_core::{TimeWindow, Timestamp};
use tokio::runtime::Builder;
use tokio::sync::oneshot;

use crate::run::Resources;
use crate::stored::{Shelf, StoredRun};

pub const MAX_ROWS: usize = 500;
/// Of an answer, as JSON.
pub const MAX_BYTES: usize = 256 * 1024;
/// Of the SQL, in characters. As much as a card holds.
const MAX_SQL: usize = 20_000;
/// Of what DataFusion says about a mistake, in characters.
const MAX_WORDS: usize = 1_000;

/// The columns that a query sees. Lengths of time are whole milliseconds here, so that they can be
/// added up and compared like any number.
const TABLES: [(&str, &[&str], &[&str]); 3] = [
    (
        "rows",
        &[
            "file",
            "row",
            "line",
            "kind",
            "start",
            "elapsed",
            "pauses",
            "element",
            "found",
            "label",
            "code",
            "success",
            "thread",
            "injector",
            "all_threads",
            "group_threads",
            "bytes",
            "latency",
            "connect",
            "recorded_as",
            "recorded",
        ],
        &["elapsed", "pauses", "latency", "connect"],
    ),
    (
        "needs",
        &[
            "file",
            "row",
            "start",
            "success",
            "thread",
            "iteration",
            "element",
            "failed_rows",
            "dependencies",
        ],
        &[],
    ),
    (
        "counts",
        &[
            "bucket", "kind", "element", "label", "elapsed", "samples", "failures",
        ],
        &["elapsed"],
    ),
];

/// Columns that older files don't have, all of them texts.
const ADDED: [&str; 2] = ["recorded_as", "recorded"];

pub struct Question {
    pub run: StoredRun,
    pub sql: String,
    /// Which requests `rows` holds: those that started in it, its two ends included. Without one,
    /// there is no `rows`.
    pub window: Option<TimeWindow>,
}

/// One value of an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Nothing,
    Yes(bool),
    Whole(i64),
    Number(f64),
    At(Timestamp),
    Text(String),
}

impl Cell {
    /// About as much as it takes in JSON, and never less.
    fn size(&self) -> usize {
        match self {
            Self::Nothing | Self::Yes(_) => 6,
            Self::Whole(_) => 21,
            Self::Number(_) => 25,
            Self::At(_) => 34,
            Self::Text(text) => {
                let escaped = text.bytes().map(|byte| match byte {
                    0..0x20 => 6,
                    b'"' | b'\\' => 2,
                    _ => 1,
                });
                escaped.sum::<usize>() + 3
            }
        }
    }
}

/// Which limit an answer reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Rows,
    Bytes,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// `None` when this is all of it.
    pub cut: Option<Cut>,
}

/// What only the one who asked may read, because it can quote the query. Neither a log nor an error
/// shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct Sentence(String);

impl Sentence {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    pub fn for_the_caller(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Sentence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(only for the caller)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QueryError {
    /// It isn't allowed, or it is wrong.
    #[error("the query was refused")]
    Refused(Sentence),
    #[error("the query needs more memory than it may use")]
    TooBig,
    #[error("the query took too long")]
    TooSlow,
    #[error("the rows of a run can't be read")]
    Unreadable,
    #[error("a query can't be started")]
    NotStarted,
}

fn refuse(text: impl Into<String>) -> QueryError {
    QueryError::Refused(Sentence::new(text))
}

/// Answers through `tell`, and stops when nobody waits for that any more. Returns once nothing of
/// the query is left, so call it off the async threads. It has threads of its own, because some
/// queries keep one busy for long.
pub fn answer(
    question: Question,
    resources: &Resources,
    mut tell: oneshot::Sender<Result<Answer, QueryError>>,
) {
    let runtime = Builder::new_multi_thread()
        .worker_threads(resources.partitions)
        .thread_name("query")
        .enable_all()
        .build();
    let Ok(runtime) = runtime else {
        let _ = tell.send(Err(QueryError::NotStarted));
        return;
    };
    let stop = Stop::default();
    let work = runtime.spawn(ask(question, resources.clone(), stop.clone()));
    let done = runtime.block_on(async {
        tokio::select! {
            // It panicked, which is a mistake in DataFusion.
            done = work => Some(done.unwrap_or(Err(QueryError::NotStarted))),
            () = tell.closed() => None,
        }
    });
    stop.0.store(true, Ordering::Relaxed);
    if let Some(done) = done {
        let _ = tell.send(done);
    }
    // Dropping the runtime waits for what still runs, which `stop` ends.
}

/// Turns true when nobody needs the query any more.
#[derive(Clone, Default)]
struct Stop(Arc<AtomicBool>);

impl Stop {
    /// A condition that always holds, and that fails once the query has to stop. A join can compare
    /// for minutes without a break when nothing fits, so it stands in front of its condition.
    fn condition(&self) -> ScalarUDF {
        let stop = self.0.clone();
        let check = move |_: &[ColumnarValue]| {
            if stop.load(Ordering::Relaxed) {
                return Err(DataFusionError::Execution("stopped".to_owned()));
            }
            Ok(ColumnarValue::Scalar(ScalarValue::Boolean(Some(true))))
        };
        create_udf(
            "still_wanted",
            Vec::new(),
            DataType::Boolean,
            Volatility::Volatile,
            Arc::new(check),
        )
    }

    fn in_joins(&self, plan: LogicalPlan) -> Result<LogicalPlan, DataFusionError> {
        let condition = self.condition();
        let done = plan.transform_up_with_subqueries(|plan| {
            Ok(match plan {
                LogicalPlan::Join(mut join) if join.filter.is_some() => {
                    let filter = join.filter.take();
                    join.filter = filter.map(|filter| and(condition.call(Vec::new()), filter));
                    Transformed::yes(LogicalPlan::Join(join))
                }
                other => Transformed::no(other),
            })
        });
        Ok(done?.data)
    }
}

async fn ask(question: Question, resources: Resources, stop: Stop) -> Result<Answer, QueryError> {
    let broken = Arc::new(AtomicBool::new(false));
    let done = ask_here(question, &resources, &stop, &broken).await;
    if done.is_err() && broken.load(Ordering::Relaxed) {
        return Err(QueryError::Unreadable);
    }
    done
}

async fn ask_here(
    question: Question,
    resources: &Resources,
    stop: &Stop,
    broken: &Arc<AtomicBool>,
) -> Result<Answer, QueryError> {
    let Question { run, sql, window } = question;
    if sql.chars().count() > MAX_SQL {
        return Err(refuse(format!(
            "The query is longer than {MAX_SQL} characters. Write a shorter one."
        )));
    }
    let runtime = RuntimeEnvBuilder::new()
        .with_memory_pool(Arc::new(FairSpillPool::new(resources.memory)))
        .with_temp_file_path(&resources.temporary)
        .with_max_temp_directory_size(resources.disk)
        .build_arc()
        .map_err(|_| QueryError::NotStarted)?;
    let mut config = SessionConfig::new().with_target_partitions(resources.partitions);
    // It would make rows out of nothing, as `generate_series` does.
    config.options_mut().execution.enable_recursive_ctes = false;
    let context = SessionContext::new_with_config_rt(config, runtime);
    let functions: Vec<String> = context.state().table_functions().keys().cloned().collect();
    for name in functions {
        context.deregister_udtf(&name);
    }

    let statement = context.state().sql_to_statement(&sql, &dialect());
    let statement = statement.map_err(|error| in_words(&error))?;
    let is_select =
        matches!(&statement, Statement::Statement(sql) if matches!(**sql, Sql::Query(_)));
    if !is_select {
        return Err(refuse(ONLY_READS));
    }
    let used = used_tables(&statement, window.is_some())?;
    let address = ObjectStoreUrl::parse("run://files").map_err(|_| QueryError::NotStarted)?;
    let shelf = Shelf {
        run,
        broken: Arc::clone(broken),
    };
    context.register_object_store(address.as_ref(), Arc::new(shelf));
    for table in used {
        add_table(&context, table, window)
            .await
            .map_err(|error| in_words(&error))?;
    }

    let state = context.state();
    let plan = state.statement_to_plan(statement).await;
    let plan = plan.map_err(|error| in_words(&error))?;
    SQLOptions::new()
        .with_allow_ddl(false)
        .with_allow_dml(false)
        .with_allow_statements(false)
        .verify_plan(&plan)
        .map_err(|_| refuse(ONLY_READS))?;
    run_plan(&context, plan, stop)
        .await
        .map_err(|error| in_words(&error))
}

const ONLY_READS: &str = "A query only reads. Write one SELECT, without anything that writes, \
                          creates, copies or sets something.";

fn dialect() -> datafusion::common::config::Dialect {
    datafusion::common::config::Dialect::Generic
}

/// The tables of ours that it reads, once it reads nothing else.
fn used_tables(statement: &Statement, has_window: bool) -> Result<Vec<&'static str>, QueryError> {
    let found = resolve_table_references(statement, true);
    let (tables, _) = found.map_err(|error| in_words(&error))?;
    let mut used = Vec::new();
    for table in tables {
        let ours = TABLES.iter().find(|(name, ..)| {
            table.schema().is_none() && table.catalog().is_none() && table.table() == *name
        });
        let Some((name, ..)) = ours else {
            return Err(refuse(format!(
                "There is no table {table} here. A query reads only the tables rows, needs and \
                 counts of its one run: no file or address, no other run, and no function that \
                 makes rows."
            )));
        };
        if *name == "rows" && !has_window {
            return Err(refuse(
                "A query on rows needs a time window, given beside the SQL. For the whole run, \
                 use counts.",
            ));
        }
        used.push(*name);
    }
    Ok(used)
}

async fn add_table(
    context: &SessionContext,
    table: &'static str,
    window: Option<TimeWindow>,
) -> Result<(), DataFusionError> {
    let options = ParquetReadOptions::default().file_extension("");
    let mut data = context
        .read_parquet(format!("run://files/{table}"), options)
        .await?;
    if table == "rows"
        && let Some(window) = window
    {
        let at = |time: Timestamp| {
            let zone = Some("UTC".into());
            lit(ScalarValue::TimestampMillisecond(
                Some(time.as_millis()),
                zone,
            ))
        };
        data = data.filter(col("start").between(at(window.start()), at(window.end())))?;
    }
    let (_, columns, lengths) = TABLES
        .iter()
        .find(|(name, ..)| *name == table)
        .ok_or_else(|| DataFusionError::Plan("unknown table".to_owned()))?;
    let shown = columns.iter().map(|name| {
        // A run that was analyzed before there was such a column.
        if ADDED.contains(name) && !data.schema().has_column_with_unqualified_name(name) {
            lit(ScalarValue::Utf8(None)).alias(*name)
        } else if lengths.contains(name) {
            datafusion::logical_expr::cast(col(*name), DataType::Int64).alias(*name)
        } else {
            col(*name)
        }
    });
    let shown: Vec<Expr> = shown.collect();
    context.register_table(table, data.select(shown)?.into_view())?;
    Ok(())
}

async fn run_plan(
    context: &SessionContext,
    plan: LogicalPlan,
    stop: &Stop,
) -> Result<Answer, DataFusionError> {
    let state = context.state();
    // One more says that there are more.
    let plan = LogicalPlanBuilder::from(plan)
        .limit(0, Some(MAX_ROWS + 1))?
        .build()?;
    let plan = stop.in_joins(state.optimize(&plan)?)?;
    let plan = state.query_planner().create_physical_plan(&plan, &state);
    let plan = with_breaks(plan.await?)?;
    let schema = plan.schema();
    let mut answer = Answer {
        columns: schema.fields().iter().map(|it| it.name().clone()).collect(),
        rows: Vec::new(),
        cut: None,
    };
    let names = answer.columns.iter().map(|name| name.len() + 3);
    let mut size: usize = names.sum::<usize>() + 100;
    let mut batches = execute_stream(plan, context.task_ctx())?;
    while let Some(batch) = batches.next().await {
        for row in cells(&batch?)? {
            size += row.iter().map(Cell::size).sum::<usize>() + 3;
            answer.cut = if answer.rows.len() == MAX_ROWS {
                Some(Cut::Rows)
            } else if size > MAX_BYTES {
                Some(Cut::Bytes)
            } else {
                None
            };
            if answer.cut.is_some() {
                return Ok(answer);
            }
            answer.rows.push(row);
        }
    }
    Ok(answer)
}

/// A join can make billions of rows from a few, and what counts them never waits for anything. With
/// this it lets go of its thread now and then, and can be stopped there.
fn with_breaks(plan: Arc<dyn ExecutionPlan>) -> Result<Arc<dyn ExecutionPlan>, DataFusionError> {
    let done = plan.transform_up(|plan| {
        Ok(if plan.name().contains("Join") {
            let plan: Arc<dyn ExecutionPlan> = Arc::new(CooperativeExec::new(plan));
            Transformed::yes(plan)
        } else {
            Transformed::no(plan)
        })
    });
    Ok(done?.data)
}

/// The rows of a batch, as an answer holds them.
fn cells(batch: &RecordBatch) -> Result<Vec<Vec<Cell>>, DataFusionError> {
    let mut rows = vec![Vec::with_capacity(batch.num_columns()); batch.num_rows()];
    for column in batch.columns() {
        for (row, cell) in rows.iter_mut().zip(cells_of(column)?) {
            row.push(cell);
        }
    }
    Ok(rows)
}

fn cells_of(column: &ArrayRef) -> Result<Vec<Cell>, DataFusionError> {
    let or_nothing = |cell: Option<Cell>| cell.unwrap_or(Cell::Nothing);
    let as_type = |of: &DataType| cast(column, of);
    Ok(match column.data_type() {
        DataType::Null => vec![Cell::Nothing; column.len()],
        DataType::Boolean => {
            let values = column.as_boolean().iter();
            values.map(|it| or_nothing(it.map(Cell::Yes))).collect()
        }
        DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::Int64
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32 => whole(&as_type(&DataType::Int64)?),
        DataType::Duration(_) => {
            let millis = as_type(&DataType::Duration(TimeUnit::Millisecond))?;
            whole(&cast(&millis, &DataType::Int64)?)
        }
        DataType::UInt64 => {
            let values = column.as_primitive::<UInt64Type>().iter();
            #[expect(clippy::cast_precision_loss, reason = "too big for a whole number")]
            let cell = |it| i64::try_from(it).map_or(Cell::Number(it as f64), Cell::Whole);
            values.map(|it| or_nothing(it.map(cell))).collect()
        }
        DataType::Float16
        | DataType::Float32
        | DataType::Float64
        | DataType::Decimal32(..)
        | DataType::Decimal64(..)
        | DataType::Decimal128(..)
        | DataType::Decimal256(..) => {
            let values = as_type(&DataType::Float64)?;
            let values = values.as_primitive::<Float64Type>().iter();
            values.map(|it| or_nothing(it.map(Cell::Number))).collect()
        }
        DataType::Timestamp(..) => {
            let zone = Some("UTC".into());
            let values = as_type(&DataType::Timestamp(TimeUnit::Millisecond, zone))?;
            let values = values.as_primitive::<TimestampMillisecondType>().iter();
            let cell = |it| Cell::At(Timestamp::from_millis(it));
            values.map(|it| or_nothing(it.map(cell))).collect()
        }
        _ => {
            let options = FormatOptions::default();
            let text = ArrayFormatter::try_new(column, &options)?;
            let cell = |row| {
                if column.is_null(row) {
                    return Ok(Cell::Nothing);
                }
                Ok(Cell::Text(text.value(row).try_to_string()?))
            };
            let cells: Result<_, DataFusionError> = (0..column.len()).map(cell).collect();
            cells?
        }
    })
}

fn whole(values: &ArrayRef) -> Vec<Cell> {
    let values = values.as_primitive::<Int64Type>().iter();
    values
        .map(|it| it.map_or(Cell::Nothing, Cell::Whole))
        .collect()
}

/// What DataFusion says, for the one who wrote the query.
fn in_words(error: &DataFusionError) -> QueryError {
    if matches!(error.find_root(), DataFusionError::ResourcesExhausted(_)) {
        return QueryError::TooBig;
    }
    let words: String = error.strip_backtrace().chars().take(MAX_WORDS).collect();
    refuse(format!("The query can't be run. {words}"))
}
