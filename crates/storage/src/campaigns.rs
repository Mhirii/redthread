use jiff::Timestamp;
use jiff_sqlx::Timestamp as Stored;
use redthread_core::{CampaignId, ProjectId, RunId, RunKind, Slas, UserId};
use sqlx::PgConnection;
use sqlx::types::Json;
use uuid::Uuid;

use crate::analyses::{ask_campaign, baseline_of, lock_campaign};
use crate::live::tell;
use crate::{Result, StorageError, Store};

#[derive(Debug)]
pub struct CampaignRow {
    pub id: CampaignId,
    pub project: ProjectId,
    pub name: String,
    pub slas: Option<Slas>,
    /// Whether a person said that they fit. Until then they count as not set.
    pub slas_confirmed: bool,
    /// The name of the campaign they were copied from.
    pub slas_from: Option<String>,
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

type Campaign = (Uuid, Uuid, String, Option<Json<Slas>>, bool, Option<String>);

/// What [`read_campaign`] takes, also after `RETURNING`.
macro_rules! campaign_columns {
    () => {
        "id, project_id, name, slas, slas_confirmed,
         (SELECT source.name FROM campaigns source WHERE source.id = campaigns.slas_from)"
    };
}

fn read_campaign((id, project, name, slas, slas_confirmed, slas_from): Campaign) -> CampaignRow {
    CampaignRow {
        id: CampaignId(id.as_u128()),
        project: ProjectId(project.as_u128()),
        name,
        slas: slas.map(|slas| slas.0),
        slas_confirmed,
        slas_from,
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

pub(crate) async fn campaign(
    connection: &mut PgConnection,
    campaign: CampaignId,
) -> Result<Option<CampaignRow>> {
    let row = sqlx::query_as(concat!(
        "SELECT ",
        campaign_columns!(),
        " FROM campaigns WHERE id = $1"
    ))
    .bind(Uuid::from_u128(campaign.0))
    .fetch_optional(connection)
    .await?;
    Ok(row.map(read_campaign))
}

/// In the order they were made.
pub(crate) async fn runs(
    connection: &mut PgConnection,
    campaign: CampaignId,
) -> Result<Vec<(RunRow, RunFiles)>> {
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
             AND f.kind <> 'picture'
         WHERE r.campaign_id = $1 GROUP BY r.id ORDER BY r.number",
    )
    .bind(Uuid::from_u128(campaign.0))
    .fetch_all(connection)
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

// None of these checks who is asking. `service` does.
impl Store {
    /// With a copy of the limits of the newest campaign that has confirmed ones. `None` when the
    /// project is gone.
    pub async fn add_campaign(
        &self,
        project: ProjectId,
        name: &str,
        by: UserId,
    ) -> Result<Option<CampaignRow>> {
        let row = sqlx::query_as(concat!(
            "INSERT INTO campaigns
                 (id, workspace_id, project_id, name, created_by, slas, slas_from)
             SELECT $1, p.workspace_id, p.id, $3, $4, last.slas, last.id
             FROM projects p LEFT JOIN LATERAL (
                 SELECT c.id, c.slas FROM campaigns c
                 WHERE c.project_id = p.id AND c.slas_confirmed
                 ORDER BY c.created_at DESC, c.id LIMIT 1
             ) last ON true
             WHERE p.id = $2 RETURNING ",
            campaign_columns!()
        ))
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
        let rows = sqlx::query_as(concat!(
            "SELECT ",
            campaign_columns!(),
            " FROM campaigns WHERE project_id = $1 ORDER BY created_at DESC, id"
        ))
        .bind(Uuid::from_u128(project.0))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(read_campaign).collect())
    }

    pub async fn campaign(&self, id: CampaignId) -> Result<Option<CampaignRow>> {
        let mut connection = self.pool.acquire().await?;
        campaign(&mut connection, id).await
    }

    /// `None` when the campaign is gone.
    pub async fn rename_campaign(
        &self,
        campaign: CampaignId,
        name: &str,
    ) -> Result<Option<CampaignRow>> {
        let row = sqlx::query_as(concat!(
            "UPDATE campaigns SET name = $2 WHERE id = $1 RETURNING ",
            campaign_columns!()
        ))
        .bind(Uuid::from_u128(campaign.0))
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(read_campaign))
    }

    /// Saves limits that a person confirmed, and asks for the analysis of every run again. `None`
    /// when the campaign is gone.
    pub async fn set_slas(&self, campaign: CampaignId, slas: &Slas) -> Result<Option<CampaignRow>> {
        let mut transaction = self.pool.begin().await?;
        let row = sqlx::query_as(concat!(
            "UPDATE campaigns SET slas = $2, slas_confirmed = true WHERE id = $1 RETURNING ",
            campaign_columns!()
        ))
        .bind(Uuid::from_u128(campaign.0))
        .bind(Json(slas))
        .fetch_optional(&mut *transaction)
        .await?;
        ask_campaign(&mut transaction, Uuid::from_u128(campaign.0), None).await?;
        transaction.commit().await?;
        Ok(row.map(read_campaign))
    }

    /// Gives the run the next number of its campaign. Two at once wait for each other on the
    /// campaign's row. `None` when the campaign is gone. It asks for no analysis: a new run has no
    /// figures, and with a baseline before it, it isn't the one that counts.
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
        let mut connection = self.pool.acquire().await?;
        runs(&mut connection, campaign).await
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

    /// Fills in what is empty. False when something else is there already, or another run is the
    /// baseline: then nothing changes. `None` when the run is gone.
    pub async fn fill_run(
        &self,
        run: RunId,
        name: Option<&str>,
        kind: Option<RunKind>,
    ) -> Result<Option<(RunRow, bool)>> {
        let run = Uuid::from_u128(run.0);
        let mut transaction = self.pool.begin().await?;
        let Some(campaign) = lock_campaign(&mut transaction, run).await? else {
            return Ok(None);
        };
        let before = baseline_of(&mut transaction, campaign).await?;
        let found: Option<Row> = sqlx::query_as(
            "SELECT id, campaign_id, number, name, kind, created_at FROM runs WHERE id = $1",
        )
        .bind(run)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(found) = found.map(read_run).transpose()? else {
            return Ok(None);
        };
        let name_fits = found.name.is_none() || name.is_none() || found.name.as_deref() == name;
        let kind_fits = found.kind.is_none() || kind.is_none() || found.kind == kind;
        let is_other = before.is_some_and(|before| before != run);
        if !name_fits || !kind_fits || (kind == Some(RunKind::Baseline) && is_other) {
            return Ok(Some((found, false)));
        }
        let row: Row = sqlx::query_as(
            "UPDATE runs SET name = coalesce(name, $2), kind = coalesce(kind, $3) WHERE id = $1
             RETURNING id, campaign_id, number, name, kind, created_at",
        )
        .bind(run)
        .bind(name)
        .bind(kind.map(RunKind::as_str))
        .fetch_one(&mut *transaction)
        .await?;
        if baseline_of(&mut transaction, campaign).await? != before {
            ask_campaign(&mut transaction, campaign, None).await?;
        }
        tell(&mut transaction, campaign, None).await?;
        transaction.commit().await?;
        Ok(Some((read_run(row)?, true)))
    }

    /// Asks for the analysis of every run of the campaign again when another one is the baseline
    /// now. `None` when the run is gone.
    pub async fn describe_run(
        &self,
        run: RunId,
        name: Option<&str>,
        kind: Option<RunKind>,
    ) -> Result<Option<RunRow>> {
        let run = Uuid::from_u128(run.0);
        let mut transaction = self.pool.begin().await?;
        let Some(campaign) = lock_campaign(&mut transaction, run).await? else {
            return Ok(None);
        };
        let before = baseline_of(&mut transaction, campaign).await?;
        let row: Option<Row> = sqlx::query_as(
            "UPDATE runs SET name = $2, kind = $3 WHERE id = $1
             RETURNING id, campaign_id, number, name, kind, created_at",
        )
        .bind(run)
        .bind(name)
        .bind(kind.map(RunKind::as_str))
        .fetch_optional(&mut *transaction)
        .await?;
        if baseline_of(&mut transaction, campaign).await? != before {
            ask_campaign(&mut transaction, campaign, None).await?;
        }
        let row = row.map(read_run).transpose()?;
        if let Some(run) = &row {
            tell(&mut transaction, Uuid::from_u128(run.campaign.0), None).await?;
        }
        transaction.commit().await?;
        Ok(row)
    }
}
