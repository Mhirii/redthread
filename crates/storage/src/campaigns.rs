use jiff::Timestamp;
use jiff_sqlx::Timestamp as Stored;
use redthread_core::{CampaignId, ProjectId, RunId, RunKind, UserId};
use uuid::Uuid;

use crate::live::tell;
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

/// How many files of a run are in which state. Those that are left out don't count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunFiles {
    /// Still on their way, waiting or being read.
    pub working: i64,
    pub read: i64,
    /// Refused or failed, so a person has to look.
    pub stopped: i64,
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

    /// `None` when the campaign is gone.
    pub async fn rename_campaign(
        &self,
        campaign: CampaignId,
        name: &str,
    ) -> Result<Option<CampaignRow>> {
        let row = sqlx::query_as(
            "UPDATE campaigns SET name = $2 WHERE id = $1 RETURNING id, project_id, name",
        )
        .bind(Uuid::from_u128(campaign.0))
        .bind(name)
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
        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query_as(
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
        .fetch_optional(&mut *transaction)
        .await?;
        tell(&mut transaction, Uuid::from_u128(campaign.0), None).await?;
        transaction.commit().await?;
        row.map(read_run).transpose()
    }

    /// In the order they were made.
    pub async fn runs(&self, campaign: CampaignId) -> Result<Vec<(RunRow, RunFiles)>> {
        type Counted = (
            Uuid,
            Uuid,
            i32,
            Option<String>,
            Option<String>,
            Stored,
            i64,
            i64,
            i64,
        );
        let rows: Vec<Counted> = sqlx::query_as(
            "SELECT r.id, r.campaign_id, r.number, r.name, r.kind, r.created_at,
                 count(f.id) FILTER (WHERE f.reading IN ('waiting', 'reading')),
                 count(f.id) FILTER (WHERE f.reading = 'read'),
                 count(f.id) FILTER (WHERE f.reading IN ('refused', 'failed'))
             FROM runs r
             LEFT JOIN files f ON f.run_id = r.id AND f.state <> 'abandoned' AND NOT f.left_out
             WHERE r.campaign_id = $1 GROUP BY r.id ORDER BY r.number",
        )
        .bind(Uuid::from_u128(campaign.0))
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(
                |(id, campaign, number, name, kind, at, working, read, stopped)| {
                    let run = read_run((id, campaign, number, name, kind, at))?;
                    let files = RunFiles {
                        working,
                        read,
                        stopped,
                    };
                    Ok((run, files))
                },
            )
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
        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query_as(
            "UPDATE runs SET name = $2, kind = $3 WHERE id = $1
             RETURNING id, campaign_id, number, name, kind, created_at",
        )
        .bind(Uuid::from_u128(run.0))
        .bind(name)
        .bind(kind.map(RunKind::as_str))
        .fetch_optional(&mut *transaction)
        .await?;
        let row = row.map(read_run).transpose()?;
        if let Some(run) = &row {
            tell(&mut transaction, Uuid::from_u128(run.campaign.0), None).await?;
        }
        transaction.commit().await?;
        Ok(row)
    }
}
