use jiff::Timestamp;
use jiff_sqlx::Timestamp as Stored;
use redthread_core::{ProjectId, Role, UserId, WorkspaceId};
use uuid::Uuid;

use crate::{Result, StorageError, Store};

/// A project, with both roles of the person asking. At least one is set.
#[derive(Debug)]
pub struct ProjectRow {
    pub id: ProjectId,
    pub name: String,
    pub workspace: WorkspaceId,
    pub workspace_name: String,
    pub workspace_role: Option<Role>,
    pub project_role: Option<Role>,
    pub campaigns: i64,
    /// When the last run was made.
    pub last_run: Option<Timestamp>,
}

#[derive(Debug, thiserror::Error)]
pub enum NewProjectError {
    #[error("this project name is taken")]
    Taken,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

type Row = (
    Uuid,
    String,
    Uuid,
    String,
    Option<String>,
    Option<String>,
    i64,
    Option<Stored>,
);

pub(crate) fn role(text: Option<String>) -> Result<Option<Role>> {
    text.map(|text| text.parse())
        .transpose()
        .map_err(|_| StorageError::Unavailable("unknown role".to_owned()))
}

fn read(
    (id, name, workspace, workspace_name, on_workspace, on_project, campaigns, last_run): Row,
) -> Result<ProjectRow> {
    Ok(ProjectRow {
        id: ProjectId(id.as_u128()),
        name,
        workspace: WorkspaceId(workspace.as_u128()),
        workspace_name,
        workspace_role: role(on_workspace)?,
        project_role: role(on_project)?,
        campaigns,
        last_run: last_run.map(Stored::to_jiff),
    })
}

/// What user `$1` can see, all of it or only project `$2`. A banished one is there for nobody.
const VISIBLE: &str = "SELECT p.id, p.name, w.id, w.name, wr.role, pr.role,
         (SELECT count(*) FROM campaigns c WHERE c.project_id = p.id),
         (SELECT max(r.created_at) FROM runs r JOIN campaigns c ON c.id = r.campaign_id
          WHERE c.project_id = p.id)
     FROM projects p
     JOIN workspaces w ON w.id = p.workspace_id
     LEFT JOIN workspace_roles wr ON wr.workspace_id = p.workspace_id AND wr.user_id = $1
     LEFT JOIN project_roles pr ON pr.project_id = p.id AND pr.user_id = $1
     WHERE (wr.role IS NOT NULL OR pr.role IS NOT NULL) AND ($2::uuid IS NULL OR p.id = $2)
         AND p.banished_at IS NULL
     ORDER BY p.name, p.id";

impl Store {
    pub async fn add_project(
        &self,
        workspace: WorkspaceId,
        name: &str,
        by: UserId,
    ) -> Result<ProjectId, NewProjectError> {
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO projects (id, workspace_id, name, created_by) VALUES ($1, $2, $3, $4)
             ON CONFLICT (workspace_id, name) DO NOTHING RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(Uuid::from_u128(workspace.0))
        .bind(name)
        .bind(Uuid::from_u128(by.0))
        .fetch_optional(&self.pool)
        .await
        .map_err(StorageError::from)?;
        id.map(|id| ProjectId(id.as_u128()))
            .ok_or(NewProjectError::Taken)
    }

    /// False when the project is gone.
    pub async fn rename_project(
        &self,
        project: ProjectId,
        name: &str,
    ) -> Result<bool, NewProjectError> {
        let done = sqlx::query("UPDATE projects SET name = $2 WHERE id = $1")
            .bind(Uuid::from_u128(project.0))
            .bind(name)
            .execute(&self.pool)
            .await;
        match done {
            Ok(done) => Ok(done.rows_affected() == 1),
            Err(error)
                if error
                    .as_database_error()
                    .is_some_and(|error| error.is_unique_violation()) =>
            {
                Err(NewProjectError::Taken)
            }
            Err(error) => Err(StorageError::from(error).into()),
        }
    }

    /// The projects where this user has a role, or has one on the workspace.
    pub async fn projects(&self, user: UserId) -> Result<Vec<ProjectRow>> {
        sqlx::query_as(VISIBLE)
            .bind(Uuid::from_u128(user.0))
            .bind(None::<Uuid>)
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(read)
            .collect()
    }

    pub async fn project(&self, user: UserId, project: ProjectId) -> Result<Option<ProjectRow>> {
        sqlx::query_as(VISIBLE)
            .bind(Uuid::from_u128(user.0))
            .bind(Uuid::from_u128(project.0))
            .fetch_optional(&self.pool)
            .await?
            .map(read)
            .transpose()
    }

    /// False when the workspace has no project with this name.
    pub async fn set_project_role(
        &self,
        workspace: WorkspaceId,
        project: &str,
        user: UserId,
        role: Role,
    ) -> Result<bool> {
        let done = sqlx::query(
            "INSERT INTO project_roles (project_id, workspace_id, user_id, role)
             SELECT id, workspace_id, $3, $4 FROM projects WHERE workspace_id = $1 AND name = $2
             ON CONFLICT (project_id, user_id) DO UPDATE SET role = excluded.role",
        )
        .bind(Uuid::from_u128(workspace.0))
        .bind(project)
        .bind(Uuid::from_u128(user.0))
        .bind(role.as_str())
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }
}
