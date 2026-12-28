//! The analysis of a run: whether it is up to date, and where its rows and its result are.

use jiff::SignedDuration;
use redthread_core::{ProjectId, ReadingState, RunId};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::corrections::{Corrections, corrections};
use crate::files::broken;
use crate::scripts::{MatchingFile, project_of, usable_files};
use crate::{Result, Store, queue};

/// One attempt at the analysis of a run. The version says for which files and corrections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnalysisId {
    pub run: RunId,
    pub version: i32,
}

#[derive(Debug)]
pub struct Analysis {
    pub id: AnalysisId,
    pub keys: AnalysisKeys,
    /// This one included. More than allowed when it was given up.
    pub starts: i32,
    /// The ones that were read and count, in the order of their upload.
    pub files: Vec<MatchingFile>,
    pub corrections: Corrections,
    /// Whether the scripts among the files can be used.
    pub has_script: bool,
    /// The last upload that an earlier start began, by key and ID. When its worker died, its parts
    /// are still in S3.
    pub last_upload: Option<(String, String)>,
}

/// Where one version is in S3. A second start of it writes to the same places.
#[derive(Clone, Debug)]
pub struct AnalysisKeys {
    folder: String,
    pub rows: String,
    pub needs: String,
    pub counts: String,
    pub result: String,
}

impl AnalysisKeys {
    fn new(project: ProjectId, id: AnalysisId) -> Self {
        let AnalysisId { run, version } = id;
        let folder = format!("{project}/rows/{run}/{version}");
        Self {
            rows: format!("{folder}/rows"),
            needs: format!("{folder}/needs"),
            counts: format!("{folder}/counts"),
            result: format!("{project}/analyses/{run}/{version}"),
            folder,
        }
    }

    fn all(&self) -> Vec<String> {
        [&self.rows, &self.needs, &self.counts, &self.result]
            .map(String::clone)
            .into()
    }
}

#[derive(Debug)]
pub struct AnalysisState {
    pub state: ReadingState,
    pub object_key: Option<String>,
}

/// Asks for the analysis of a run again, once the transaction is committed. Without results there
/// is nothing to ask. Those that aren't read yet count too, so that of two files that finish at
/// the same moment, the second one finds the row of the first.
pub(crate) async fn ask_analysis(connection: &mut PgConnection, run: Uuid) -> Result<()> {
    let version: Option<i32> = sqlx::query_scalar(
        "INSERT INTO analyses (run_id, workspace_id)
         SELECT id, workspace_id FROM runs WHERE id = $1 AND (
             EXISTS (SELECT FROM files
                 WHERE run_id = $1 AND kind = 'jtl' AND state = 'uploaded')
             OR EXISTS (SELECT FROM analyses WHERE run_id = $1))
         ON CONFLICT (run_id) DO UPDATE
             SET version = analyses.version + 1, state = 'waiting', starts = 0
         RETURNING version",
    )
    .bind(run)
    .fetch_optional(&mut *connection)
    .await?;
    if let Some(version) = version {
        let run = RunId(run.as_u128());
        let id = AnalysisId { run, version };
        queue::add_analysis(connection, id, SignedDuration::ZERO).await?;
    }
    Ok(())
}

impl Store {
    /// Counts the start and returns what to analyze. `None` when there is nothing to do: something
    /// changed since, or a file is still being read or matched, and that asks again when it is
    /// done. It also waits until a person chose between two scripts. After `most` starts, it is
    /// marked as failed instead, and has one start too many.
    pub async fn begin_analysis(&self, id: AnalysisId, most: i32) -> Result<Option<Analysis>> {
        let run = Uuid::from_u128(id.run.0);
        let mut transaction = self.pool.begin().await?;
        let starts: Option<i32> = sqlx::query_scalar(
            "UPDATE analyses SET
                 state = CASE WHEN starts >= $3 THEN 'failed' ELSE 'reading' END,
                 starts = starts + 1
             WHERE run_id = $1 AND version = $2 AND state IN ('waiting', 'reading')
                 AND NOT EXISTS (SELECT FROM files WHERE run_id = $1 AND state = 'uploaded'
                     AND NOT left_out AND reading IN ('waiting', 'reading'))
                 AND NOT EXISTS (SELECT FROM script_results WHERE run_id = $1
                     AND (state IN ('waiting', 'reading')
                         OR state = 'refused' AND refusal->>'code' = 'choose_main'))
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
        let keys = AnalysisKeys::new(project_of(&mut transaction, run).await?, id);
        // Noted before anything is there, so that nothing is left when this worker dies.
        sqlx::query(
            "UPDATE analyses SET written = ARRAY(SELECT DISTINCT unnest(written || $2))
             WHERE run_id = $1",
        )
        .bind(run)
        .bind(keys.all())
        .execute(&mut *transaction)
        .await?;
        let last_upload = sqlx::query_as(
            "SELECT upload_key, upload_id FROM analyses
             WHERE run_id = $1 AND upload_id IS NOT NULL",
        )
        .bind(run)
        .fetch_optional(&mut *transaction)
        .await?;
        let files = usable_files(&mut transaction, run).await?;
        let corrections = corrections(&mut transaction, run).await?;
        let has_script = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM script_results WHERE run_id = $1 AND state = 'read')",
        )
        .bind(run)
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(Some(Analysis {
            id,
            keys,
            starts,
            files,
            corrections,
            has_script,
            last_upload,
        }))
    }

    /// Notes an upload before its first part is sent.
    pub async fn note_analysis_upload(
        &self,
        id: AnalysisId,
        key: &str,
        upload: &str,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE analyses SET upload_key = $3, upload_id = $4
             WHERE run_id = $1 AND version = $2",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .bind(key)
        .bind(upload)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// False when it was asked for again since.
    pub async fn analysis_is_wanted(&self, id: AnalysisId) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM analyses
             WHERE run_id = $1 AND version = $2 AND state = 'reading')",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Hands it back because this worker stops. The start doesn't count.
    pub async fn hand_back_analysis(&self, id: AnalysisId) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        let done = sqlx::query(
            "UPDATE analyses SET state = 'waiting', starts = starts - 1
             WHERE run_id = $1 AND version = $2 AND state = 'reading'",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .execute(&mut *transaction)
        .await?;
        if done.rows_affected() == 1 {
            queue::add_analysis(&mut transaction, id, SignedDuration::ZERO).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Notes that it failed on our side. It is tried again after `wait`, or never.
    pub async fn fail_analysis(&self, id: AnalysisId, wait: Option<SignedDuration>) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        let state = if wait.is_some() {
            ReadingState::Waiting
        } else {
            ReadingState::Failed
        };
        let done = sqlx::query(
            "UPDATE analyses SET state = $3
             WHERE run_id = $1 AND version = $2 AND state = 'reading'",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .bind(state.as_str())
        .execute(&mut *transaction)
        .await?;
        if let Some(wait) = wait
            && done.rows_affected() == 1
        {
            queue::add_analysis(&mut transaction, id, wait).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Notes that the rows and the result are stored, and by which version of our calculation.
    /// `None` when the run has no results that can be read. Returns the objects that nothing needs
    /// any more: those of older versions, or its own when it came too late.
    pub async fn finish_analysis(
        &self,
        id: AnalysisId,
        done: Option<(&AnalysisKeys, i32)>,
    ) -> Result<Vec<String>> {
        let run = Uuid::from_u128(id.run.0);
        let mut transaction = self.pool.begin().await?;
        let written: Option<Vec<String>> = sqlx::query_scalar(
            "SELECT written FROM analyses
             WHERE run_id = $1 AND version = $2 AND state = 'reading' FOR UPDATE",
        )
        .bind(run)
        .bind(id.version)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(mut written) = written else {
            drop(transaction);
            return match done {
                Some((keys, _)) => self.unused_analysis(id, keys).await,
                None => Ok(Vec::new()),
            };
        };
        let (state, kept) = match done {
            Some((keys, _)) => (ReadingState::Read, keys.all()),
            None => (ReadingState::Refused, Vec::new()),
        };
        written.retain(|key| !kept.contains(key));
        sqlx::query(
            "UPDATE analyses SET state = $2, calculation = $3, rows_key = $4, object_key = $5,
                 written = $6
             WHERE run_id = $1",
        )
        .bind(run)
        .bind(state.as_str())
        .bind(done.map(|(_, calculation)| calculation))
        .bind(done.map(|(keys, _)| &keys.folder))
        .bind(done.map(|(keys, _)| &keys.result))
        .bind(kept)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(written)
    }

    /// What an attempt that isn't wanted any more may have written for nothing. Another worker can
    /// have the same version, or have finished it, and then its objects are needed.
    pub async fn unused_analysis(
        &self,
        id: AnalysisId,
        keys: &AnalysisKeys,
    ) -> Result<Vec<String>> {
        let needed: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM analyses
             WHERE run_id = $1 AND (version = $2 OR object_key = $3))",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .bind(&keys.result)
        .fetch_one(&self.pool)
        .await?;
        Ok(if needed { Vec::new() } else { keys.all() })
    }

    /// `None` when the run has no results.
    pub async fn analysis_state(&self, run: RunId) -> Result<Option<AnalysisState>> {
        let row: Option<(String, Option<String>)> =
            sqlx::query_as("SELECT state, object_key FROM analyses WHERE run_id = $1")
                .bind(Uuid::from_u128(run.0))
                .fetch_optional(&self.pool)
                .await?;
        row.map(|(state, object_key)| {
            Ok(AnalysisState {
                state: state.parse().map_err(|_| broken())?,
                object_key,
            })
        })
        .transpose()
    }
}
