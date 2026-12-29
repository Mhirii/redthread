//! What people said about the script of a run, where the app only guessed or found nothing.

use redthread_core::{DependencyId, ElementId, ProjectId, RunId, UserId};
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
    /// What the scripts of the project do with variables, where their code doesn't show it.
    pub scripts: Vec<AnsweredScript>,
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct AnsweredScript {
    pub content_hash: String,
    pub reads: Vec<String>,
    pub sets: Vec<String>,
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
            .fetch_all(&mut *connection)
            .await?;
    let scripts: Vec<AnsweredScript> = sqlx::query_as(
        "SELECT a.content_hash, a.reads, a.sets FROM script_answers a
         JOIN campaigns c ON c.project_id = a.project_id
         JOIN runs r ON r.campaign_id = c.id WHERE r.id = $1",
    )
    .bind(run)
    .fetch_all(connection)
    .await?;
    let element = |(label, id): (String, Uuid)| (label, ElementId(id.as_u128()));
    let dependency = |(id, holds): (Uuid, bool)| (DependencyId(id.as_u128()), holds);
    Ok(Corrections {
        labels: labels.into_iter().map(element).collect(),
        dependencies: dependencies.into_iter().map(dependency).collect(),
        scripts,
    })
}

impl Store {
    pub async fn has_script_answer(&self, project: ProjectId, content_hash: &str) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM script_answers
             WHERE project_id = $1 AND content_hash = $2)",
        )
        .bind(Uuid::from_u128(project.0))
        .bind(content_hash)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Says what a script reads and sets. The script results of these runs are then worked out
    /// again.
    pub async fn answer_script(
        &self,
        project: ProjectId,
        content_hash: &str,
        (reads, sets): (&[String], &[String]),
        user: UserId,
        runs: &[RunId],
    ) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO script_answers
                 (project_id, workspace_id, content_hash, reads, sets, created_by)
             SELECT id, workspace_id, $2, $3, $4, $5 FROM projects WHERE id = $1
             ON CONFLICT (project_id, content_hash) DO UPDATE
                 SET reads = $3, sets = $4, created_by = $5, created_at = now()",
        )
        .bind(Uuid::from_u128(project.0))
        .bind(content_hash)
        .bind(reads)
        .bind(sets)
        .bind(Uuid::from_u128(user.0))
        .execute(&mut *transaction)
        .await?;
        for run in runs {
            scripts::files_changed(&mut transaction, Uuid::from_u128(run.0)).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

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
