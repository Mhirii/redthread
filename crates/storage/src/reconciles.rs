//! What each Reconcile brought to the board. Read and written with the board, so that two servers
//! never bring the same result twice.

use std::collections::BTreeMap;

use redthread_core::{BatchId, CampaignId, ProposalId, ReconcileFact, RequestId, RunId, UserId};
use sqlx::types::Json;
use uuid::Uuid;

use crate::live::tell;
use crate::{OpenBoard, Result, Store};

/// A run whose files aren't read or analyzed yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnfinishedRun {
    pub run: RunId,
    /// The names of those that are read, or of all that are analyzed.
    pub files: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ReconcileRow {
    pub id: BatchId,
    pub by: UserId,
    pub proposals: Vec<ProposalId>,
    pub facts: Vec<ReconcileFact>,
    pub request: Option<RequestId>,
    pub is_request_stopped: bool,
}

#[derive(Debug)]
pub struct NewReconcile<'a> {
    pub id: BatchId,
    pub by: UserId,
    pub has_changes: bool,
    pub proposals: &'a [ProposalId],
    pub facts: &'a [ReconcileFact],
    pub request: RequestId,
}

type Row = (
    Uuid,
    Uuid,
    Vec<Uuid>,
    Json<Vec<ReconcileFact>>,
    Option<Uuid>,
    bool,
);

/// Of the campaign `$1`.
macro_rules! select {
    ($which:literal) => {
        concat!(
            "SELECT c.id, c.started_by, c.proposals, c.facts, c.request_id,
                 coalesce(r.status = 'stopped', false)
             FROM reconciles c LEFT JOIN agent_requests r ON r.id = c.request_id
             WHERE c.campaign_id = $1 AND ",
            $which
        )
    };
}

fn read((id, by, proposals, facts, request, is_request_stopped): Row) -> ReconcileRow {
    let proposals = proposals.into_iter();
    ReconcileRow {
        id: BatchId(id.as_u128()),
        by: UserId(by.as_u128()),
        proposals: proposals.map(|id| ProposalId(id.as_u128())).collect(),
        facts: facts.0,
        request: request.map(|id| RequestId(id.as_u128())),
        is_request_stopped,
    }
}

impl OpenBoard {
    /// The runs of this campaign that will have a newer result soon. One that waits for a person to
    /// choose its main script isn't among them, because that can take forever.
    pub async fn unfinished_runs(&mut self) -> Result<Vec<UnfinishedRun>> {
        let rows: Vec<(Uuid, Vec<String>)> = sqlx::query_as(
            "WITH counted AS (
                 SELECT f.run_id, f.name, f.created_at, f.id,
                     f.reading IN ('waiting', 'reading') AS is_read
                 FROM files f JOIN runs r ON r.id = f.run_id
                 WHERE r.campaign_id = $1 AND f.state = 'uploaded' AND NOT f.left_out
             )
             SELECT runs.id, coalesce(
                 (SELECT array_agg(name ORDER BY created_at, id) FROM counted
                     WHERE run_id = runs.id AND is_read),
                 (SELECT array_agg(name ORDER BY created_at, id) FROM counted
                     WHERE run_id = runs.id),
                 '{}')
             FROM runs
             LEFT JOIN script_results s ON s.run_id = runs.id
             LEFT JOIN analyses a ON a.run_id = runs.id
             WHERE runs.campaign_id = $1 AND (
                 EXISTS (SELECT FROM counted WHERE run_id = runs.id AND is_read)
                 OR s.state IN ('waiting', 'reading')
                 OR a.state IN ('waiting', 'reading') AND NOT coalesce(
                     s.state = 'refused' AND s.refusal->>'code' = 'choose_main', false))
             ORDER BY runs.number",
        )
        .bind(self.campaign)
        .fetch_all(&mut *self.transaction)
        .await?;
        let rows = rows.into_iter().map(|(run, files)| UnfinishedRun {
            run: RunId(run.as_u128()),
            files,
        });
        Ok(rows.collect())
    }

    /// The version of the result that the board has, for each run that ever had one.
    pub async fn board_runs(&mut self) -> Result<BTreeMap<RunId, i32>> {
        let rows: Vec<(Uuid, i32)> = sqlx::query_as(
            "SELECT b.run_id, b.version FROM board_runs b JOIN runs ON runs.id = b.run_id
             WHERE runs.campaign_id = $1",
        )
        .bind(self.campaign)
        .fetch_all(&mut *self.transaction)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(|(run, version)| (RunId(run.as_u128()), version))
            .collect())
    }

    pub async fn reconcile(&mut self, id: BatchId) -> Result<Option<ReconcileRow>> {
        let row: Option<Row> = sqlx::query_as(select!("c.id = $2"))
            .bind(self.campaign)
            .bind(Uuid::from_u128(id.0))
            .fetch_optional(&mut *self.transaction)
            .await?;
        Ok(row.map(read))
    }

    /// The newest one that this person started.
    pub async fn last_reconcile(&mut self, user: UserId) -> Result<Option<ReconcileRow>> {
        let row: Option<Row> =
            sqlx::query_as(select!("c.started_by = $2 ORDER BY c.number DESC LIMIT 1"))
                .bind(self.campaign)
                .bind(Uuid::from_u128(user.0))
                .fetch_optional(&mut *self.transaction)
                .await?;
        Ok(row.map(read))
    }

    /// Puts one request for the whole board in line, and answers with its ID. One of the same
    /// person that nobody took yet is enough.
    pub async fn ask_to_reconcile(&mut self, user: UserId, new: RequestId) -> Result<RequestId> {
        // Locked, so that no agent takes it before the facts are there.
        let waits: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM agent_requests
             WHERE campaign_id = $1 AND requested_by = $2 AND kind = 'reconcile'
                 AND status = 'queued'
             ORDER BY number LIMIT 1 FOR UPDATE",
        )
        .bind(self.campaign)
        .bind(Uuid::from_u128(user.0))
        .fetch_optional(&mut *self.transaction)
        .await?;
        if let Some(waits) = waits {
            return Ok(RequestId(waits.as_u128()));
        }
        sqlx::query(
            "INSERT INTO agent_requests (id, campaign_id, workspace_id, requested_by, kind, prompt)
             VALUES ($1, $2, $3, $4, 'reconcile', '')",
        )
        .bind(Uuid::from_u128(new.0))
        .bind(self.campaign)
        .bind(self.workspace)
        .bind(Uuid::from_u128(user.0))
        .execute(&mut *self.transaction)
        .await?;
        Ok(new)
    }

    /// False when the ID belongs to another one.
    pub async fn add_reconcile(&mut self, new: &NewReconcile<'_>) -> Result<bool> {
        let proposals = new.proposals.iter().map(|id| Uuid::from_u128(id.0));
        let added = sqlx::query(
            "INSERT INTO reconciles (id, campaign_id, workspace_id, started_by, has_changes,
                 proposals, facts, request_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::from_u128(new.id.0))
        .bind(self.campaign)
        .bind(self.workspace)
        .bind(Uuid::from_u128(new.by.0))
        .bind(new.has_changes)
        .bind(proposals.collect::<Vec<_>>())
        .bind(Json(new.facts))
        .bind(Uuid::from_u128(new.request.0))
        .execute(&mut *self.transaction)
        .await?;
        Ok(added.rows_affected() > 0)
    }

    /// Notes which result of each of these runs the board has now, by its version.
    pub async fn set_board_runs(&mut self, runs: &[(RunId, i32)]) -> Result<()> {
        for (run, version) in runs {
            sqlx::query(
                "INSERT INTO board_runs (run_id, workspace_id, version) VALUES ($1, $2, $3)
                 ON CONFLICT (run_id) DO UPDATE SET version = $3",
            )
            .bind(Uuid::from_u128(run.0))
            .bind(self.workspace)
            .bind(version)
            .execute(&mut *self.transaction)
            .await?;
        }
        Ok(())
    }

    /// For one whose request was stopped.
    pub async fn ask_again(&mut self, reconcile: BatchId, request: RequestId) -> Result<()> {
        sqlx::query("UPDATE reconciles SET request_id = $2 WHERE id = $1")
            .bind(Uuid::from_u128(reconcile.0))
            .bind(Uuid::from_u128(request.0))
            .execute(&mut *self.transaction)
            .await?;
        Ok(())
    }

    /// Stores what was done beside the board, and lets the next change in.
    pub async fn save_beside(mut self) -> Result<()> {
        tell(&mut self.transaction, self.campaign, None).await?;
        self.transaction.commit().await?;
        Ok(())
    }
}

impl Store {
    /// The runs whose newest result isn't on the board yet.
    pub async fn runs_with_news(&self, campaign: CampaignId) -> Result<Vec<RunId>> {
        let runs: Vec<Uuid> = sqlx::query_scalar(
            "SELECT runs.id FROM runs JOIN analyses a ON a.run_id = runs.id
             LEFT JOIN board_runs b ON b.run_id = runs.id
             WHERE runs.campaign_id = $1 AND a.state = 'read' AND a.object_key IS NOT NULL
                 AND a.version IS DISTINCT FROM b.version
             ORDER BY runs.number",
        )
        .bind(Uuid::from_u128(campaign.0))
        .fetch_all(&self.pool)
        .await?;
        Ok(runs.into_iter().map(|id| RunId(id.as_u128())).collect())
    }

    /// The newest of a campaign, whoever started it.
    pub async fn newest_reconcile(&self, campaign: CampaignId) -> Result<Option<ReconcileRow>> {
        let row: Option<Row> = sqlx::query_as(select!("true ORDER BY c.number DESC LIMIT 1"))
            .bind(Uuid::from_u128(campaign.0))
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(read))
    }

    /// What the results behind a request showed, from the oldest. Whose request it is, `service`
    /// checks.
    pub async fn reconciled_facts(&self, request: RequestId) -> Result<Vec<ReconcileFact>> {
        let facts: Vec<Json<Vec<ReconcileFact>>> = sqlx::query_scalar(
            "SELECT facts FROM reconciles WHERE request_id = $1 ORDER BY number",
        )
        .bind(Uuid::from_u128(request.0))
        .fetch_all(&self.pool)
        .await?;
        Ok(facts.into_iter().flat_map(|facts| facts.0).collect())
    }
}
