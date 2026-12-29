//! What a report is written from, read while nobody else can change the board. Two servers then
//! never write the same sentence twice, or an old one over a new one.

use redthread_core::{CampaignId, RunId};
use uuid::Uuid;

use crate::analyses::stored_results;
use crate::campaigns::{campaign, runs};
use crate::files::files;
use crate::{CampaignRow, FileRow, OpenBoard, Result, RunFiles, RunRow, Store, StoredResult};

impl OpenBoard {
    /// As it is now, with its limits.
    pub async fn campaign(&mut self) -> Result<Option<CampaignRow>> {
        let id = self.id();
        campaign(&mut self.transaction, id).await
    }

    /// In the order they were made.
    pub async fn runs(&mut self) -> Result<Vec<(RunRow, RunFiles)>> {
        let id = self.id();
        runs(&mut self.transaction, id).await
    }

    /// In the order of the runs.
    pub async fn stored_results(&mut self) -> Result<Vec<StoredResult>> {
        let id = self.id();
        stored_results(&mut self.transaction, id).await
    }

    pub async fn files(&mut self, run: RunId) -> Result<Vec<FileRow>> {
        files(&mut self.transaction, run).await
    }

    /// The timezone that the report of this campaign is in from now on: the one it has, or else
    /// this one. Kept once the board is stored.
    pub async fn report_timezone(&mut self, first: &str) -> Result<String> {
        sqlx::query(
            "INSERT INTO reports (campaign_id, workspace_id, timezone) VALUES ($1, $2, $3)
             ON CONFLICT (campaign_id) DO NOTHING",
        )
        .bind(self.campaign)
        .bind(self.workspace)
        .bind(first)
        .execute(&mut *self.transaction)
        .await?;
        let query = "SELECT timezone FROM reports WHERE campaign_id = $1";
        Ok(sqlx::query_scalar(query)
            .bind(self.campaign)
            .fetch_one(&mut *self.transaction)
            .await?)
    }

    fn id(&self) -> CampaignId {
        CampaignId(self.campaign.as_u128())
    }
}

impl Store {
    /// `None` until someone lets the report be written.
    pub async fn report_timezone(&self, campaign: CampaignId) -> Result<Option<String>> {
        let query = "SELECT timezone FROM reports WHERE campaign_id = $1";
        Ok(sqlx::query_scalar(query)
            .bind(Uuid::from_u128(campaign.0))
            .fetch_optional(&self.pool)
            .await?)
    }
}
