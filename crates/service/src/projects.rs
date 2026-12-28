use jiff::Timestamp;
use redthread_core::{ProjectId, Role, WorkspaceId, clean_name};
use redthread_storage::{NewProjectError, ProjectRow};

use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    /// What the person asking may do here: the higher of their two roles.
    pub role: Role,
    /// Empty for someone with a role on this project only. They may not know the workspace.
    pub workspace: Option<(WorkspaceId, String)>,
    pub campaigns: i64,
    /// When the last run was made. Empty for a viewer, who may not know that there are runs.
    pub last_run: Option<Timestamp>,
}

fn read(row: ProjectRow, context: &AuthContext) -> Result<Project> {
    let role = row
        .workspace_role
        .max(row.project_role)
        .ok_or(ServiceError::NotFound)?;
    let role = context.limit(role);
    Ok(Project {
        id: row.id,
        name: row.name,
        role,
        campaigns: row.campaigns,
        last_run: row.last_run.filter(|_| role.includes(Role::Edit)),
        workspace: row
            .workspace_role
            .map(|_| (row.workspace, row.workspace_name)),
    })
}

fn taken(error: NewProjectError) -> ServiceError {
    match error {
        NewProjectError::Taken => ServiceError::NameTaken,
        NewProjectError::Storage(error) => error.into(),
    }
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
        let found = read(row.ok_or(ServiceError::NotFound)?, context)?;
        if !found.role.includes(needed) {
            return Err(ServiceError::Forbidden);
        }
        Ok(found)
    }

    pub async fn projects(&self, context: &AuthContext) -> Result<Vec<Project>> {
        let rows = self.store.projects(context.user()).await?;
        rows.into_iter().map(|row| read(row, context)).collect()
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
            .map_err(taken)?;
        tracing::info!(user = %context.user(), project = %id, "project created");
        Ok(Project {
            id,
            name: name.to_owned(),
            role: workspace.role,
            workspace: Some((workspace.id, workspace.name)),
            campaigns: 0,
            last_run: None,
        })
    }

    /// Only for a person.
    pub async fn rename_project(
        &self,
        context: &AuthContext,
        project: ProjectId,
        name: &str,
    ) -> Result<Project> {
        context.session()?;
        let found = self
            .require_project_role(context, project, Role::Edit)
            .await?;
        let name = clean_name(name)?;
        if !self
            .store
            .rename_project(project, name)
            .await
            .map_err(taken)?
        {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(user = %context.user(), %project, "project renamed");
        Ok(Project {
            name: name.to_owned(),
            ..found
        })
    }
}
