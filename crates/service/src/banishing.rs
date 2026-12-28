//! Hiding a project, bringing it back, and asking for it to be deleted for good. Only its admins
//! can do any of it.

use jiff::{SignedDuration, Timestamp};
use redthread_core::{ProjectId, Role, WorkspaceId};
use redthread_storage::{Asked, KeptProject, Left};

use crate::{AuthContext, Result, Service, ServiceError};

const DAY: SignedDuration = SignedDuration::from_hours(24);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BanishedProject {
    pub id: ProjectId,
    pub name: String,
    /// Empty for someone with a role on this project only. They may not know the workspace.
    pub workspace: Option<(WorkspaceId, String)>,
    /// Until it is obliterated. A day that has begun counts.
    pub days_left: i64,
}

/// How much is lost when a project is obliterated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectContents {
    pub runs: i64,
    /// Private ones of others too, but only their number.
    pub cards: usize,
    /// Of the uploaded files.
    pub bytes: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObliterationState {
    Running,
    Done,
    /// So far. It is tried again.
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Obliteration {
    pub state: ObliterationState,
    /// After a failure, when it could be counted.
    pub left: Option<Left>,
}

fn role(project: &KeptProject) -> Option<Role> {
    project.workspace_role.max(project.project_role)
}

fn days_left(banished_at: Timestamp, now: Timestamp, kept: SignedDuration) -> i64 {
    let left = kept - now.duration_since(banished_at);
    let days = left.as_secs().div_euclid(DAY.as_secs());
    let begun = left.as_secs().rem_euclid(DAY.as_secs()) > 0 || left.subsec_nanos() > 0;
    (days + i64::from(begun)).max(0)
}

impl Service {
    /// For a project that is there or banished. A banished one doesn't exist for anyone but its
    /// admins, and one that is being obliterated exists for nobody.
    async fn require_admin(
        &self,
        context: &AuthContext,
        project: ProjectId,
    ) -> Result<KeptProject> {
        let found = self.store.kept_project(context.user(), project).await?;
        let found = found.ok_or(ServiceError::NotFound)?;
        if role(&found) == Some(Role::Admin) {
            Ok(found)
        } else if found.banished_at.is_some() {
            Err(ServiceError::NotFound)
        } else {
            Err(ServiceError::Forbidden)
        }
    }

    pub async fn banish_project(&self, context: &AuthContext, project: ProjectId) -> Result<()> {
        self.require_project_role(context, project, Role::Admin)
            .await?;
        if !self.store.banish_project(project, context.user()).await? {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(user = %context.user(), %project, "project banished");
        Ok(())
    }

    /// Fine when it is there already.
    pub async fn bring_back_project(
        &self,
        context: &AuthContext,
        project: ProjectId,
    ) -> Result<()> {
        self.require_admin(context, project).await?;
        if !self.store.bring_back_project(project).await? {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(user = %context.user(), %project, "project brought back");
        Ok(())
    }

    /// Those that this person can bring back, from the one with the fewest days left.
    pub async fn banished_projects(&self, context: &AuthContext) -> Result<Vec<BanishedProject>> {
        let now = Timestamp::now();
        let found = self.store.banished_projects(context.user()).await?;
        let own = found.into_iter().filter(|p| role(p) == Some(Role::Admin));
        Ok(own
            .filter_map(|project| {
                let days_left = days_left(project.banished_at?, now, self.banished_retention);
                Some(BanishedProject {
                    id: project.id,
                    name: project.name,
                    workspace: project
                        .workspace_role
                        .map(|_| (project.workspace, project.workspace_name)),
                    days_left,
                })
            })
            .collect())
    }

    pub async fn project_contents(
        &self,
        context: &AuthContext,
        project: ProjectId,
    ) -> Result<ProjectContents> {
        self.require_admin(context, project).await?;
        let found = self.store.project_contents(project).await?;
        let mut cards = 0;
        for campaign in found.campaigns {
            cards += self.store.board(campaign).await?.nodes().len();
        }
        Ok(ProjectContents {
            runs: found.runs,
            cards,
            bytes: found.bytes,
        })
    }

    /// Hides it for good. A job then deletes everything.
    pub async fn obliterate_project(
        &self,
        context: &AuthContext,
        project: ProjectId,
        name: &str,
    ) -> Result<()> {
        self.require_admin(context, project).await?;
        let asked = self
            .store
            .ask_obliteration(project, name, context.user())
            .await?;
        match asked {
            Asked::Started => {}
            Asked::WrongName => return Err(ServiceError::WrongName),
            Asked::Gone => return Err(ServiceError::NotFound),
        }
        tracing::info!(user = %context.user(), %project, "obliteration asked for");
        Ok(())
    }

    /// How far it is. Only for the person who asked, since the project and its roles are gone.
    pub async fn obliteration(
        &self,
        context: &AuthContext,
        project: ProjectId,
    ) -> Result<Obliteration> {
        let found = self.store.obliteration(context.user(), project).await?;
        let found = found.ok_or(ServiceError::NotFound)?;
        Ok(Obliteration {
            state: if found.is_done {
                ObliterationState::Done
            } else if found.has_failed {
                ObliterationState::Failed
            } else {
                ObliterationState::Running
            },
            left: found.left,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_that_has_begun_counts() {
        let start = Timestamp::UNIX_EPOCH;
        let after = |hours| days_left(start, start + SignedDuration::from_hours(hours), DAY * 30);
        let found = [0, 1, 24, 25, 29 * 24 + 1, 30 * 24, 31 * 24].map(after);
        assert_eq!(found, [30, 30, 29, 29, 1, 0, 0]);
    }
}
