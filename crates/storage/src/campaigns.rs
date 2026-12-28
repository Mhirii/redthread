use jiff::Timestamp;
use jiff_sqlx::Timestamp as Stored;
use redthread_core::{CampaignId, ProjectId, RunId, RunKind, UserId};
use uuid::Uuid;

use crate::{Result, StorageError, Store};

#[derive(Debug)]
pub struct CampaignRow {
    pub id: CampaignId,
    pub project: ProjectId,
    pub name: String,
}

#[derive(Debug)]
pub struct RunRow {
    pub id: RunId,
    pub campaign: CampaignId,
    /// Its place in the campaign, starting at 1.
    pub number: i32,
    pub name: Option<String>,
    pub kind: Option<RunKind>,
    pub created_at: Timestamp,
}

fn read_campaign((id, project, name): (Uuid, Uuid, String)) -> CampaignRow {
    CampaignRow {
        id: CampaignId(id.as_u128()),
        project: ProjectId(project.as_u128()),
        name,
    }
}

type Row = (Uuid, Uuid, i32, Option<String>, Option<String>, Stored);

fn read_run((id, campaign, number, name, kind, created_at): Row) -> Result<RunRow> {
    Ok(RunRow {
        id: RunId(id.as_u128()),
        campaign: CampaignId(campaign.as_u128()),
        number,
        name,
        kind: kind
            .map(|kind| kind.parse())
            .transpose()
            .map_err(|_| StorageError::Unavailable("unknown type of run".to_owned()))?,
        created_at: created_at.to_jiff(),
    })
}

// None of these checks who is asking. `service` does.
impl Store {
    /// `None` when the project is gone.
    pub async fn add_campaign(
        &self,
        project: ProjectId,
        name: &str,
        by: UserId,
    ) -> Result<Option<CampaignRow>> {
        let row = sqlx::query_as(
            "INSERT INTO campaigns (id, workspace_id, project_id, name, created_by)
             SELECT $1, workspace_id, id, $3, $4 FROM projects WHERE id = $2
             RETURNING id, project_id, name",
        )
        .bind(Uuid::new_v4())
        .bind(Uuid::from_u128(project.0))
        .bind(name)
        .bind(Uuid::from_u128(by.0))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(read_campaign))
    }

    /// Newest first.
    pub async fn campaigns(&self, project: ProjectId) -> Result<Vec<CampaignRow>> {
        let rows = sqlx::query_as(
            "SELECT id, project_id, name FROM campaigns WHERE project_id = $1
             ORDER BY created_at DESC, id",
        )
        .bind(Uuid::from_u128(project.0))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(read_campaign).collect())
    }

    pub async fn campaign(&self, campaign: CampaignId) -> Result<Option<CampaignRow>> {
        let row = sqlx::query_as("SELECT id, project_id, name FROM campaigns WHERE id = $1")
            .bind(Uuid::from_u128(campaign.0))
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(read_campaign))
    }

    /// Gives the run the next number of its campaign. Two at once wait for each other on the
    /// campaign's row. `None` when the campaign is gone.
    pub async fn add_run(
        &self,
        campaign: CampaignId,
        name: Option<&str>,
        kind: Option<RunKind>,
        by: UserId,
    ) -> Result<Option<RunRow>> {
        sqlx::query_as(
            "WITH next AS (
                 UPDATE campaigns SET last_run = last_run + 1 WHERE id = $2
                 RETURNING id, workspace_id, last_run
             )
             INSERT INTO runs (id, workspace_id, campaign_id, number, name, kind, created_by)
             SELECT $1, workspace_id, id, last_run, $3, $4, $5 FROM next
             RETURNING id, campaign_id, number, name, kind, created_at",
        )
        .bind(Uuid::new_v4())
        .bind(Uuid::from_u128(campaign.0))
        .bind(name)
        .bind(kind.map(RunKind::as_str))
        .bind(Uuid::from_u128(by.0))
        .fetch_optional(&self.pool)
        .await?
        .map(read_run)
        .transpose()
    }

    /// In the order they were made.
    pub async fn runs(&self, campaign: CampaignId) -> Result<Vec<RunRow>> {
        sqlx::query_as(
            "SELECT id, campaign_id, number, name, kind, created_at FROM runs
             WHERE campaign_id = $1 ORDER BY number",
        )
        .bind(Uuid::from_u128(campaign.0))
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(read_run)
        .collect()
    }

    pub async fn run(&self, run: RunId) -> Result<Option<RunRow>> {
        sqlx::query_as(
            "SELECT id, campaign_id, number, name, kind, created_at FROM runs WHERE id = $1",
        )
        .bind(Uuid::from_u128(run.0))
        .fetch_optional(&self.pool)
        .await?
        .map(read_run)
        .transpose()
    }

    pub async fn project_of_run(&self, run: RunId) -> Result<Option<ProjectId>> {
        let id = sqlx::query_scalar(
            "SELECT c.project_id FROM runs r JOIN campaigns c ON c.id = r.campaign_id
             WHERE r.id = $1",
        )
        .bind(Uuid::from_u128(run.0))
        .fetch_optional(&self.pool)
        .await?;
        Ok(id.map(|id: Uuid| ProjectId(id.as_u128())))
    }

    /// `None` when the run is gone.
    pub async fn describe_run(
        &self,
        run: RunId,
        name: Option<&str>,
        kind: Option<RunKind>,
    ) -> Result<Option<RunRow>> {
        sqlx::query_as(
            "UPDATE runs SET name = $2, kind = $3 WHERE id = $1
             RETURNING id, campaign_id, number, name, kind, created_at",
        )
        .bind(Uuid::from_u128(run.0))
        .bind(name)
        .bind(kind.map(RunKind::as_str))
        .fetch_optional(&self.pool)
        .await?
        .map(read_run)
        .transpose()
    }
}
