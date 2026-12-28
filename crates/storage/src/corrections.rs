//! What people said about the script of a run, where the app only guessed or found nothing.

use redthread_core::{DependencyId, ElementId, RunId, UserId};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Result, Store, scripts};

/// All of them for one run.
#[derive(Clone, Debug, Default)]
pub struct Corrections {
    /// Which element a label belongs to.
    pub labels: Vec<(String, ElementId)>,
    /// Whether a dependency is real.
    pub dependencies: Vec<(DependencyId, bool)>,
}

pub(crate) async fn corrections(connection: &mut PgConnection, run: Uuid) -> Result<Corrections> {
    let labels: Vec<(String, Uuid)> =
        sqlx::query_as("SELECT label, element_id FROM label_choices WHERE run_id = $1")
            .bind(run)
            .fetch_all(&mut *connection)
            .await?;
    let dependencies: Vec<(Uuid, bool)> =
        sqlx::query_as("SELECT dependency_id, holds FROM dependency_answers WHERE run_id = $1")
            .bind(run)
            .fetch_all(connection)
            .await?;
    let element = |(label, id): (String, Uuid)| (label, ElementId(id.as_u128()));
    let dependency = |(id, holds): (Uuid, bool)| (DependencyId(id.as_u128()), holds);
    Ok(Corrections {
        labels: labels.into_iter().map(element).collect(),
        dependencies: dependencies.into_iter().map(dependency).collect(),
    })
}

impl Store {
    /// Says which element a label belongs to, or takes that back. The script results are then
    /// worked out again.
    pub async fn choose_label(
        &self,
        run: RunId,
        label: &str,
        element: Option<ElementId>,
        user: UserId,
    ) -> Result<()> {
        let run = Uuid::from_u128(run.0);
        let mut transaction = self.pool.begin().await?;
        let query = if let Some(element) = element {
            sqlx::query(
                "INSERT INTO label_choices (run_id, workspace_id, label, element_id, created_by)
                 SELECT id, workspace_id, $2, $3, $4 FROM runs WHERE id = $1
                 ON CONFLICT (run_id, label) DO UPDATE
                     SET element_id = $3, created_by = $4, created_at = now()",
            )
            .bind(run)
            .bind(label)
            .bind(Uuid::from_u128(element.0))
            .bind(Uuid::from_u128(user.0))
        } else {
            sqlx::query("DELETE FROM label_choices WHERE run_id = $1 AND label = $2")
                .bind(run)
                .bind(label)
        };
        query.execute(&mut *transaction).await?;
        scripts::files_changed(&mut transaction, run).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Says whether a dependency is real, or takes that back.
    pub async fn answer_dependency(
        &self,
        run: RunId,
        dependency: DependencyId,
        holds: Option<bool>,
        user: UserId,
    ) -> Result<()> {
        let run = Uuid::from_u128(run.0);
        let dependency = Uuid::from_u128(dependency.0);
        let mut transaction = self.pool.begin().await?;
        let query = if let Some(holds) = holds {
            sqlx::query(
                "INSERT INTO dependency_answers
                     (run_id, workspace_id, dependency_id, holds, created_by)
                 SELECT id, workspace_id, $2, $3, $4 FROM runs WHERE id = $1
                 ON CONFLICT (run_id, dependency_id) DO UPDATE
                     SET holds = $3, created_by = $4, created_at = now()",
            )
            .bind(run)
            .bind(dependency)
            .bind(holds)
            .bind(Uuid::from_u128(user.0))
        } else {
            sqlx::query("DELETE FROM dependency_answers WHERE run_id = $1 AND dependency_id = $2")
                .bind(run)
                .bind(dependency)
        };
        query.execute(&mut *transaction).await?;
        scripts::files_changed(&mut transaction, run).await?;
        transaction.commit().await?;
        Ok(())
    }
}
