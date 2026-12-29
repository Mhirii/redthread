//! The edges between the phases of a run that a person moved.

use redthread_core::{MovedEdges, RunId, UserId};
use sqlx::PgConnection;
use sqlx::types::Json;
use uuid::Uuid;

use crate::analyses::ask_from_rows;
use crate::{Result, Store};

#[derive(Debug)]
pub struct StoredEdges {
    pub moved: MovedEdges,
    /// Whether the run still has the files and settings that they were made for.
    pub same_files: bool,
}

/// The results and scripts of a run that were read and count, with their settings. The run is `$1`.
macro_rules! files_of_run {
    () => {
        "(SELECT coalesce(jsonb_agg(jsonb_build_object('file', files.id,
                 'settings', files.read_settings, 'main_script', files.main_script)
             ORDER BY files.id), '[]')
         FROM files WHERE files.run_id = $1 AND files.reading = 'read'
             AND files.state = 'uploaded' AND NOT files.left_out AND files.kind IN ('jtl', 'jmx'))"
    };
}
pub(crate) use files_of_run;

pub(crate) async fn edges_of(
    connection: &mut PgConnection,
    run: Uuid,
) -> Result<Option<StoredEdges>> {
    let row: Option<(Json<MovedEdges>, bool)> = sqlx::query_as(concat!(
        "SELECT moved, made_for = ",
        files_of_run!(),
        " FROM phase_edges WHERE run_id = $1"
    ))
    .bind(run)
    .fetch_optional(connection)
    .await?;
    Ok(row.map(|(Json(moved), same_files)| StoredEdges { moved, same_files }))
}

impl Store {
    /// Keeps edges that a person moved, and asks for the analysis again. False when the guess that
    /// they were made for isn't the one of the last result, or when a file, a setting or a
    /// correction changed since and the next guess isn't there yet.
    pub async fn move_edges(&self, run: RunId, moved: &MovedEdges, user: UserId) -> Result<bool> {
        let run = Uuid::from_u128(run.0);
        let mut transaction = self.pool.begin().await?;
        // Whoever changes a file of the run also takes this row, so the list below is the one that
        // the guess was made from.
        let same_guess = sqlx::query(
            "SELECT FROM analyses
             WHERE run_id = $1 AND rows_version = version AND guess = $2 FOR UPDATE",
        )
        .bind(run)
        .bind(Json(&moved.guess))
        .fetch_optional(&mut *transaction)
        .await?;
        if same_guess.is_none() {
            return Ok(false);
        }
        sqlx::query(concat!(
            "INSERT INTO phase_edges (run_id, workspace_id, moved, made_for, created_by)
             SELECT id, workspace_id, $2, ",
            files_of_run!(),
            ", $3 FROM runs WHERE id = $1
             ON CONFLICT (run_id) DO UPDATE SET moved = excluded.moved,
                 made_for = excluded.made_for, created_by = excluded.created_by,
                 created_at = now()"
        ))
        .bind(run)
        .bind(Json(moved))
        .bind(Uuid::from_u128(user.0))
        .execute(&mut *transaction)
        .await?;
        ask_from_rows(&mut transaction, &[run]).await?;
        transaction.commit().await?;
        Ok(true)
    }

    /// Whether some are kept, also those that don't count because the files changed since.
    pub async fn has_moved_edges(&self, run: RunId) -> Result<bool> {
        let found = sqlx::query_scalar("SELECT EXISTS (SELECT FROM phase_edges WHERE run_id = $1)");
        Ok(found
            .bind(Uuid::from_u128(run.0))
            .fetch_one(&self.pool)
            .await?)
    }

    /// Goes back to the guess. False when nobody had moved anything.
    pub async fn forget_edges(&self, run: RunId) -> Result<bool> {
        let run = Uuid::from_u128(run.0);
        let mut transaction = self.pool.begin().await?;
        // In the same order as above, or two people could wait for each other.
        sqlx::query("SELECT FROM analyses WHERE run_id = $1 FOR UPDATE")
            .bind(run)
            .execute(&mut *transaction)
            .await?;
        let done = sqlx::query("DELETE FROM phase_edges WHERE run_id = $1")
            .bind(run)
            .execute(&mut *transaction)
            .await?;
        let had_some = done.rows_affected() == 1;
        if had_some {
            ask_from_rows(&mut transaction, &[run]).await?;
        }
        transaction.commit().await?;
        Ok(had_some)
    }
}
