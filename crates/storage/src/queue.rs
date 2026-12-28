//! The job queue. Nothing outside this file knows that it is `graphile_worker`.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use graphile_worker::{
    IntoTaskHandlerResult, TaskHandler, WorkerContext, WorkerOptions, WorkerRecoveryConfig,
};
use opentelemetry::trace::TraceContextExt;
use opentelemetry::{KeyValue, global};
use serde::{Deserialize, Serialize};
use tracing::Instrument;
use tracing::field::Empty;
use tracing_opentelemetry::OpenTelemetrySpanExt;

use crate::{Result, StorageError, Store};

/// The work behind each job. Every job must be safe to run twice.
pub trait Jobs: Send + Sync + 'static {
    /// Runs every hour, once for all replicas.
    fn clean_up(&self) -> impl Future<Output = Result<()>> + Send;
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
        observed(Self::IDENTIFIER, (work.0)()).await
    }
}

/// Gives a job its span, its metrics and a log line when it fails.
async fn observed(job: &'static str, work: Work) -> Result<(), String> {
    let span = tracing::info_span!("job", otel.name = job, job, trace_id = Empty);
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
    let clean_up = CleanUpWork(Arc::new(move || {
        let jobs = Arc::clone(&jobs);
        Box::pin(async move { jobs.clean_up().await })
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
        .define_job::<CleanUp>()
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
