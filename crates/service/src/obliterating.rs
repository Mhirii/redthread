//! Deletes everything of a project, and looks whether anything is left.

use std::time::Duration;

use jiff::SignedDuration;
use redthread_core::ProjectId;
use redthread_storage::{Left, StorageError};

use crate::operator::WorkerJobs;
use crate::reading::wait_after;

/// Between two tries, once the first ones failed.
const LONG_WAIT: SignedDuration = SignedDuration::from_hours(1);
/// How often to look whether the project's other jobs have ended.
const LOOK: Duration = Duration::from_millis(250);
/// They notice within a second. One whose worker died is taken from it later than this.
const LOOKS: u32 = 120;

enum End {
    Done,
    /// This worker is stopping.
    Stopped,
    /// With what is left, when it could be counted.
    Failed(Option<Left>),
}

impl WorkerJobs {
    /// Safe to run twice: what is gone already is fine.
    pub(crate) async fn obliterate(&self, project: ProjectId) -> Result<(), StorageError> {
        let Some(started) = self.store.begin_obliteration(project).await? else {
            return Ok(());
        };
        match self.delete_everything(project, &started.uploads).await? {
            End::Done => {
                self.store.finish_obliteration(project).await?;
                tracing::info!(%project, "project obliterated");
            }
            End::Stopped => self.store.hand_back_obliteration(project).await?,
            End::Failed(left) => {
                let wait = wait_after(started.starts).unwrap_or(LONG_WAIT);
                let seconds = wait.as_secs();
                tracing::error!(%project, ?left, seconds, "a project isn't gone yet, and is tried again later");
                self.store.fail_obliteration(project, left, wait).await?;
            }
        }
        Ok(())
    }

    /// The files go first, because only the rows lead to unfinished uploads.
    async fn delete_everything(
        &self,
        project: ProjectId,
        uploads: &[(String, String)],
    ) -> Result<End, StorageError> {
        // They could write new files.
        if !self.others_ended(project).await? {
            return if *self.stop.borrow() {
                Ok(End::Stopped)
            } else {
                self.failed(project).await
            };
        }
        for (key, upload) in uploads {
            if let Err(error) = self.objects.abandon(key, upload).await {
                tracing::warn!(%project, %error, "an unfinished upload can't be ended");
                return self.failed(project).await;
            }
        }
        // Every key starts with the project's ID.
        let folder = project.to_string();
        let files = match self.objects.list(&folder).await {
            Ok(files) => files,
            Err(error) => {
                tracing::warn!(%project, %error, "the files can't be listed");
                return self.failed(project).await;
            }
        };
        for (deleted, key) in files.iter().enumerate() {
            if *self.stop.borrow() {
                return Ok(End::Stopped);
            }
            if let Err(error) = self.objects.delete(key).await {
                tracing::warn!(%project, %error, "a file can't be deleted");
                let left = self.left(project, files.len() - deleted).await?;
                return Ok(End::Failed(Some(left)));
            }
        }
        self.store.delete_project(project).await?;

        let Ok(files) = self.objects.list(&folder).await else {
            return self.failed(project).await;
        };
        let left = self.left(project, files.len()).await?;
        Ok(if left.is_nothing() {
            End::Done
        } else {
            End::Failed(Some(left))
        })
    }

    /// Whether no worker has a job of this project any more. None can start.
    async fn others_ended(&self, project: ProjectId) -> Result<bool, StorageError> {
        for _ in 0..LOOKS {
            if !self.store.has_running_jobs(project).await? {
                return Ok(true);
            }
            if *self.stop.borrow() {
                break;
            }
            tokio::time::sleep(LOOK).await;
        }
        Ok(false)
    }

    async fn left(&self, project: ProjectId, files: usize) -> Result<Left, StorageError> {
        Ok(Left {
            files: i64::try_from(files).unwrap_or(i64::MAX),
            rows: self.store.count_rows(project).await?,
        })
    }

    async fn failed(&self, project: ProjectId) -> Result<End, StorageError> {
        Ok(match self.objects.list(&project.to_string()).await {
            Ok(files) => End::Failed(Some(self.left(project, files.len()).await?)),
            Err(_) => End::Failed(None),
        })
    }
}
