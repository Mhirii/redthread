//! Reading an uploaded file: whose turn it is, how far it got, and what came out.

use jiff::SignedDuration;
use redthread_core::{
    FileId, FileKind, ProjectId, ReadOutcome, ReadSettings, ReadingState, Refusal,
};
use sqlx::types::Json;
use uuid::Uuid;

use crate::files::broken;
use crate::{Result, Store, queue, scripts};

/// One attempt at reading a file. The version says for which settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadingId {
    pub file: FileId,
    pub version: i32,
}

#[derive(Debug)]
pub struct ReadingRow {
    pub id: ReadingId,
    pub kind: FileKind,
    pub size: u64,
    pub object_key: String,
    pub settings: ReadSettings,
    /// This one included. More than allowed when the file was given up.
    pub starts: i32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FinishedReading {
    pub outcome: ReadOutcome,
    /// An object in S3 that no file needs any more.
    pub unused_object: Option<String>,
}

impl Store {
    /// Counts the start and returns what to read. `None` when there is nothing to do: the file was
    /// read, or changed since. After `most` starts, the file is marked as failed instead, and the
    /// row says so with one start too many.
    pub async fn begin_reading(&self, id: ReadingId, most: i32) -> Result<Option<ReadingRow>> {
        let mut transaction = self.pool.begin().await?;
        let row: Option<(i32, String, i64, String, Json<ReadSettings>)> = sqlx::query_as(
            "UPDATE files SET starts = starts + 1, bytes_read = 0,
                 reading = CASE WHEN starts >= $3 THEN 'failed' ELSE 'reading' END
             WHERE id = $1 AND reading_version = $2 AND state = 'uploaded'
                 AND reading IN ('waiting', 'reading')
             RETURNING starts, kind, size, object_key, read_settings",
        )
        .bind(Uuid::from_u128(id.file.0))
        .bind(id.version)
        .bind(most)
        .fetch_optional(&mut *transaction)
        .await?;
        if row.as_ref().is_some_and(|(starts, ..)| *starts > most) {
            scripts::file_changed(&mut transaction, Uuid::from_u128(id.file.0)).await?;
        }
        transaction.commit().await?;
        row.map(|(starts, kind, size, object_key, Json(settings))| {
            Ok(ReadingRow {
                id,
                kind: kind.parse().map_err(|_| broken())?,
                size: size.try_into().map_err(|_| broken())?,
                object_key,
                settings,
                starts,
            })
        })
        .transpose()
    }

    /// Notes how far a reading is. False when it isn't wanted any more.
    pub async fn note_progress(&self, id: ReadingId, bytes: u64) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE files SET bytes_read = least($3, size)
             WHERE id = $1 AND reading_version = $2 AND reading = 'reading'",
        )
        .bind(Uuid::from_u128(id.file.0))
        .bind(id.version)
        .bind(i64::try_from(bytes).unwrap_or(i64::MAX))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Hands a reading back because this worker stops. The start doesn't count.
    pub async fn hand_back_reading(&self, id: ReadingId) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        let done = sqlx::query(
            "UPDATE files SET reading = 'waiting', starts = starts - 1, bytes_read = 0
             WHERE id = $1 AND reading_version = $2 AND reading = 'reading'",
        )
        .bind(Uuid::from_u128(id.file.0))
        .bind(id.version)
        .execute(&mut *transaction)
        .await?;
        if done.rows_affected() == 1 {
            queue::add_reading(&mut transaction, id, SignedDuration::ZERO).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Notes that a reading failed on our side. It is tried again after `wait`, or never.
    pub async fn fail_reading(&self, id: ReadingId, wait: Option<SignedDuration>) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        let state = if wait.is_some() {
            ReadingState::Waiting
        } else {
            ReadingState::Failed
        };
        let done = sqlx::query(
            "UPDATE files SET bytes_read = 0, reading = $3
             WHERE id = $1 AND reading_version = $2 AND reading = 'reading'",
        )
        .bind(Uuid::from_u128(id.file.0))
        .bind(id.version)
        .bind(state.as_str())
        .execute(&mut *transaction)
        .await?;
        if done.rows_affected() == 1
            && let Some(wait) = wait
        {
            queue::add_reading(&mut transaction, id, wait).await?;
        } else if done.rows_affected() == 1 {
            // The other files of the run no longer have to wait for it.
            scripts::file_changed(&mut transaction, Uuid::from_u128(id.file.0)).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Stores what came out. `None` when a newer reading replaced this one, or another worker was
    /// first. A file its run already has is refused, and one its project already has shares the
    /// object of the first.
    pub async fn finish_reading(
        &self,
        id: ReadingId,
        hash: &[u8],
        outcome: ReadOutcome,
    ) -> Result<Option<FinishedReading>> {
        let file = Uuid::from_u128(id.file.0);
        let mut transaction = self.pool.begin().await?;
        let place: Option<Uuid> = sqlx::query_scalar(
            "SELECT c.project_id FROM files f JOIN runs r ON r.id = f.run_id
             JOIN campaigns c ON c.id = r.campaign_id WHERE f.id = $1",
        )
        .bind(file)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(project) = place else {
            return Ok(None);
        };
        // One at a time per project, or two copies could each wait for the other.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("files of {}", ProjectId(project.as_u128())))
            .execute(&mut *transaction)
            .await?;
        let own: Option<String> = sqlx::query_scalar(
            "SELECT object_key FROM files
             WHERE id = $1 AND reading_version = $2 AND reading = 'reading' FOR UPDATE",
        )
        .bind(file)
        .bind(id.version)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(own) = own else {
            return Ok(None);
        };

        let first: Option<Uuid> = sqlx::query_scalar(
            "SELECT o.id FROM files f JOIN files o ON o.run_id = f.run_id
             WHERE f.id = $1 AND o.id <> f.id AND o.hash = $2 AND o.reading <> 'refused'
                 AND NOT o.duplicate
             ORDER BY o.created_at LIMIT 1",
        )
        .bind(file)
        .bind(hash)
        .fetch_optional(&mut *transaction)
        .await?;
        let outcome = match first {
            Some(first) => ReadOutcome::Refused(Refusal::Duplicate {
                of: FileId(first.as_u128()),
            }),
            None => outcome,
        };
        let shared: Option<String> = sqlx::query_scalar(
            "SELECT f.object_key FROM files f JOIN runs r ON r.id = f.run_id
             JOIN campaigns c ON c.id = r.campaign_id
             WHERE c.project_id = $1 AND f.hash = $2 AND f.object_key <> $3 LIMIT 1",
        )
        .bind(project)
        .bind(hash)
        .bind(&own)
        .fetch_optional(&mut *transaction)
        .await?;
        let state = match outcome {
            ReadOutcome::Refused(_) => ReadingState::Refused,
            ReadOutcome::Jtl(_)
            | ReadOutcome::Jmx(_)
            | ReadOutcome::Log(_)
            | ReadOutcome::Metrics(_) => ReadingState::Read,
        };
        sqlx::query(
            "UPDATE files SET reading = $2, outcome = $3, hash = $4, duplicate = $5,
                 object_key = $6, bytes_read = size
             WHERE id = $1",
        )
        .bind(file)
        .bind(state.as_str())
        .bind(Json(&outcome))
        .bind(hash)
        .bind(first.is_some())
        .bind(shared.as_ref().unwrap_or(&own))
        .execute(&mut *transaction)
        .await?;
        scripts::file_changed(&mut transaction, file).await?;
        transaction.commit().await?;
        Ok(Some(FinishedReading {
            outcome,
            unused_object: shared.map(|_| own),
        }))
    }

    /// Changes how a file is read, and whether it counts. It is read again when that can change
    /// the result, or when it failed. False when the file is gone.
    pub async fn set_read_settings(
        &self,
        file: FileId,
        settings: &ReadSettings,
        left_out: bool,
        main_script: bool,
    ) -> Result<bool> {
        let id = Uuid::from_u128(file.0);
        let mut transaction = self.pool.begin().await?;
        if main_script {
            // Two people can choose at the same moment, and only one script can be the main one.
            sqlx::query(
                "SELECT FROM runs WHERE id = (SELECT run_id FROM files WHERE id = $1)
                 FOR NO KEY UPDATE",
            )
            .bind(id)
            .execute(&mut *transaction)
            .await?;
        }
        let before: Option<(Uuid, Json<ReadSettings>, String, String, bool, bool)> =
            sqlx::query_as(
                "SELECT run_id, read_settings, state, reading, left_out, main_script FROM files
             WHERE id = $1 AND state <> 'abandoned' FOR UPDATE",
            )
            .bind(id)
            .fetch_optional(&mut *transaction)
            .await?;
        let Some((run, Json(old), state, reading, was_left_out, was_main)) = before else {
            return Ok(false);
        };
        if main_script {
            // Only one can be, so another one stops.
            sqlx::query("UPDATE files SET main_script = false WHERE run_id = $1 AND main_script")
                .bind(run)
                .execute(&mut *transaction)
                .await?;
        }
        sqlx::query(
            "UPDATE files SET read_settings = $2, left_out = $3, main_script = $4 WHERE id = $1",
        )
        .bind(id)
        .bind(Json(settings))
        .bind(left_out)
        .bind(main_script)
        .execute(&mut *transaction)
        .await?;
        let failed = reading == ReadingState::Failed.as_str();
        let again = state == "uploaded" && (old != *settings || failed);
        if again {
            let version = sqlx::query_scalar(
                "UPDATE files SET reading = 'waiting', reading_version = reading_version + 1,
                     starts = 0, bytes_read = 0, outcome = NULL
                 WHERE id = $1 RETURNING reading_version",
            )
            .bind(id)
            .fetch_one(&mut *transaction)
            .await?;
            let id = ReadingId { file, version };
            queue::add_reading(&mut transaction, id, SignedDuration::ZERO).await?;
        }
        // Saving also tries again what failed on our side.
        let changed = again || was_left_out != left_out || was_main != main_script;
        if changed || scripts::failed(&mut transaction, run).await? {
            scripts::file_changed(&mut transaction, id).await?;
        }
        transaction.commit().await?;
        Ok(true)
    }

    /// How many files wait for a worker.
    pub async fn files_waiting(&self) -> Result<i64> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM files WHERE state = 'uploaded' AND reading = 'waiting'",
        )
        .fetch_one(&self.pool)
        .await?)
    }
}
