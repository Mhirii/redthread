//! The job queue. Nothing outside this file knows that it is `graphile_worker`.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use graphile_worker::{
    IntoTaskHandlerResult, TaskHandler, WorkerContext, WorkerOptions, WorkerRecoveryConfig,
    WorkerUtils,
};
use jiff::SignedDuration;
use opentelemetry::trace::{SpanContext, SpanId, TraceContextExt, TraceFlags, TraceId, TraceState};
use opentelemetry::{Context, KeyValue, global};
use redthread_core::{FileId, ProjectId, RunId};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use tracing::Instrument;
use tracing::field::Empty;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use uuid::Uuid;

use crate::{AnalysisId, MatchingId, ReadingId, Result, StorageError, Store};

/// The work behind each job. Every job must be safe to run twice.
pub trait Jobs: Send + Sync + 'static {
    /// Runs every hour, once for all replicas.
    fn clean_up(&self) -> impl Future<Output = Result<()>> + Send;

    fn read_file(&self, id: ReadingId) -> impl Future<Output = Result<()>> + Send;

    fn match_script(&self, id: MatchingId) -> impl Future<Output = Result<()>> + Send;

    /// Runs one at a time, for all replicas together.
    fn analyze_run(&self, id: AnalysisId) -> impl Future<Output = Result<()>> + Send;

    /// Deletes everything of a project, once someone asked for that.
    fn obliterate_project(&self, id: ProjectId) -> impl Future<Output = Result<()>> + Send;
}

#[derive(Clone, Copy, Debug)]
pub struct WorkerSettings {
    pub concurrency: usize,
    /// How long a worker can stay silent before another one takes its jobs.
    pub recovery: Duration,
    /// How long running jobs get to finish when stopping.
    pub grace: Duration,
}

type Work = Pin<Box<dyn Future<Output = Result<()>> + Send>>;

#[derive(Clone)]
struct CleanUpWork(Arc<dyn Fn() -> Work + Send + Sync>);

impl fmt::Debug for CleanUpWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CleanUpWork")
    }
}

/// A line without a payload sends `null`, which no job accepts.
const SCHEDULE: &str = "0 * * * * clean_up {}";

#[derive(Serialize, Deserialize)]
struct CleanUp {}

impl TaskHandler for CleanUp {
    const IDENTIFIER: &'static str = "clean_up";

    async fn run(self, context: WorkerContext) -> impl IntoTaskHandlerResult {
        let Some(work) = context.get_ext::<CleanUpWork>() else {
            return Err("the job has no code".to_owned());
        };
        observed(Self::IDENTIFIER, None, (work.0)()).await
    }
}

#[derive(Clone)]
struct ReadFileWork(Arc<dyn Fn(ReadingId) -> Work + Send + Sync>);

impl fmt::Debug for ReadFileWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ReadFileWork")
    }
}

#[derive(Serialize, Deserialize)]
struct ReadFile {
    file: Uuid,
    version: i32,
    /// The span that asked for it, as a `traceparent`.
    trace: Option<String>,
}

impl TaskHandler for ReadFile {
    const IDENTIFIER: &'static str = "read_file";

    async fn run(self, context: WorkerContext) -> impl IntoTaskHandlerResult {
        let Some(work) = context.get_ext::<ReadFileWork>() else {
            return Err("the job has no code".to_owned());
        };
        let id = ReadingId {
            file: FileId(self.file.as_u128()),
            version: self.version,
        };
        let parent = self.trace.as_deref().and_then(read_trace);
        observed(Self::IDENTIFIER, parent, (work.0)(id)).await
    }
}

#[derive(Clone)]
struct MatchScriptWork(Arc<dyn Fn(MatchingId) -> Work + Send + Sync>);

impl fmt::Debug for MatchScriptWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MatchScriptWork")
    }
}

#[derive(Serialize, Deserialize)]
struct MatchScript {
    run: Uuid,
    version: i32,
    trace: Option<String>,
}

impl TaskHandler for MatchScript {
    const IDENTIFIER: &'static str = "match_script";

    async fn run(self, context: WorkerContext) -> impl IntoTaskHandlerResult {
        let Some(work) = context.get_ext::<MatchScriptWork>() else {
            return Err("the job has no code".to_owned());
        };
        let id = MatchingId {
            run: RunId(self.run.as_u128()),
            version: self.version,
        };
        let parent = self.trace.as_deref().and_then(read_trace);
        observed(Self::IDENTIFIER, parent, (work.0)(id)).await
    }
}

#[derive(Clone)]
struct AnalyzeRunWork(Arc<dyn Fn(AnalysisId) -> Work + Send + Sync>);

impl fmt::Debug for AnalyzeRunWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AnalyzeRunWork")
    }
}

#[derive(Serialize, Deserialize)]
struct AnalyzeRun {
    run: Uuid,
    version: i32,
    trace: Option<String>,
}

impl TaskHandler for AnalyzeRun {
    const IDENTIFIER: &'static str = "analyze_run";

    async fn run(self, context: WorkerContext) -> impl IntoTaskHandlerResult {
        let Some(work) = context.get_ext::<AnalyzeRunWork>() else {
            return Err("the job has no code".to_owned());
        };
        let id = AnalysisId {
            run: RunId(self.run.as_u128()),
            version: self.version,
        };
        let parent = self.trace.as_deref().and_then(read_trace);
        observed(Self::IDENTIFIER, parent, (work.0)(id)).await
    }
}

#[derive(Clone)]
struct ObliterateProjectWork(Arc<dyn Fn(ProjectId) -> Work + Send + Sync>);

impl fmt::Debug for ObliterateProjectWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ObliterateProjectWork")
    }
}

#[derive(Serialize, Deserialize)]
struct ObliterateProject {
    project: Uuid,
    trace: Option<String>,
}

impl TaskHandler for ObliterateProject {
    const IDENTIFIER: &'static str = "obliterate_project";

    async fn run(self, context: WorkerContext) -> impl IntoTaskHandlerResult {
        let Some(work) = context.get_ext::<ObliterateProjectWork>() else {
            return Err("the job has no code".to_owned());
        };
        let id = ProjectId(self.project.as_u128());
        let parent = self.trace.as_deref().and_then(read_trace);
        observed(Self::IDENTIFIER, parent, (work.0)(id)).await
    }
}

/// The jobs in it run one after the other. An analysis takes long, so with more at once, uploads
/// could be left without a worker.
const ANALYSES: &str = "analyses";

/// Asks for a file to be read, once the transaction is committed and `wait` is over. Takes the place
/// of a job for the same file that hasn't started.
pub(crate) async fn add_reading(
    connection: &mut PgConnection,
    id: ReadingId,
    wait: SignedDuration,
) -> Result<()> {
    let job = ReadFile {
        file: Uuid::from_u128(id.file.0),
        version: id.version,
        trace: write_trace(),
    };
    add_job(
        connection,
        ReadFile::IDENTIFIER,
        Json(&job),
        format!("read {}", id.file),
        None,
        wait,
    )
    .await
}

/// Asks for the script results of a run, in the same way.
pub(crate) async fn add_matching(
    connection: &mut PgConnection,
    id: MatchingId,
    wait: SignedDuration,
) -> Result<()> {
    let job = MatchScript {
        run: Uuid::from_u128(id.run.0),
        version: id.version,
        trace: write_trace(),
    };
    add_job(
        connection,
        MatchScript::IDENTIFIER,
        Json(&job),
        format!("match {}", id.run),
        None,
        wait,
    )
    .await
}

/// Asks for the analysis of a run, in the same way.
pub(crate) async fn add_analysis(
    connection: &mut PgConnection,
    id: AnalysisId,
    wait: SignedDuration,
) -> Result<()> {
    let job = AnalyzeRun {
        run: Uuid::from_u128(id.run.0),
        version: id.version,
        trace: write_trace(),
    };
    add_job(
        connection,
        AnalyzeRun::IDENTIFIER,
        Json(&job),
        analysis_key(id.run),
        Some(ANALYSES),
        wait,
    )
    .await
}

fn analysis_key(run: RunId) -> String {
    format!("analyze {run}")
}

/// Asks for everything of a project to be deleted, in the same way.
pub(crate) async fn add_obliteration(
    connection: &mut PgConnection,
    project: ProjectId,
    wait: SignedDuration,
) -> Result<()> {
    let job = ObliterateProject {
        project: Uuid::from_u128(project.0),
        trace: write_trace(),
    };
    add_job(
        connection,
        ObliterateProject::IDENTIFIER,
        Json(&job),
        obliteration_key(project),
        None,
        wait,
    )
    .await
}

fn obliteration_key(project: ProjectId) -> String {
    format!("obliterate {project}")
}

/// Whether a job to delete this project waits or runs.
pub(crate) async fn has_obliteration(
    connection: &mut PgConnection,
    project: ProjectId,
) -> Result<bool> {
    has_job(connection, obliteration_key(project)).await
}

/// Removes the jobs for these files and runs that no worker has. It goes by what is in them,
/// because one that was replaced while it ran has lost its key.
pub(crate) async fn remove_waiting(connection: &mut PgConnection, named: &[Uuid]) -> Result<()> {
    sqlx::query(
        "DELETE FROM graphile_worker._private_jobs WHERE locked_at IS NULL
             AND coalesce(payload->>'file', payload->>'run') = ANY($1::uuid[]::text[])",
    )
    .bind(named)
    .execute(connection)
    .await?;
    Ok(())
}

/// Whether a worker has a job for one of these files and runs.
pub(crate) async fn has_running(connection: &mut PgConnection, named: &[Uuid]) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM graphile_worker._private_jobs WHERE locked_at IS NOT NULL
             AND coalesce(payload->>'file', payload->>'run') = ANY($1::uuid[]::text[]))",
    )
    .bind(named)
    .fetch_one(connection)
    .await?)
}

/// Whether a job for the analysis of a run waits or runs.
pub(crate) async fn has_analysis(connection: &mut PgConnection, run: RunId) -> Result<bool> {
    has_job(connection, analysis_key(run)).await
}

async fn has_job(connection: &mut PgConnection, key: String) -> Result<bool> {
    let query = "SELECT EXISTS (SELECT FROM graphile_worker.jobs
                     WHERE key = $1
                         AND (locked_at IS NOT NULL OR attempts < max_attempts))";
    Ok(sqlx::query_scalar(query)
        .bind(key)
        .fetch_one(connection)
        .await?)
}

async fn add_job<T: Serialize + Sync>(
    connection: &mut PgConnection,
    name: &str,
    job: Json<&T>,
    key: String,
    queue: Option<&str>,
    wait: SignedDuration,
) -> Result<()> {
    sqlx::query(
        "SELECT graphile_worker.add_job(
             identifier => $1, payload => $2::json, job_key => $3,
             queue_name => $4, run_at => now() + make_interval(secs => $5))",
    )
    .bind(name)
    .bind(job)
    .bind(key)
    .bind(queue)
    .bind(wait.as_secs_f64())
    .execute(connection)
    .await?;
    Ok(())
}

/// The current span, in the form of the W3C.
fn write_trace() -> Option<String> {
    let context = tracing::Span::current().context();
    let span = context.span().span_context().clone();
    span.is_valid().then(|| {
        let flags = span.trace_flags().to_u8();
        format!("00-{}-{}-{flags:02x}", span.trace_id(), span.span_id())
    })
}

fn read_trace(text: &str) -> Option<Context> {
    let mut parts = text.split('-').skip(1);
    let span = SpanContext::new(
        TraceId::from_hex(parts.next()?).ok()?,
        SpanId::from_hex(parts.next()?).ok()?,
        TraceFlags::new(u8::from_str_radix(parts.next()?, 16).ok()?),
        true,
        TraceState::default(),
    );
    span.is_valid()
        .then(|| Context::new().with_remote_span_context(span))
}

/// Creates the queue's own tables. Safe to run from several replicas at once.
pub(crate) async fn migrate(pool: &PgPool) -> Result<()> {
    WorkerUtils::new(pool.clone(), "graphile_worker")
        .migrate()
        .await
        .map_err(|error| StorageError::Queue(error.to_string()))
}

/// Gives a job its span, its metrics and a log line when it fails.
async fn observed(job: &'static str, parent: Option<Context>, work: Work) -> Result<(), String> {
    let span = tracing::info_span!("job", otel.name = job, job, trace_id = Empty);
    if let Some(parent) = parent {
        // Only fails when nothing collects traces.
        let _ = span.set_parent(parent);
    }
    let trace = span.context().span().span_context().trace_id();
    span.record("trace_id", trace.to_string());
    let started = Instant::now();
    let result = async {
        let result = work.await;
        match &result {
            Ok(()) => tracing::info!("job done"),
            Err(error) => tracing::error!(%error, "job failed"),
        }
        result
    }
    .instrument(span)
    .await;
    let outcome = if result.is_ok() { "done" } else { "failed" };
    global::meter("redthread")
        .f64_histogram("redthread.job.duration")
        .with_unit("s")
        .build()
        .record(
            started.elapsed().as_secs_f64(),
            &[KeyValue::new("job", job), KeyValue::new("outcome", outcome)],
        );
    result.map_err(|error| error.to_string())
}

/// Takes jobs until `stop` completes, then lets the running ones finish.
pub async fn run_worker(
    store: &Store,
    settings: WorkerSettings,
    jobs: impl Jobs,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let queue_error = |error: &dyn fmt::Display| StorageError::Queue(error.to_string());
    let jobs = Arc::new(jobs);
    let cleaner = Arc::clone(&jobs);
    let clean_up = CleanUpWork(Arc::new(move || {
        let jobs = Arc::clone(&cleaner);
        Box::pin(async move { jobs.clean_up().await })
    }));
    let matcher = Arc::clone(&jobs);
    let match_script = MatchScriptWork(Arc::new(move |id| {
        let jobs = Arc::clone(&matcher);
        Box::pin(async move { jobs.match_script(id).await })
    }));
    let analyst = Arc::clone(&jobs);
    let analyze_run = AnalyzeRunWork(Arc::new(move |id| {
        let jobs = Arc::clone(&analyst);
        Box::pin(async move { jobs.analyze_run(id).await })
    }));
    let remover = Arc::clone(&jobs);
    let obliterate_project = ObliterateProjectWork(Arc::new(move |id| {
        let jobs = Arc::clone(&remover);
        Box::pin(async move { jobs.obliterate_project(id).await })
    }));
    let read_file = ReadFileWork(Arc::new(move |id| {
        let jobs = Arc::clone(&jobs);
        Box::pin(async move { jobs.read_file(id).await })
    }));
    // Recovery is off by default. Without it, a crashed worker keeps its jobs for hours.
    let recovery = WorkerRecoveryConfig::default()
        .enabled(true)
        .heartbeat_interval(settings.recovery / 10)
        .sweep_interval(settings.recovery / 5)
        .sweep_threshold(settings.recovery)
        .recovery_delay(settings.recovery / 10);
    let worker = WorkerOptions::default()
        .pg_pool(store.pool.clone())
        .concurrency(settings.concurrency)
        .worker_recovery(recovery)
        .listen_os_shutdown_signals(false)
        .shutdown_signal(stop)
        .shutdown_grace_period(settings.grace)
        .add_extension(clean_up)
        .add_extension(read_file)
        .add_extension(match_script)
        .add_extension(analyze_run)
        .add_extension(obliterate_project)
        .define_job::<CleanUp>()
        .define_job::<ReadFile>()
        .define_job::<MatchScript>()
        .define_job::<AnalyzeRun>()
        .define_job::<ObliterateProject>()
        .with_cron(SCHEDULE)
        .map_err(|error| queue_error(&error))?
        .init()
        .await
        .map_err(|error| queue_error(&error))?;
    tracing::info!("worker started");
    worker.run().await.map_err(|error| queue_error(&error))
}

#[cfg(test)]
mod tests {
    use graphile_worker::parse_crontab;

    use super::*;

    #[test]
    fn the_scheduled_job_can_be_read() {
        let lines = parse_crontab(SCHEDULE).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].task_identifier, CleanUp::IDENTIFIER);
        let payload = lines[0].payload.clone().unwrap();
        CleanUp::deserialize(payload).unwrap();
    }
}
