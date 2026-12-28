//! The three long-running modes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use jiff::SignedDuration;
use redthread_api::{PublicUrl, ReplacedText, WebSettings};
use redthread_service::{Files, Health, JwtKey, Limits, Queries, Reading, Service, WorkerJobs};
use redthread_storage::queue::{WorkerSettings, run_worker};
use redthread_storage::{Objects, S3, S3Settings, Store};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;

use crate::config::{
    AllConfig, Common, GB, ServerConfig, Storage, Web, Work, WorkerConfig, secret,
};
use crate::telemetry::Telemetry;

pub type Result<T, E = Box<dyn std::error::Error + Send + Sync>> = std::result::Result<T, E>;

/// How long running requests and jobs get to finish.
const GRACE: Duration = Duration::from_secs(20);
/// Between two starts of the worker, when Postgres can't be reached.
const RESTART_DELAY: Duration = Duration::from_secs(2);
/// One of them listens for live updates.
const WEB_CONNECTIONS: u32 = 11;
const JOBS_AT_ONCE: u16 = 4;
/// The queue also listens for new jobs and sends its heartbeats.
const WORKER_CONNECTIONS: u32 = JOBS_AT_ONCE as u32 + 4;

pub async fn server(config: ServerConfig) -> Result<()> {
    run(config.common, Some(config.web), None).await
}

pub async fn worker(config: WorkerConfig) -> Result<()> {
    run(config.common, None, Some(config.work)).await
}

pub async fn all(config: AllConfig) -> Result<()> {
    run(config.common, Some(config.web), Some(config.work)).await
}

async fn run(common: Common, web: Option<Web>, work: Option<Work>) -> Result<()> {
    // Settings first, so a mistake is reported before anything starts.
    let web = web.map(read_web).transpose()?;
    let objects = read_storage(&common.storage)?;
    let work = match work {
        Some(work) => Some((read_limits(&common, &work)?, work)),
        None => None,
    };
    let telemetry = Telemetry::start(common.otlp_endpoint.as_deref())?;
    let result = serve(&common, objects, web, work).await;
    if let Err(error) = &result {
        tracing::error!(%error, "stopped by an error");
    }
    tokio::task::spawn_blocking(move || telemetry.stop()).await?;
    result
}

struct WebStart {
    key: JwtKey,
    settings: WebSettings,
    jtl_limit: u64,
}

fn read_web(web: Web) -> Result<WebStart> {
    let public_url = PublicUrl::parse(&web.public_url, web.allow_http)
        .map_err(|error| format!("PUBLIC_URL can't be used: {error}"))?;
    let key = JwtKey::new(&secret("JWT_KEY")?).map_err(|error| format!("JWT_KEY: {error}"))?;
    let settings = WebSettings {
        public_url,
        trusted_proxies: web.trusted_proxies.into(),
        front_end: redthread_api::built_front_end,
        text: read_text(web.text_file.as_deref())?,
    };
    Ok(WebStart {
        key,
        settings,
        jtl_limit: u64::from(web.upload_limit_gb) * GB,
    })
}

fn read_storage(storage: &Storage) -> Result<Arc<dyn Objects>> {
    Ok(Arc::new(S3::new(S3Settings {
        endpoint: storage.s3_endpoint.clone(),
        region: storage.s3_region.clone(),
        bucket: storage.s3_bucket.clone(),
        access_key: secret("S3_ACCESS_KEY_ID")?,
        secret_key: secret("S3_SECRET_ACCESS_KEY")?,
        path_style: storage.s3_path_style,
    })?))
}

fn read_text(file: Option<&Path>) -> Result<ReplacedText> {
    let Some(file) = file else {
        return Ok(ReplacedText::default());
    };
    let content = std::fs::read_to_string(file)
        .map_err(|error| format!("TEXT_FILE can't be read: {error}"))?;
    let text = ReplacedText::parse(&content)
        .map_err(|error| format!("TEXT_FILE can't be used: {error}"))?;
    Ok(text)
}

async fn serve(
    common: &Common,
    objects: Arc<dyn Objects>,
    web: Option<WebStart>,
    work: Option<(Reading, Work)>,
) -> Result<()> {
    let stop = stop_signal()?;
    let mut connections = 0;
    if web.is_some() {
        connections += WEB_CONNECTIONS;
    }
    if work.is_some() {
        connections += WORKER_CONNECTIONS;
    }
    let store = Store::connect(&secret("DATABASE_URL")?, connections).await?;
    store.migrate().await?;

    let banished_retention =
        SignedDuration::from_hours(24 * i64::from(common.banished_retention_days));
    let health = Health::new(store.clone());
    let mut live = None;
    let router = match web {
        Some(web) => {
            web.settings.text.report();
            let files = Files {
                objects: Arc::clone(&objects),
                jtl_limit: web.jtl_limit,
                queries: queries(common),
                temporary: temp_folder(common),
            };
            let service = Service::new(store.clone(), web.key, files, banished_retention);
            service.warm_up().await?;
            live = Some(service.clone());
            redthread_api::server(service, health, web.settings, stop.clone())
        }
        None => redthread_api::worker(health),
    };
    let listener = TcpListener::bind((common.host, common.port)).await?;
    tracing::info!(address = %listener.local_addr()?, "listening");

    let http = async {
        redthread_api::serve(listener, router, stopped(stop.clone())).await?;
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    };
    let jobs = async {
        if let Some((reading, work)) = work {
            run_jobs(
                &store,
                &objects,
                &work,
                &reading,
                queries(common),
                banished_retention,
                stop.clone(),
            )
            .await;
        }
        Ok(())
    };
    let news = async {
        match &live {
            Some(service) => service.follow_news().await,
            None => std::future::pending().await,
        }
    };
    // Ends when both have finished, or at the first error.
    let both = async { tokio::try_join!(http, jobs).map(drop) };
    let too_long = async {
        stopped(stop.clone()).await;
        tokio::time::sleep(GRACE + Duration::from_secs(5)).await;
    };
    tokio::select! {
        result = both => result?,
        () = news => {}
        () = too_long => tracing::warn!("stopped before everything was finished"),
    }
    let _ = tokio::time::timeout(Duration::from_secs(5), store.close()).await;
    tracing::info!("stopped");
    Ok(())
}

fn read_limits(common: &Common, work: &Work) -> Result<Reading> {
    const MB: u64 = 1_000_000;
    let limits = |bytes| Limits {
        bytes,
        depth: work.nesting_limit.into(),
        value_bytes: usize::from(work.value_limit_mb) * 1_000_000,
    };
    let folder = temp_folder(common);
    // Or every upload would end as failed.
    tempfile::tempfile_in(&folder)
        .map_err(|error| format!("TEMP_FOLDER can't be written to: {error}"))?;
    Ok(Reading {
        folder,
        jtl: limits(u64::from(work.unpacked_limit_gb) * 1000 * MB),
        jmx: limits(u64::from(work.script_limit_mb) * MB),
    })
}

fn temp_folder(common: &Common) -> PathBuf {
    let folder = common.temp_folder.clone();
    folder.unwrap_or_else(std::env::temp_dir)
}

fn queries(common: &Common) -> Queries {
    Queries {
        memory: usize::try_from(common.query_memory_mb)
            .unwrap_or(usize::MAX)
            .saturating_mul(1 << 20),
        disk: u64::from(common.query_disk_gb) * GB,
    }
}

/// Runs until `stop` turns true. The queue gives up when it loses Postgres, and that must neither
/// end the process nor the requests it is answering.
async fn run_jobs(
    store: &Store,
    objects: &Arc<dyn Objects>,
    work: &Work,
    reading: &Reading,
    queries: Queries,
    banished_retention: SignedDuration,
    stop: watch::Receiver<bool>,
) {
    let settings = WorkerSettings {
        concurrency: JOBS_AT_ONCE.into(),
        recovery: Duration::from_secs(work.worker_recovery_seconds.into()),
        grace: GRACE,
    };
    let session_retention = SignedDuration::from_hours(24 * i64::from(work.session_retention_days));
    let upload_retention = SignedDuration::from_hours(24 * i64::from(work.upload_retention_days));
    while !*stop.borrow() {
        let jobs = WorkerJobs {
            store: store.clone(),
            session_retention,
            objects: Arc::clone(objects),
            upload_retention,
            banished_retention,
            reading: reading.clone(),
            queries,
            stop: stop.clone(),
        };
        let reporter = jobs.clone();
        let ended = tokio::select! {
            ended = run_worker(store, settings, jobs, stopped(stop.clone())) => ended,
            never = reporter.report_waiting() => never,
        };
        if let Err(error) = ended {
            tracing::error!(%error, "the worker stopped, and starts again shortly");
            let _ = tokio::time::timeout(RESTART_DELAY, stopped(stop.clone())).await;
        }
    }
}

/// Turns true at the first SIGTERM or Ctrl-C.
fn stop_signal() -> Result<watch::Receiver<bool>> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let (sender, receiver) = watch::channel(false);
    tokio::spawn(async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        tracing::info!("stopping");
        let _ = sender.send(true);
        // Keeps the channel open for those who ask later.
        sender.closed().await;
    });
    Ok(receiver)
}

async fn stopped(mut stop: watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}
