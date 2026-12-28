//! What people ask of their AI, and who works on it. Two servers can be asked for the same request
//! at once, so its row and the clock of Postgres decide about a claim.

use jiff::SignedDuration;
use redthread_core::{
    AgentRequest, CampaignId, ClaimNumber, Message, NodeId, ProposalId, RequestId, RequestKind,
    RequestStatus, Target, Timestamp, TokenId, UserId,
};
use serde::de::DeserializeOwned;
use sqlx::FromRow;
use uuid::Uuid;

use crate::live::tell;
use crate::{OpenBoard, Result, StorageError, Store, messages};

/// Older steps go.
const MOST_STEPS: i32 = 100;
/// Of those that wait, for an agent that asks for all of them.
const MOST_WAITING: i64 = 100;

#[derive(Clone, Debug)]
pub struct RequestRow {
    pub campaign: CampaignId,
    /// One whose agent fell silent waits again.
    pub request: AgentRequest,
    /// Empty while it waits.
    pub started: Option<Timestamp>,
    /// What the AI did, and last what it does now.
    pub steps: Vec<String>,
    /// What it found, or why it failed.
    pub result: Option<String>,
}

/// A claim, whether it still counts or not.
#[derive(Clone, Copy, Debug)]
pub struct ClaimRow {
    pub campaign: CampaignId,
    pub card: Option<NodeId>,
    pub status: RequestStatus,
    /// False once someone else has claimed the request.
    pub is_newest: bool,
}

#[derive(FromRow)]
struct Row {
    id: Uuid,
    campaign_id: Uuid,
    requested_by: Uuid,
    kind: String,
    node_id: Option<Uuid>,
    prompt: String,
    status: String,
    created_at: jiff_sqlx::Timestamp,
    started_at: Option<jiff_sqlx::Timestamp>,
    steps: Vec<String>,
    result: Option<String>,
    is_silent: bool,
}

/// `$1` is how long an agent can be silent.
macro_rules! select {
    ($which:literal) => {
        concat!(
            "SELECT id, campaign_id, requested_by, kind, node_id, prompt, status, created_at,
                 started_at, steps, result,
                 status = 'claimed' AND heard_at < now() - make_interval(secs => $1) AS is_silent
             FROM agent_requests WHERE ",
            $which
        )
    };
}

fn damaged() -> StorageError {
    // Never with the reason, which can quote it.
    StorageError::Unavailable("a stored request can't be read".to_owned())
}

fn read<T: DeserializeOwned>(word: String) -> Result<T> {
    serde_json::from_value(serde_json::Value::String(word)).map_err(|_| damaged())
}

fn stored(kind: RequestKind) -> &'static str {
    match kind {
        RequestKind::Ask => "ask",
        RequestKind::Reverify => "reverify",
        RequestKind::Reconcile => "reconcile",
    }
}

fn time(at: jiff_sqlx::Timestamp) -> Timestamp {
    Timestamp::from_millis(at.to_jiff().as_millisecond())
}

fn card(id: Option<Uuid>) -> Option<NodeId> {
    id.map(|id| NodeId(id.as_u128()))
}

impl TryFrom<Row> for RequestRow {
    type Error = StorageError;

    fn try_from(row: Row) -> Result<Self> {
        let status = if row.is_silent {
            RequestStatus::Queued
        } else {
            read(row.status)?
        };
        let waits = status == RequestStatus::Queued;
        Ok(Self {
            campaign: CampaignId(row.campaign_id.as_u128()),
            request: AgentRequest {
                id: RequestId(row.id.as_u128()),
                kind: read(row.kind)?,
                target: card(row.node_id).map(Target::Node),
                prompt: row.prompt,
                requested_by: UserId(row.requested_by.as_u128()),
                status,
                at: time(row.created_at),
            },
            started: row.started_at.filter(|_| !waits).map(time),
            steps: if waits { Vec::new() } else { row.steps },
            result: row.result,
        })
    }
}

fn read_all(rows: Vec<Row>) -> Result<Vec<RequestRow>> {
    rows.into_iter().map(RequestRow::try_from).collect()
}

// Each of these takes the person, because a request is nobody else's. Whether they may still see
// the campaign, `service` checks.
impl Store {
    /// Puts a request in line, with what is said about its card, once. False when the ID belongs to
    /// something else. Asking for the same recheck while one is open adds nothing.
    pub async fn add_request(
        &self,
        campaign: CampaignId,
        user: UserId,
        (id, kind, card): (RequestId, RequestKind, NodeId),
        prompt: &str,
        said: Option<&Message>,
    ) -> Result<bool> {
        let mut transaction = self.pool.begin().await?;
        let added = sqlx::query(
            "INSERT INTO agent_requests
                 (id, campaign_id, workspace_id, requested_by, kind, node_id, prompt)
             SELECT $1, id, workspace_id, $3, $4, $5, $6 FROM campaigns WHERE id = $2
             ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::from_u128(id.0))
        .bind(Uuid::from_u128(campaign.0))
        .bind(Uuid::from_u128(user.0))
        .bind(stored(kind))
        .bind(Uuid::from_u128(card.0))
        .bind(prompt)
        .execute(&mut *transaction)
        .await?;
        if added.rows_affected() == 1 {
            if let Some(said) = said
                && !messages::insert(&mut transaction, campaign, card, user, said).await?
            {
                return Ok(false);
            }
            tell(&mut transaction, Uuid::from_u128(campaign.0), None).await?;
            transaction.commit().await?;
            return Ok(true);
        }
        let same = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM agent_requests
                 WHERE campaign_id = $2 AND requested_by = $3 AND kind = $4 AND node_id = $5
                     AND (id = $1 AND prompt = $6
                          OR kind = 'reverify' AND status IN ('queued', 'claimed')))",
        )
        .bind(Uuid::from_u128(id.0))
        .bind(Uuid::from_u128(campaign.0))
        .bind(Uuid::from_u128(user.0))
        .bind(stored(kind))
        .bind(Uuid::from_u128(card.0))
        .bind(prompt)
        .fetch_one(&mut *transaction)
        .await?;
        Ok(same)
    }

    /// What this person asked in a campaign, the newest first: all that is open, and this many that
    /// are finished. Never a stopped one.
    pub async fn requests_in(
        &self,
        campaign: CampaignId,
        user: UserId,
        silence: SignedDuration,
        finished: i64,
    ) -> Result<Vec<RequestRow>> {
        let rows = sqlx::query_as(select!(
            "campaign_id = $2 AND requested_by = $3 AND (status IN ('queued', 'claimed')
                 OR id IN (SELECT id FROM agent_requests
                     WHERE campaign_id = $2 AND requested_by = $3 AND status IN ('done', 'failed')
                     ORDER BY number DESC LIMIT $4))
             ORDER BY number DESC"
        ))
        .bind(silence.as_secs_f64())
        .bind(Uuid::from_u128(campaign.0))
        .bind(Uuid::from_u128(user.0))
        .bind(finished)
        .fetch_all(&self.pool)
        .await?;
        read_all(rows)
    }

    /// What is open for this person in all campaigns, from the oldest.
    pub async fn open_requests(
        &self,
        user: UserId,
        silence: SignedDuration,
    ) -> Result<Vec<RequestRow>> {
        let rows = sqlx::query_as(select!(
            "requested_by = $2 AND status IN ('queued', 'claimed') ORDER BY number LIMIT $3"
        ))
        .bind(silence.as_secs_f64())
        .bind(Uuid::from_u128(user.0))
        .bind(MOST_WAITING)
        .fetch_all(&self.pool)
        .await?;
        read_all(rows)
    }

    pub async fn request(
        &self,
        user: UserId,
        request: RequestId,
        silence: SignedDuration,
    ) -> Result<Option<RequestRow>> {
        let row: Option<Row> = sqlx::query_as(select!("requested_by = $2 AND id = $3"))
            .bind(silence.as_secs_f64())
            .bind(Uuid::from_u128(user.0))
            .bind(Uuid::from_u128(request.0))
            .fetch_optional(&self.pool)
            .await?;
        row.map(RequestRow::try_from).transpose()
    }

    /// A number that is another one after everything this person could see of their requests. A
    /// maximum could miss one that is saved later than it started.
    pub async fn work_version(&self, campaign: CampaignId, user: UserId) -> Result<i64> {
        let version = sqlx::query_scalar(
            "SELECT (SELECT coalesce(sum(version), 0) FROM agent_requests
                     WHERE campaign_id = $1 AND requested_by = $2)::bigint
                 + (SELECT coalesce(sum(a.version), 0) FROM analyses a
                     JOIN runs ON runs.id = a.run_id
                     WHERE runs.campaign_id = $1 AND a.state = 'read')::bigint
                 + (SELECT coalesce(sum(b.version), 0) FROM board_runs b
                     JOIN runs ON runs.id = b.run_id WHERE runs.campaign_id = $1)::bigint
                 + (SELECT count(*) FROM reconciles WHERE campaign_id = $1)",
        )
        .bind(Uuid::from_u128(campaign.0))
        .bind(Uuid::from_u128(user.0))
        .fetch_one(&self.pool)
        .await?;
        Ok(version)
    }

    /// Whether an AI called for this person within this time, with a token that can take requests.
    pub async fn has_active_token(&self, user: UserId, within: SignedDuration) -> Result<bool> {
        let found = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM mcp_tokens
                 WHERE user_id = $1 AND revoked_at IS NULL AND NOT public_only
                     AND last_used_at > now() - make_interval(secs => $2))",
        )
        .bind(Uuid::from_u128(user.0))
        .bind(within.as_secs_f64())
        .fetch_one(&self.pool)
        .await?;
        Ok(found)
    }

    /// Nothing when it is finished, stopped, or in the hands of someone who isn't silent. Of two at
    /// once, the second waits for the row, and then finds it taken.
    pub async fn claim_request(
        &self,
        user: UserId,
        token: TokenId,
        request: RequestId,
        silence: SignedDuration,
    ) -> Result<Option<ClaimNumber>> {
        let mut transaction = self.pool.begin().await?;
        let claimed: Option<(i64, Uuid)> = sqlx::query_as(
            "UPDATE agent_requests SET status = 'claimed', steps = '{}', started_at = now(),
                 heard_at = now(), claim = nextval('request_claim_numbers'), version = version + 1
             WHERE id = $1 AND requested_by = $2 AND (status = 'queued'
                 OR status = 'claimed' AND heard_at < now() - make_interval(secs => $3))
             RETURNING claim, campaign_id",
        )
        .bind(Uuid::from_u128(request.0))
        .bind(Uuid::from_u128(user.0))
        .bind(silence.as_secs_f64())
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((number, campaign)) = claimed else {
            return Ok(None);
        };
        sqlx::query(
            "INSERT INTO request_claims (number, request_id, token_id) VALUES ($1, $2, $3)",
        )
        .bind(number)
        .bind(Uuid::from_u128(request.0))
        .bind(Uuid::from_u128(token.0))
        .execute(&mut *transaction)
        .await?;
        tell(&mut transaction, campaign, None).await?;
        transaction.commit().await?;
        Ok(Some(ClaimNumber(number)))
    }

    /// Only for the token that claimed it.
    pub async fn claim(
        &self,
        user: UserId,
        (claim, token): (ClaimNumber, TokenId),
    ) -> Result<Option<ClaimRow>> {
        let row: Option<(Uuid, Option<Uuid>, String, bool)> = sqlx::query_as(
            "SELECT r.campaign_id, r.node_id, r.status, coalesce(r.claim = c.number, false)
             FROM request_claims c JOIN agent_requests r ON r.id = c.request_id
             WHERE c.number = $1 AND c.token_id = $2 AND r.requested_by = $3",
        )
        .bind(claim.0)
        .bind(Uuid::from_u128(token.0))
        .bind(Uuid::from_u128(user.0))
        .fetch_optional(&self.pool)
        .await?;
        row.map(|(campaign, node, status, is_newest)| {
            Ok(ClaimRow {
                campaign: CampaignId(campaign.as_u128()),
                card: card(node),
                status: read(status)?,
                is_newest,
            })
        })
        .transpose()
    }

    /// False when the claim doesn't count any more, as for the next two.
    pub async fn hear_from(&self, claim: ClaimNumber) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE agent_requests SET heard_at = now() WHERE claim = $1 AND status = 'claimed'",
        )
        .bind(claim.0)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    pub async fn add_step(&self, claim: ClaimNumber, step: &str) -> Result<bool> {
        let mut transaction = self.pool.begin().await?;
        let campaign: Option<Uuid> = sqlx::query_scalar(
            "UPDATE agent_requests SET heard_at = now(), version = version + 1,
                 steps = (steps || $2::text)[greatest(cardinality(steps) + 2 - $3, 1):]
             WHERE claim = $1 AND status = 'claimed' RETURNING campaign_id",
        )
        .bind(claim.0)
        .bind(step)
        .bind(MOST_STEPS)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(campaign) = campaign else {
            return Ok(false);
        };
        tell(&mut transaction, campaign, None).await?;
        transaction.commit().await?;
        Ok(true)
    }

    /// Ends a request, together with what is said about its card.
    pub async fn finish_request(
        &self,
        user: UserId,
        claim: ClaimNumber,
        failed: bool,
        result: &str,
        said: Option<(NodeId, &Message)>,
    ) -> Result<bool> {
        let mut transaction = self.pool.begin().await?;
        let campaign: Option<Uuid> = sqlx::query_scalar(
            "UPDATE agent_requests SET heard_at = now(), version = version + 1, result = $2,
                 status = CASE WHEN $3 THEN 'failed' ELSE 'done' END
             WHERE claim = $1 AND status = 'claimed' RETURNING campaign_id",
        )
        .bind(claim.0)
        .bind(result)
        .bind(failed)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(campaign) = campaign else {
            return Ok(false);
        };
        if let Some((card, message)) = said {
            let campaign = CampaignId(campaign.as_u128());
            messages::insert(&mut transaction, campaign, card, user, message).await?;
        }
        tell(&mut transaction, campaign, None).await?;
        transaction.commit().await?;
        Ok(true)
    }

    /// Ends one that is open, and leaves a finished one. False when this person has no such request
    /// in this campaign.
    pub async fn stop_request(
        &self,
        campaign: CampaignId,
        user: UserId,
        request: RequestId,
    ) -> Result<bool> {
        let mut transaction = self.pool.begin().await?;
        let stopped = sqlx::query(
            "UPDATE agent_requests SET status = 'stopped', version = version + 1
             WHERE id = $1 AND requested_by = $2 AND campaign_id = $3
                 AND status IN ('queued', 'claimed')",
        )
        .bind(Uuid::from_u128(request.0))
        .bind(Uuid::from_u128(user.0))
        .bind(Uuid::from_u128(campaign.0))
        .execute(&mut *transaction)
        .await?;
        if stopped.rows_affected() == 1 {
            tell(&mut transaction, Uuid::from_u128(campaign.0), None).await?;
            transaction.commit().await?;
            return Ok(true);
        }
        let known = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM agent_requests
                 WHERE id = $1 AND requested_by = $2 AND campaign_id = $3)",
        )
        .bind(Uuid::from_u128(request.0))
        .bind(Uuid::from_u128(user.0))
        .bind(Uuid::from_u128(campaign.0))
        .fetch_one(&mut *transaction)
        .await?;
        Ok(known)
    }
}

impl OpenBoard {
    /// Notes that these suggestions were made for a request, in the same step that saves them. False
    /// when the claim doesn't count any more, and then nothing may be saved.
    pub async fn suggest_for(
        &mut self,
        claim: ClaimNumber,
        suggestions: &[ProposalId],
    ) -> Result<bool> {
        let suggestions: Vec<_> = suggestions.iter().map(|id| Uuid::from_u128(id.0)).collect();
        let done = sqlx::query(
            "UPDATE agent_requests SET heard_at = now(), proposals = proposals || $2
             WHERE claim = $1 AND status = 'claimed'",
        )
        .bind(claim.0)
        .bind(suggestions)
        .execute(&mut *self.transaction)
        .await?;
        Ok(done.rows_affected() == 1)
    }
}
