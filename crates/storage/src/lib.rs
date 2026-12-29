//! Postgres, S3, the job queue and migrations.

mod accounts;
mod analyses;
mod attempts;
mod board;
mod campaigns;
mod corrections;
mod files;
mod incidents;
mod live;
mod messages;
mod objects;
mod obliterations;
mod phases;
mod projects;
pub mod queue;
mod reading;
mod reconciles;
mod reports;
mod requests;
mod s3;
mod scripts;
mod sessions;
mod tokens;
mod workspaces;

use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub use accounts::{Account, NewAccountError};
pub use analyses::{
    Analysis, AnalysisId, AnalysisKeys, AnalysisState, Baseline, FinishedAnalysis, StoredResult,
    StoredRows,
};
pub use attempts::{AttemptId, AttemptLimits};
pub use board::OpenBoard;
pub use bytes::Bytes;
pub use campaigns::{CampaignRow, RunFiles, RunRow};
pub use corrections::{AnsweredScript, Corrections};
pub use files::{AbandonedFile, FileRow, FileWords, NewFile};
pub use live::News;
pub use objects::{ObjectError, ObjectWork, Objects};
pub use obliterations::{
    Asked, ContentRow, KeptProject, Left, ObliterationRow, StartedObliteration,
};
pub use phases::StoredEdges;
pub use projects::{NewProjectError, ProjectRow};
pub use reading::{FinishedReading, ReadingId, ReadingRow};
pub use reconciles::{NewReconcile, ReconcileRow, UnfinishedRun};
pub use requests::{ClaimRow, RequestRow};
pub use s3::{BadS3Settings, S3, S3Settings};
pub use scripts::{Matching, MatchingFile, MatchingId, ScriptState};
pub use sessions::{NewSession, Rotation, SessionRow};
pub use tokens::{NewToken, TokenRow, UsedToken};
pub use workspaces::{WorkspaceError, WorkspaceRow};

/// What went wrong in Postgres. Its text never holds values from the data.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("Postgres refused a query (code {code})")]
    Refused { code: String },
    #[error("Postgres can't be used: {0}")]
    Unavailable(String),
    #[error("the migrations failed: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("the job queue failed: {0}")]
    Queue(String),
}

impl From<sqlx::Error> for StorageError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            // The message of a refused query can quote the data.
            sqlx::Error::Database(refused) => Self::Refused {
                code: refused.code().unwrap_or_default().into_owned(),
            },
            other => Self::Unavailable(other.to_string()),
        }
    }
}

type Result<T, E = StorageError> = std::result::Result<T, E>;

#[derive(Clone, Debug)]
pub struct Store {
    pool: PgPool,
}

impl Store {
    pub async fn connect(url: &str, connections: u32) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(connections)
            .acquire_timeout(Duration::from_secs(10))
            .connect(url)
            .await?;
        Ok(Self { pool })
    }

    /// Safe to run from several replicas at once: sqlx holds an advisory lock.
    pub async fn migrate(&self) -> Result<()> {
        let mut migrations = sqlx::migrate!();
        // During an update, this version can start on a database that a newer one has migrated.
        migrations.set_ignore_missing(true);
        migrations.run(&self.pool).await?;
        // A server adds jobs, also when no worker ever ran.
        queue::migrate(&self.pool).await
    }

    /// Whether Postgres answers and has every migration this version needs.
    pub async fn is_ready(&self) -> bool {
        let Some(newest) = sqlx::migrate!().iter().map(|m| m.version).max() else {
            return false;
        };
        let check = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT FROM _sqlx_migrations WHERE version = $1 AND success)",
        )
        .bind(newest)
        .fetch_one(&self.pool);
        matches!(
            tokio::time::timeout(Duration::from_secs(2), check).await,
            Ok(Ok(true))
        )
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }
}
