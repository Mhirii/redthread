use jiff::SignedDuration;
use redthread_core::{
    FileId, FileKind, FileState, ProjectId, ReadOutcome, ReadSettings, ReadingState, RunId, UserId,
};
use sqlx::PgConnection;
use sqlx::types::Json;
use uuid::Uuid;

use crate::{ReadingId, Result, StorageError, Store, queue, scripts};

#[derive(Debug)]
pub struct NewFile<'a> {
    pub id: FileId,
    pub run: RunId,
    pub name: &'a str,
    pub kind: FileKind,
    pub size: u64,
    pub injector: Option<&'a str>,
    pub object_key: &'a str,
    pub upload_id: &'a str,
    pub settings: &'a ReadSettings,
}

#[derive(Debug)]
pub struct FileRow {
    pub id: FileId,
    pub run: RunId,
    pub project: ProjectId,
    pub name: String,
    pub kind: FileKind,
    /// Who added it.
    pub by: UserId,
    pub size: u64,
    pub injector: Option<String>,
    pub state: FileState,
    pub object_key: String,
    pub upload_id: String,
    /// The numbers of the parts that arrived, in order. Empty once the file is complete.
    pub parts: Vec<u32>,
    /// Only means something once the file is complete.
    pub reading: ReadingState,
    pub bytes_read: u64,
    pub settings: ReadSettings,
    pub left_out: bool,
    /// Chosen by a person.
    pub main_script: bool,
    pub outcome: Option<ReadOutcome>,
}

/// What a search looks at.
#[derive(Debug)]
pub struct FileWords {
    pub id: FileId,
    pub run: RunId,
    pub name: String,
    pub kind: FileKind,
    pub outcome: Option<ReadOutcome>,
}

/// An upload nobody continued, whose data can go.
#[derive(Debug)]
pub struct AbandonedFile {
    pub id: FileId,
    pub object_key: String,
    pub upload_id: String,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    run_id: Uuid,
    project_id: Uuid,
    name: String,
    kind: String,
    created_by: Uuid,
    size: i64,
    injector: Option<String>,
    state: String,
    object_key: String,
    upload_id: String,
    parts: Vec<i32>,
    reading: String,
    bytes_read: i64,
    read_settings: Json<ReadSettings>,
    left_out: bool,
    main_script: bool,
    outcome: Option<Json<ReadOutcome>>,
}

pub(crate) fn broken() -> StorageError {
    StorageError::Unavailable("a file's row makes no sense".to_owned())
}

fn read(row: Row) -> Result<FileRow> {
    Ok(FileRow {
        id: FileId(row.id.as_u128()),
        run: RunId(row.run_id.as_u128()),
        project: ProjectId(row.project_id.as_u128()),
        name: row.name,
        kind: row.kind.parse().map_err(|_| broken())?,
        by: UserId(row.created_by.as_u128()),
        size: row.size.try_into().map_err(|_| broken())?,
        injector: row.injector,
        state: row.state.parse().map_err(|_| broken())?,
        object_key: row.object_key,
        upload_id: row.upload_id,
        parts: row
            .parts
            .into_iter()
            .map(|number| number.try_into().map_err(|_| broken()))
            .collect::<Result<_>>()?,
        reading: row.reading.parse().map_err(|_| broken())?,
        bytes_read: row.bytes_read.try_into().map_err(|_| broken())?,
        settings: row.read_settings.0,
        left_out: row.left_out,
        main_script: row.main_script,
        outcome: row.outcome.map(|outcome| outcome.0),
    })
}

/// One file (`$1`) or all those of a run (`$2`).
const FILES: &str =
    "SELECT f.id, f.run_id, c.project_id, f.name, f.kind, f.created_by, f.size, f.injector,
            f.state, f.object_key, f.upload_id, f.reading, f.bytes_read, f.read_settings,
            f.left_out, f.main_script, f.outcome,
            ARRAY(SELECT number FROM file_parts
                  WHERE file_id = f.id AND tag IS NOT NULL ORDER BY number) AS parts
     FROM files f JOIN runs r ON r.id = f.run_id JOIN campaigns c ON c.id = r.campaign_id
     WHERE f.state <> 'abandoned' AND (f.id = $1 OR f.run_id = $2)
     ORDER BY f.created_at, f.id";

// None of these checks who is asking. `service` does.
pub(crate) async fn files(connection: &mut PgConnection, run: RunId) -> Result<Vec<FileRow>> {
    sqlx::query_as::<_, Row>(FILES)
        .bind(None::<Uuid>)
        .bind(Uuid::from_u128(run.0))
        .fetch_all(connection)
        .await?
        .into_iter()
        .map(read)
        .collect()
}

impl Store {
    /// False when the run is gone.
    pub async fn add_file(&self, file: NewFile<'_>, by: UserId) -> Result<bool> {
        let size = i64::try_from(file.size).map_err(|_| broken())?;
        let done = sqlx::query(
            "INSERT INTO files (id, workspace_id, run_id, name, kind, size, injector, state,
                                object_key, upload_id, created_by, read_settings)
             SELECT $1, workspace_id, id, $3, $4, $5, $6, 'uploading', $7, $8, $9, $10
             FROM runs WHERE id = $2",
        )
        .bind(Uuid::from_u128(file.id.0))
        .bind(Uuid::from_u128(file.run.0))
        .bind(file.name)
        .bind(file.kind.as_str())
        .bind(size)
        .bind(file.injector)
        .bind(file.object_key)
        .bind(file.upload_id)
        .bind(Uuid::from_u128(by.0))
        .bind(Json(file.settings))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    pub async fn file(&self, file: FileId) -> Result<Option<FileRow>> {
        sqlx::query_as::<_, Row>(FILES)
            .bind(Uuid::from_u128(file.0))
            .bind(None::<Uuid>)
            .fetch_optional(&self.pool)
            .await?
            .map(read)
            .transpose()
    }

    /// In the order they were announced.
    pub async fn files(&self, run: RunId) -> Result<Vec<FileRow>> {
        let mut connection = self.pool.acquire().await?;
        files(&mut connection, run).await
    }

    /// All files of a project, the newest first.
    pub async fn file_words(&self, project: ProjectId) -> Result<Vec<FileWords>> {
        type Row = (Uuid, Uuid, String, String, Option<Json<ReadOutcome>>);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT f.id, f.run_id, f.name, f.kind, f.outcome
             FROM files f JOIN runs r ON r.id = f.run_id JOIN campaigns c ON c.id = r.campaign_id
             WHERE c.project_id = $1 AND f.state <> 'abandoned'
             ORDER BY f.created_at DESC, f.id",
        )
        .bind(Uuid::from_u128(project.0))
        .fetch_all(&self.pool)
        .await?;
        let read = |(id, run, name, kind, outcome): Row| {
            Ok(FileWords {
                id: FileId(id.as_u128()),
                run: RunId(run.as_u128()),
                name,
                kind: kind.parse().map_err(|_| broken())?,
                outcome: outcome.map(|outcome| outcome.0),
            })
        };
        rows.into_iter().map(read).collect()
    }

    /// Reserves a part for the caller, so that S3 never gets two of the same number. False when it
    /// arrived already, is being sent by someone else, or the file takes no more parts. A claim
    /// older than `lease` belonged to a server that died.
    pub async fn claim_part(
        &self,
        file: FileId,
        number: u32,
        lease: SignedDuration,
    ) -> Result<bool> {
        let done = sqlx::query(
            "INSERT INTO file_parts (file_id, workspace_id, number)
             SELECT id, workspace_id, $2 FROM files WHERE id = $1 AND state = 'uploading'
             ON CONFLICT (file_id, number) DO UPDATE SET claimed_at = now()
             WHERE file_parts.tag IS NULL
                 AND file_parts.claimed_at < now() - make_interval(secs => $3)",
        )
        .bind(Uuid::from_u128(file.0))
        .bind(i32::try_from(number).map_err(|_| broken())?)
        .bind(lease.as_secs_f64())
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Notes that a claimed part arrived.
    pub async fn add_part(&self, file: FileId, number: u32, tag: &str) -> Result<()> {
        sqlx::query(
            "WITH part AS (
                 UPDATE file_parts SET tag = $3 WHERE file_id = $1 AND number = $2
                 RETURNING file_id
             )
             UPDATE files SET last_part_at = now() FROM part WHERE id = part.file_id",
        )
        .bind(Uuid::from_u128(file.0))
        .bind(i32::try_from(number).map_err(|_| broken())?)
        .bind(tag)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Gives up a claim, so that the part can be sent again at once.
    pub async fn release_part(&self, file: FileId, number: u32) -> Result<()> {
        sqlx::query("DELETE FROM file_parts WHERE file_id = $1 AND number = $2 AND tag IS NULL")
            .bind(Uuid::from_u128(file.0))
            .bind(i32::try_from(number).map_err(|_| broken())?)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The parts that arrived, in order, with their tags.
    pub async fn parts(&self, file: FileId) -> Result<Vec<(u32, String)>> {
        let rows: Vec<(i32, String)> =
            sqlx::query_as("SELECT number, tag FROM file_parts WHERE file_id = $1 AND tag IS NOT NULL ORDER BY number")
                .bind(Uuid::from_u128(file.0))
                .fetch_all(&self.pool)
                .await?;
        rows.into_iter()
            .map(|(number, tag)| Ok((number.try_into().map_err(|_| broken())?, tag)))
            .collect()
    }

    /// Marks a file as complete, and asks for it to be read. A picture counts as read, and changes
    /// nothing about its run. False when it already was complete, or was abandoned.
    pub async fn finish_file(&self, file: FileId) -> Result<bool> {
        let id = Uuid::from_u128(file.0);
        let mut transaction = self.pool.begin().await?;
        let finished: Option<(i32, String)> = sqlx::query_as(
            "UPDATE files SET state = 'uploaded',
                 reading = CASE WHEN kind = 'picture' THEN 'read' ELSE reading END
             WHERE id = $1 AND state = 'uploading'
             RETURNING reading_version, kind",
        )
        .bind(id)
        .fetch_optional(&mut *transaction)
        .await?;
        if let Some((version, kind)) = &finished {
            if kind != FileKind::Picture.as_str() {
                let version = *version;
                queue::add_reading(
                    &mut transaction,
                    ReadingId { file, version },
                    SignedDuration::ZERO,
                )
                .await?;
                // The script results are out of date until it is read.
                scripts::file_changed(&mut transaction, id).await?;
            }
            sqlx::query("DELETE FROM file_parts WHERE file_id = $1")
                .bind(id)
                .execute(&mut *transaction)
                .await?;
        }
        transaction.commit().await?;
        Ok(finished.is_some())
    }

    /// Hides the uploads without a new part for this long, and returns them with those an earlier
    /// cleanup couldn't finish.
    pub async fn abandon_uploads(&self, silent_for: SignedDuration) -> Result<Vec<AbandonedFile>> {
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "UPDATE files SET state = 'abandoned'
             WHERE state = 'abandoned' OR (state = 'uploading' AND last_part_at < now() - make_interval(secs => $1))
             RETURNING id, object_key, upload_id",
        )
        .bind(silent_for.as_secs_f64())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, object_key, upload_id)| AbandonedFile {
                id: FileId(id.as_u128()),
                object_key,
                upload_id,
            })
            .collect())
    }

    /// Removes the row of an abandoned file, once its data is gone.
    pub async fn forget_file(&self, file: FileId) -> Result<()> {
        sqlx::query("DELETE FROM files WHERE id = $1 AND state = 'abandoned'")
            .bind(Uuid::from_u128(file.0))
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
