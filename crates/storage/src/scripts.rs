//! The script results of a run: whether they are up to date, and where they are.

use jiff::SignedDuration;
use redthread_core::{
    FileId, FileKind, ProjectId, ReadSettings, ReadingState, RunId, ScriptRefusal,
};
use sqlx::PgConnection;
use sqlx::types::Json;
use uuid::Uuid;

use crate::analyses::ask_analysis;
use crate::corrections::{Corrections, corrections};
use crate::files::broken;
use crate::{Result, Store, queue};

/// One attempt at the script results of a run. The version says for which files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchingId {
    pub run: RunId,
    pub version: i32,
}

#[derive(Debug)]
pub struct Matching {
    pub id: MatchingId,
    pub project: ProjectId,
    /// This one included. More than allowed when it was given up.
    pub starts: i32,
    /// The ones that were read and count, in the order of their upload.
    pub files: Vec<MatchingFile>,
    pub corrections: Corrections,
}

#[derive(Debug)]
pub struct MatchingFile {
    pub id: FileId,
    pub name: String,
    pub kind: FileKind,
    pub size: u64,
    pub object_key: String,
    pub settings: ReadSettings,
    pub main_script: bool,
}

#[derive(Debug)]
pub struct ScriptState {
    pub state: ReadingState,
    pub refusal: Option<ScriptRefusal>,
    pub object_key: Option<String>,
}

type FileRow = (Uuid, String, String, i64, String, Json<ReadSettings>, bool);

const FILES: &str = "SELECT id, name, kind, size, object_key, read_settings, main_script
    FROM files WHERE run_id = $1 AND reading = 'read' AND state = 'uploaded' AND NOT left_out
        AND kind IN ('jtl', 'jmx')
    ORDER BY created_at, id";

/// The results and scripts of a run that were read and count.
pub(crate) async fn usable_files(
    connection: &mut PgConnection,
    run: Uuid,
) -> Result<Vec<MatchingFile>> {
    let rows: Vec<FileRow> = sqlx::query_as(FILES)
        .bind(run)
        .fetch_all(connection)
        .await?;
    rows.into_iter()
        .map(
            |(id, name, kind, size, object_key, Json(settings), main_script)| {
                Ok(MatchingFile {
                    id: FileId(id.as_u128()),
                    name,
                    kind: kind.parse().map_err(|_| broken())?,
                    size: size.try_into().map_err(|_| broken())?,
                    object_key,
                    settings,
                    main_script,
                })
            },
        )
        .collect()
}

pub(crate) async fn project_of(connection: &mut PgConnection, run: Uuid) -> Result<ProjectId> {
    let project: Uuid = sqlx::query_scalar(
        "SELECT c.project_id FROM runs r JOIN campaigns c ON c.id = r.campaign_id WHERE r.id = $1",
    )
    .bind(run)
    .fetch_one(connection)
    .await?;
    Ok(ProjectId(project.as_u128()))
}

/// Asks for the script results and the analysis of a run again, once the transaction is committed.
/// Without a script, there is only the analysis to ask for.
pub(crate) async fn files_changed(connection: &mut PgConnection, run: Uuid) -> Result<()> {
    let version: Option<i32> = sqlx::query_scalar(
        "INSERT INTO script_results (run_id, workspace_id)
         SELECT id, workspace_id FROM runs WHERE id = $1 AND (
             EXISTS (SELECT FROM files WHERE run_id = $1 AND kind = 'jmx' AND reading = 'read')
             OR EXISTS (SELECT FROM script_results WHERE run_id = $1))
         ON CONFLICT (run_id) DO UPDATE
             SET version = script_results.version + 1, state = 'waiting', starts = 0
         RETURNING version",
    )
    .bind(run)
    .fetch_optional(&mut *connection)
    .await?;
    if let Some(version) = version {
        let id = MatchingId {
            run: RunId(run.as_u128()),
            version,
        };
        queue::add_matching(connection, id, SignedDuration::ZERO).await?;
    }
    // Also with a script: until that is matched, the old results aren't up to date.
    ask_analysis(connection, run).await
}

/// The same for the run a file is in. A log, metrics and pictures change nothing about
/// its results.
pub(crate) async fn file_changed(connection: &mut PgConnection, file: Uuid) -> Result<()> {
    let run: Option<Uuid> =
        sqlx::query_scalar("SELECT run_id FROM files WHERE id = $1 AND kind IN ('jtl', 'jmx')")
            .bind(file)
            .fetch_optional(&mut *connection)
            .await?;
    match run {
        Some(run) => files_changed(connection, run).await,
        None => Ok(()),
    }
}

/// Whether matching or analyzing a run was given up.
pub(crate) async fn failed(connection: &mut PgConnection, run: Uuid) -> Result<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM script_results WHERE run_id = $1 AND state = 'failed')
             OR EXISTS (SELECT FROM analyses WHERE run_id = $1 AND state = 'failed')",
    )
    .bind(run)
    .fetch_one(connection)
    .await?)
}

impl Store {
    /// Counts the start and returns what to match. `None` when there is nothing to do: a file
    /// changed since, or one is still being read and asks again when it is done. After `most`
    /// starts, it is marked as failed instead, and has one start too many.
    pub async fn begin_matching(&self, id: MatchingId, most: i32) -> Result<Option<Matching>> {
        let run = Uuid::from_u128(id.run.0);
        let mut transaction = self.pool.begin().await?;
        let starts: Option<i32> = sqlx::query_scalar(
            "UPDATE script_results SET
                 state = CASE WHEN starts >= $3 THEN 'failed' ELSE 'reading' END,
                 starts = starts + 1
             WHERE run_id = $1 AND version = $2 AND state IN ('waiting', 'reading')
                 AND NOT EXISTS (SELECT FROM files WHERE run_id = $1 AND state = 'uploaded'
                     AND NOT left_out AND kind IN ('jtl', 'jmx')
                     AND reading IN ('waiting', 'reading'))
             RETURNING starts",
        )
        .bind(run)
        .bind(id.version)
        .bind(most)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(starts) = starts else {
            return Ok(None);
        };
        if starts > most {
            // The analysis no longer has to wait for it.
            ask_analysis(&mut transaction, run).await?;
        }
        let project = project_of(&mut transaction, run).await?;
        let files = usable_files(&mut transaction, run).await?;
        let corrections = corrections(&mut transaction, run).await?;
        transaction.commit().await?;
        Ok(Some(Matching {
            id,
            project,
            starts,
            files,
            corrections,
        }))
    }

    /// False when a file of the run changed since.
    pub async fn matching_is_wanted(&self, id: MatchingId) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM script_results
             WHERE run_id = $1 AND version = $2 AND state = 'reading')",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Hands it back because this worker stops. The start doesn't count.
    pub async fn hand_back_matching(&self, id: MatchingId) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        let done = sqlx::query(
            "UPDATE script_results SET state = 'waiting', starts = starts - 1
             WHERE run_id = $1 AND version = $2 AND state = 'reading'",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .execute(&mut *transaction)
        .await?;
        if done.rows_affected() == 1 {
            queue::add_matching(&mut transaction, id, SignedDuration::ZERO).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Notes that it failed on our side. It is tried again after `wait`, or never.
    pub async fn fail_matching(&self, id: MatchingId, wait: Option<SignedDuration>) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        let state = if wait.is_some() {
            ReadingState::Waiting
        } else {
            ReadingState::Failed
        };
        let done = sqlx::query(
            "UPDATE script_results SET state = $3
             WHERE run_id = $1 AND version = $2 AND state = 'reading'",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .bind(state.as_str())
        .execute(&mut *transaction)
        .await?;
        if done.rows_affected() == 1 {
            match wait {
                Some(wait) => queue::add_matching(&mut transaction, id, wait).await?,
                // The rows are then grouped by label.
                None => ask_analysis(&mut transaction, Uuid::from_u128(id.run.0)).await?,
            }
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Stores where the answer is, or why there is none. Returns the object that nothing needs any
    /// more: the answer before this one, or this one when it came too late.
    pub async fn finish_matching(
        &self,
        id: MatchingId,
        answer: std::result::Result<&str, &ScriptRefusal>,
    ) -> Result<Option<String>> {
        let (state, key, refusal) = match answer {
            Ok(key) => (ReadingState::Read, Some(key), None),
            Err(refusal) => (ReadingState::Refused, None, Some(Json(refusal))),
        };
        let mut transaction = self.pool.begin().await?;
        let before: Option<Option<String>> = sqlx::query_scalar(
            "SELECT object_key FROM script_results
             WHERE run_id = $1 AND version = $2 AND state = 'reading' FOR UPDATE",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(before) = before else {
            return Ok(key.map(str::to_owned));
        };
        sqlx::query(
            "UPDATE script_results SET state = $2, object_key = $3, refusal = $4 WHERE run_id = $1",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(state.as_str())
        .bind(key)
        .bind(refusal)
        .execute(&mut *transaction)
        .await?;
        ask_analysis(&mut transaction, Uuid::from_u128(id.run.0)).await?;
        transaction.commit().await?;
        Ok(before)
    }

    /// Forgets the results of a run whose last script is gone. Returns their object.
    pub async fn drop_matching(&self, id: MatchingId) -> Result<Option<String>> {
        let run = Uuid::from_u128(id.run.0);
        let mut transaction = self.pool.begin().await?;
        let key: Option<Option<String>> = sqlx::query_scalar(
            "DELETE FROM script_results WHERE run_id = $1 AND version = $2 RETURNING object_key",
        )
        .bind(run)
        .bind(id.version)
        .fetch_optional(&mut *transaction)
        .await?;
        if key.is_some() {
            ask_analysis(&mut transaction, run).await?;
        }
        transaction.commit().await?;
        Ok(key.flatten())
    }

    /// `None` when the run has no script.
    pub async fn script_state(&self, run: RunId) -> Result<Option<ScriptState>> {
        let row: Option<(String, Option<Json<ScriptRefusal>>, Option<String>)> = sqlx::query_as(
            "SELECT state, refusal, object_key FROM script_results WHERE run_id = $1",
        )
        .bind(Uuid::from_u128(run.0))
        .fetch_optional(&self.pool)
        .await?;
        row.map(|(state, refusal, object_key)| {
            Ok(ScriptState {
                state: state.parse().map_err(|_| broken())?,
                refusal: refusal.map(|refusal| refusal.0),
                object_key,
            })
        })
        .transpose()
    }
}
