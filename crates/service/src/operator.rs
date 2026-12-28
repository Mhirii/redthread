//! What runs without a user: the commands typed on the server, and the jobs. The HTTP side only
//! ever holds a [`Service`](crate::Service), so no route can reach these.

use std::sync::Arc;

use jiff::SignedDuration;
use redthread_analysis::CALCULATION;
use redthread_core::{ProjectId, Role, UserId, WorkspaceId, clean_name};
use redthread_storage::queue::Jobs;
use redthread_storage::{
    AnalysisId, MatchingId, NewAccountError, Objects, ReadingId, StorageError, Store,
    WorkspaceError,
};

use tokio::sync::watch;

use crate::ServiceError;
use crate::analyzing::Queries;
use crate::auth::{ATTEMPT_LIMITS, normalise};
use crate::password::{Hasher, WeakPassword, check_strength};
use crate::reading::Reading;

#[derive(Debug, thiserror::Error)]
pub enum OperatorError {
    #[error("there is no user with this email")]
    UnknownUser,
    #[error("there is no workspace with this name")]
    UnknownWorkspace,
    #[error("there is no project with this name in this workspace")]
    UnknownProject,
    #[error("this isn't an email address")]
    NotAnEmail,
    #[error("a workspace needs a name")]
    NoName,
    #[error(transparent)]
    User(#[from] NewAccountError),
    #[error(transparent)]
    Workspace(#[from] WorkspaceError),
    #[error(transparent)]
    WeakPassword(#[from] WeakPassword),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Service(#[from] ServiceError),
}

type Result<T, E = OperatorError> = std::result::Result<T, E>;

pub struct Operator {
    store: Store,
    hasher: Hasher,
}

impl Operator {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            hasher: Hasher::default(),
        }
    }

    pub async fn create_workspace(&self, name: &str) -> Result<WorkspaceId> {
        let name = name.trim();
        if name.is_empty() {
            return Err(OperatorError::NoName);
        }
        Ok(self.store.add_workspace(name).await?)
    }

    pub async fn add_user(&self, email: &str, password: &str) -> Result<UserId> {
        let email = normalise(email);
        if !email
            .split_once('@')
            .is_some_and(|(name, host)| !name.is_empty() && !host.is_empty())
        {
            return Err(OperatorError::NotAnEmail);
        }
        check_strength(password)?;
        let hash = self.hasher.hash(password).await?;
        Ok(self.store.add_account(&email, &hash).await?)
    }

    pub async fn set_role(&self, email: &str, workspace: &str, role: Role) -> Result<()> {
        let user = self.user(email).await?;
        let workspace = self.workspace(workspace).await?;
        Ok(self.store.set_role(workspace, user, role).await?)
    }

    /// Next to the role on the workspace, if there is one. The higher one counts.
    pub async fn set_project_role(
        &self,
        email: &str,
        workspace: &str,
        project: &str,
        role: Role,
    ) -> Result<()> {
        let user = self.user(email).await?;
        let workspace = self.workspace(workspace).await?;
        let project = clean_name(project).map_err(|_| OperatorError::UnknownProject)?;
        if self
            .store
            .set_project_role(workspace, project, user, role)
            .await?
        {
            Ok(())
        } else {
            Err(OperatorError::UnknownProject)
        }
    }

    /// Also revokes every session and token of this user.
    pub async fn reset_password(&self, email: &str, password: &str) -> Result<()> {
        check_strength(password)?;
        let user = self.user(email).await?;
        let hash = self.hasher.hash(password).await?;
        self.store.replace_password(user, &hash, None, None).await?;
        Ok(())
    }

    async fn workspace(&self, name: &str) -> Result<WorkspaceId> {
        self.store
            .workspace_by_name(name.trim())
            .await?
            .ok_or(OperatorError::UnknownWorkspace)
    }

    async fn user(&self, email: &str) -> Result<UserId> {
        let found = self.store.account_by_email(&normalise(email)).await?;
        Ok(found.ok_or(OperatorError::UnknownUser)?.id)
    }
}

/// The code behind the jobs.
#[derive(Clone)]
pub struct WorkerJobs {
    pub store: Store,
    /// How long an ended session or token stays visible.
    pub session_retention: SignedDuration,
    pub objects: Arc<dyn Objects>,
    /// How long an upload can wait for its next part.
    pub upload_retention: SignedDuration,
    /// How long a banished project can be brought back.
    pub banished_retention: SignedDuration,
    pub reading: Reading,
    pub queries: Queries,
    /// Turns true when this worker has to stop.
    pub stop: watch::Receiver<bool>,
}

impl Jobs for WorkerJobs {
    async fn clean_up(&self) -> Result<(), StorageError> {
        let sessions = self
            .store
            .delete_sessions_ended_before(self.session_retention)
            .await?;
        let tokens = self
            .store
            .delete_tokens_revoked_before(self.session_retention)
            .await?;
        let attempts = self
            .store
            .delete_attempts_older_than(ATTEMPT_LIMITS.window)
            .await?;
        let uploads = self.delete_abandoned_uploads().await?;
        let analyses = self.store.ask_missing_analyses(CALCULATION).await?;
        let projects = self
            .store
            .ask_overdue_obliterations(self.banished_retention)
            .await?;
        tracing::info!(
            sessions,
            tokens,
            attempts,
            uploads,
            analyses,
            projects,
            "cleaned up"
        );
        Ok(())
    }

    async fn read_file(&self, id: ReadingId) -> Result<(), StorageError> {
        self.read(id).await
    }

    async fn match_script(&self, id: MatchingId) -> Result<(), StorageError> {
        self.match_run(id).await
    }

    async fn analyze_run(&self, id: AnalysisId) -> Result<(), StorageError> {
        self.analyze(id).await
    }

    async fn obliterate_project(&self, id: ProjectId) -> Result<(), StorageError> {
        self.obliterate(id).await
    }
}

impl WorkerJobs {
    /// Those that fail stay hidden, and are tried again an hour later.
    async fn delete_abandoned_uploads(&self) -> Result<u64, StorageError> {
        let mut deleted = 0;
        for file in self.store.abandon_uploads(self.upload_retention).await? {
            // The parts may have been put together without Postgres hearing of it.
            let gone = async {
                self.objects
                    .abandon(&file.object_key, &file.upload_id)
                    .await?;
                self.objects.delete(&file.object_key).await
            };
            match gone.await {
                Ok(()) => {
                    self.store.forget_file(file.id).await?;
                    deleted += 1;
                }
                Err(error) => {
                    tracing::warn!(file = %file.id, %error, "an abandoned upload stays for now");
                }
            }
        }
        Ok(deleted)
    }
}
