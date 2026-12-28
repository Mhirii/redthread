//! Questions in SQL about one run, and the limits that they share with everything else that a card
//! reads.

use std::sync::Arc;
use std::time::Duration;

use opentelemetry::{KeyValue, global};
use redthread_analysis::{Answer, QueryError, Question, Resources, StoredFile, StoredRun, answer};
use redthread_core::{RunId, TimeWindow};
use redthread_storage::ObjectError;
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use tokio::time::{Instant, timeout_at};
use tracing::{Instrument, Span, info_span};

use crate::{AuthContext, Result, Service, ServiceError};

/// From the question to its answer.
pub const QUERY_TIME: Duration = Duration::from_secs(30);
/// How many read at once on one server.
const PLACES: usize = 2;
/// How much of the time may go by before there is a place, so that the rest is enough.
const WAITS: Duration = Duration::from_secs(10);

/// Each question holds one until nothing of it is left, also when its answer was given before.
#[derive(Clone)]
pub(crate) struct Places(Arc<Semaphore>);

impl Default for Places {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(PLACES)))
    }
}

impl Places {
    pub(crate) async fn take(&self, asked: Instant) -> Result<OwnedSemaphorePermit> {
        let free = Arc::clone(&self.0).acquire_owned();
        match timeout_at(asked + WAITS, free).await {
            Ok(place) => place.map_err(|_| ServiceError::QueriesBusy),
            Err(_) => Err(ServiceError::QueriesBusy),
        }
    }
}

impl Service {
    /// `None` when the run has no results yet. `rows` holds only what started in the window, and
    /// isn't there without one.
    pub async fn query_run(
        &self,
        context: &AuthContext,
        run: RunId,
        sql: String,
        window: Option<TimeWindow>,
    ) -> Result<Option<Answer>> {
        self.require_run_role(context, run).await?;
        self.ask_run(run, &sql, window).await
    }

    /// Whoever calls this has checked who is asking.
    pub(crate) async fn ask_run(
        &self,
        run: RunId,
        sql: &str,
        window: Option<TimeWindow>,
    ) -> Result<Option<Answer>> {
        let asked = Instant::now();
        let answer = self.ask_now(run, sql, window, asked);
        let answer = answer.instrument(info_span!("ask run", %run)).await;
        let outcome = match &answer {
            Ok(_) => "done",
            Err(ServiceError::Query(QueryError::Refused(_))) => "refused",
            Err(ServiceError::Query(QueryError::TooSlow)) => "too_slow",
            Err(ServiceError::Query(QueryError::TooBig)) => "too_big",
            Err(ServiceError::QueriesBusy) => "busy",
            Err(_) => "failed",
        };
        global::meter("redthread")
            .f64_histogram("redthread.query.duration")
            .with_unit("s")
            .with_description("Questions in SQL about a run, with the wait for a place")
            .build()
            .record(
                asked.elapsed().as_secs_f64(),
                &[KeyValue::new("outcome", outcome)],
            );
        answer
    }

    async fn ask_now(
        &self,
        run: RunId,
        sql: &str,
        window: Option<TimeWindow>,
        asked: Instant,
    ) -> Result<Option<Answer>> {
        let mut place = self.questions.take(asked).await?;
        let mut before = None;
        loop {
            let Some(keys) = self.store.stored_rows(run).await? else {
                return Ok(None);
            };
            // A newer result can replace the files at any time. Then their keys are others.
            if before.as_ref() == Some(&keys.rows) {
                return Err(ObjectError::Unavailable.into());
            }
            let sizes = tokio::try_join!(
                self.files.objects.size(&keys.rows),
                self.files.objects.size(&keys.needs),
                self.files.objects.size(&keys.counts),
            )?;
            before = Some(keys.rows.clone());
            let (Some(rows), Some(needs), Some(counts)) = sizes else {
                continue;
            };
            let question = Question {
                run: StoredRun {
                    rows: self.stored_file(keys.rows, rows),
                    needs: self.stored_file(keys.needs, needs),
                    counts: self.stored_file(keys.counts, counts),
                },
                sql: sql.to_owned(),
                window,
            };
            let resources = Resources {
                memory: self.files.queries.memory,
                disk: self.files.queries.disk,
                temporary: self.files.temporary.clone(),
                ..Resources::default()
            };
            let (tell, told) = oneshot::channel();
            let span = Span::current();
            let work = tokio::task::spawn_blocking(move || {
                span.in_scope(|| answer(question, &resources, tell));
                place
            });
            // Dropping `told` ends the query, also when whoever asked is gone.
            let told = timeout_at(asked + QUERY_TIME, told).await;
            let told = told.map_err(|_| QueryError::TooSlow)?;
            match told.unwrap_or(Err(QueryError::NotStarted)) {
                Err(QueryError::Unreadable) => {}
                done => return Ok(Some(done?)),
            }
            place = work.await.map_err(|_| QueryError::NotStarted)?;
        }
    }

    /// Read on the server's own threads, because the connections to S3 belong to them.
    fn stored_file(&self, key: String, size: u64) -> StoredFile {
        let objects = Arc::clone(&self.files.objects);
        let key: Arc<str> = key.into();
        let (server, span) = (Handle::current(), Span::current());
        let read = move |range| {
            let (objects, key) = (Arc::clone(&objects), Arc::clone(&key));
            let piece = async move { objects.read(&key, range).await };
            let piece = server.spawn(piece.instrument(span.clone()));
            let piece = async move { piece.await.ok()?.ok() };
            Box::pin(piece) as redthread_analysis::Piece
        };
        StoredFile {
            size,
            read: Arc::new(read),
        }
    }
}
