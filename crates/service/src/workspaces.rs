use redthread_core::{Role, WorkspaceId};

use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Debug, PartialEq, Eq)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    /// The role of the user asking.
    pub role: Role,
}

impl Service {
    /// Every use of a workspace starts here. Someone without a role gets the same answer as for a
    /// workspace that never existed.
    pub async fn require_role(
        &self,
        context: &AuthContext,
        workspace: WorkspaceId,
        needed: Role,
    ) -> Result<Workspace> {
        let found = self
            .store
            .workspace(context.user(), workspace)
            .await?
            .ok_or(ServiceError::NotFound)?;
        let role = context.limit(found.role);
        if !role.includes(needed) {
            return Err(ServiceError::Forbidden);
        }
        Ok(Workspace {
            id: found.id,
            name: found.name,
            role,
        })
    }

    pub async fn workspace(&self, context: &AuthContext, id: WorkspaceId) -> Result<Workspace> {
        self.require_role(context, id, Role::View).await
    }

    pub async fn workspaces(&self, context: &AuthContext) -> Result<Vec<Workspace>> {
        let rows = self.store.workspaces(context.user()).await?;
        Ok(rows
            .into_iter()
            .map(|row| Workspace {
                id: row.id,
                name: row.name,
                role: context.limit(row.role),
            })
            .collect())
    }
}
