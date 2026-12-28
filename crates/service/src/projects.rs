use redthread_core::{ProjectId, Role, WorkspaceId, clean_name};
use redthread_storage::{NewProjectError, ProjectRow};

use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Debug, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    /// What the person asking may do here: the higher of their two roles.
    pub role: Role,
    /// Empty for someone with a role on this project only. They may not know the workspace.
    pub workspace: Option<(WorkspaceId, String)>,
}

fn read(row: ProjectRow) -> Result<Project> {
    Ok(Project {
        id: row.id,
        name: row.name,
        role: row
            .workspace_role
            .max(row.project_role)
            .ok_or(ServiceError::NotFound)?,
        workspace: row
            .workspace_role
            .map(|_| (row.workspace, row.workspace_name)),
    })
}

impl Service {
    /// Every use of a project, and of a campaign or run in it, goes through here. Someone without a
    /// role gets the same answer as for a project that never existed.
    pub(crate) async fn require_project_role(
        &self,
        context: &AuthContext,
        project: ProjectId,
        needed: Role,
    ) -> Result<Project> {
        let row = self.store.project(context.user(), project).await?;
        let found = read(row.ok_or(ServiceError::NotFound)?)?;
        if !found.role.includes(needed) {
            return Err(ServiceError::Forbidden);
        }
        Ok(found)
    }

    pub async fn projects(&self, context: &AuthContext) -> Result<Vec<Project>> {
        let rows = self.store.projects(context.user()).await?;
        rows.into_iter().map(read).collect()
    }

    pub async fn project(&self, context: &AuthContext, project: ProjectId) -> Result<Project> {
        self.require_project_role(context, project, Role::View)
            .await
    }

    pub async fn create_project(
        &self,
        context: &AuthContext,
        workspace: WorkspaceId,
        name: &str,
    ) -> Result<Project> {
        let workspace = self.require_role(context, workspace, Role::Edit).await?;
        let name = clean_name(name)?;
        let id = self
            .store
            .add_project(workspace.id, name, context.user())
            .await
            .map_err(|error| match error {
                NewProjectError::Taken => ServiceError::NameTaken,
                NewProjectError::Storage(error) => error.into(),
            })?;
        tracing::info!(user = %context.user(), project = %id, "project created");
        Ok(Project {
            id,
            name: name.to_owned(),
            role: workspace.role,
            workspace: Some((workspace.id, workspace.name)),
        })
    }
}
