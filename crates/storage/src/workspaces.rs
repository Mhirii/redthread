use redthread_core::{Role, UserId, WorkspaceId};
use uuid::Uuid;

use crate::{Result, StorageError, Store};

#[derive(Debug)]
pub struct WorkspaceRow {
    pub id: WorkspaceId,
    pub name: String,
    pub role: Role,
}

#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error("this workspace name is taken")]
    Taken,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

fn read((id, name, role): (Uuid, String, String)) -> Result<WorkspaceRow> {
    Ok(WorkspaceRow {
        id: WorkspaceId(id.as_u128()),
        name,
        role: role
            .parse()
            .map_err(|_| StorageError::Unavailable("unknown role".to_owned()))?,
    })
}

impl Store {
    pub async fn add_workspace(&self, name: &str) -> Result<WorkspaceId, WorkspaceError> {
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO workspaces (id, name) VALUES ($1, $2)
             ON CONFLICT (name) DO NOTHING RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(name)
        .fetch_optional(&self.pool)
        .await
        .map_err(StorageError::from)?;
        id.map(|id: Uuid| WorkspaceId(id.as_u128()))
            .ok_or(WorkspaceError::Taken)
    }

    pub async fn workspace_by_name(&self, name: &str) -> Result<Option<WorkspaceId>> {
        let id = sqlx::query_scalar("SELECT id FROM workspaces WHERE name = $1")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(id.map(|id: Uuid| WorkspaceId(id.as_u128())))
    }

    pub async fn set_role(&self, workspace: WorkspaceId, user: UserId, role: Role) -> Result<()> {
        sqlx::query(
            "INSERT INTO workspace_roles (workspace_id, user_id, role) VALUES ($1, $2, $3)
             ON CONFLICT (workspace_id, user_id) DO UPDATE SET role = excluded.role",
        )
        .bind(Uuid::from_u128(workspace.0))
        .bind(Uuid::from_u128(user.0))
        .bind(role.as_str())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The workspaces where this user has a role.
    pub async fn workspaces(&self, user: UserId) -> Result<Vec<WorkspaceRow>> {
        sqlx::query_as(
            "SELECT w.id, w.name, r.role FROM workspaces w
             JOIN workspace_roles r ON r.workspace_id = w.id
             WHERE r.user_id = $1 ORDER BY w.name",
        )
        .bind(Uuid::from_u128(user.0))
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(read)
        .collect()
    }

    pub async fn workspace(
        &self,
        user: UserId,
        workspace: WorkspaceId,
    ) -> Result<Option<WorkspaceRow>> {
        sqlx::query_as(
            "SELECT w.id, w.name, r.role FROM workspaces w
             JOIN workspace_roles r ON r.workspace_id = w.id
             WHERE r.user_id = $1 AND w.id = $2",
        )
        .bind(Uuid::from_u128(user.0))
        .bind(Uuid::from_u128(workspace.0))
        .fetch_optional(&self.pool)
        .await?
        .map(read)
        .transpose()
    }
}
