//! What people ask of their AI. A request belongs to the person who asked: nobody else can read,
//! claim or stop it, not even an admin.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use jiff::SignedDuration;
use redthread_core::{
    CampaignId, ClaimNumber, Message, MessageId, NodeId, Op, OpError, RequestId, RequestKind,
    RequestStatus, Role, RunId, Target, Timestamp, check_author, check_message, check_step,
};
use redthread_storage::{ClaimRow, OpenBoard, RequestRow};
use uuid::Uuid;

use crate::board::now;
use crate::reconciling::{Reconciled, answer};
use crate::{AuthContext, Result, Service, ServiceError};

/// After this long without a call, another agent can take over.
pub(crate) const SILENCE: SignedDuration = SignedDuration::from_mins(10);
/// An AI counts as connected for this long after its last call.
const CONNECTED: SignedDuration = SignedDuration::from_mins(5);
/// One that waits for requests calls again at least this often.
const LISTENING: SignedDuration = SignedDuration::from_mins(1);
/// While an agent waits for a request.
const BETWEEN_LOOKS: Duration = Duration::from_secs(1);
/// Older ones are in the discussion of their card.
const MOST_FINISHED: i64 = 20;

/// Why the claim of an AI agent is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClaimError {
    /// None of this token.
    #[error("there is no such claim")]
    Unknown,
    #[error("the claim is for a request about another campaign")]
    OtherCampaign,
    #[error("the request was stopped by the person who asked")]
    Stopped,
    #[error("the request is finished")]
    Finished,
    #[error("another agent took over the request")]
    TakenOver,
    #[error("another agent works on the request")]
    Busy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Failed,
}

/// What a person's AI does in one campaign.
#[derive(Debug)]
pub struct Work {
    pub connected: bool,
    /// An agent called so recently that it takes what is asked now.
    pub listening: bool,
    /// When an agent last called.
    pub last_call: Option<Timestamp>,
    /// The newest first.
    pub requests: Vec<RequestRow>,
    /// The runs with a result that the board doesn't have yet.
    pub news: Vec<RunId>,
    /// What the last Reconcile of the campaign brought, as far as this person sees it.
    pub reconciled: Option<Reconciled>,
    /// When this was so.
    pub at: Timestamp,
}

fn message(context: &AuthContext, id: u128, card: NodeId, body: &str) -> Message {
    Message {
        id: MessageId(id),
        target: Target::Node(card),
        actor: context.actor(),
        at: now(),
        body: body.to_owned(),
    }
}

fn check_claim(found: &ClaimRow) -> Result<(), ClaimError> {
    match found.status {
        // First, because it is so for whoever holds it.
        RequestStatus::Stopped => Err(ClaimError::Stopped),
        _ if !found.is_newest => Err(ClaimError::TakenOver),
        RequestStatus::Done | RequestStatus::Failed => Err(ClaimError::Finished),
        RequestStatus::Queued | RequestStatus::Claimed => Ok(()),
    }
}

impl Service {
    /// What this person asked of their AI in a campaign, and how far it is.
    pub async fn work(&self, context: &AuthContext, campaign: CampaignId) -> Result<Work> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let user = context.user();
        let requests = self
            .store
            .requests_in(campaign, user, SILENCE, MOST_FINISHED);
        let reconciled = match self.store.newest_reconcile(campaign).await? {
            Some(row) => Some(answer(&self.store.board(campaign).await?, user, row)),
            None => None,
        };
        let last_call = self.store.last_call(user).await?;
        let at = now();
        let within = |time: SignedDuration| {
            let since = last_call.map(|call| at.as_millis() - call.as_millis());
            since.is_some_and(|since| since < time.as_secs() * 1000)
        };
        Ok(Work {
            requests: requests.await?,
            news: self.store.runs_with_news(campaign).await?,
            reconciled,
            connected: within(CONNECTED),
            listening: within(LISTENING),
            last_call,
            at,
        })
    }

    /// Puts a question or a recheck in line. A question is also said about its card. The same ID a
    /// second time asks once.
    pub async fn ask(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        (id, kind, card): (RequestId, RequestKind, NodeId),
        prompt: &str,
    ) -> Result<Work> {
        context.session()?;
        self.require_card(context, campaign, card).await?;
        let said = match kind {
            RequestKind::Ask => {
                check_message(prompt)?;
                Some(message(context, id.0, card, prompt))
            }
            RequestKind::Reverify if prompt.is_empty() => None,
            // Reconcile isn't something about one card.
            RequestKind::Reverify | RequestKind::Reconcile => {
                return Err(OpError::NotAllowed.into());
            }
        };
        let user = context.user();
        let asked = self
            .store
            .add_request(campaign, user, (id, kind, card), prompt, said.as_ref());
        if !asked.await? {
            return Err(OpError::IdInUse.into());
        }
        tracing::info!(%user, %campaign, %card, request = %id, ?kind, "the AI was asked");
        self.work(context, campaign).await
    }

    /// Ends a request. The next call of an agent that works on it is refused.
    pub async fn stop_request(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        request: RequestId,
    ) -> Result<Work> {
        context.session()?;
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let user = context.user();
        if !self.store.stop_request(campaign, user, request).await? {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(%user, %campaign, %request, "a request was stopped");
        self.work(context, campaign).await
    }

    /// What is open for the agent's person, in every campaign where they can still edit.
    pub async fn open_requests(&self, context: &AuthContext) -> Result<Vec<RequestRow>> {
        let mut requests = self.store.open_requests(context.user(), SILENCE).await?;
        let mut open = BTreeMap::new();
        for row in &requests {
            if open.contains_key(&row.campaign) {
                continue;
            }
            let role = self.require_campaign_role(context, row.campaign, Role::Edit);
            let may = match role.await {
                Ok(_) => true,
                Err(ServiceError::NotFound | ServiceError::Forbidden) => false,
                Err(error) => return Err(error),
            };
            open.insert(row.campaign, may);
        }
        requests.retain(|row| open.get(&row.campaign) == Some(&true));
        Ok(requests)
    }

    /// What nobody works on yet, as soon as there is something, or nothing after this time. It looks
    /// again and again, so it works on every server, and remembers nothing.
    pub async fn wait_for_requests(
        &self,
        context: &AuthContext,
        longest: Duration,
    ) -> Result<Vec<RequestRow>> {
        let started = Instant::now();
        loop {
            let mut open = self.open_requests(context).await?;
            open.retain(|it| it.request.status == RequestStatus::Queued);
            let left = longest.saturating_sub(started.elapsed());
            if !open.is_empty() || left.is_zero() {
                return Ok(open);
            }
            tokio::time::sleep(BETWEEN_LOOKS.min(left)).await;
        }
    }

    /// Gives a request to this agent alone, until it is finished, stopped, or silent for too long.
    pub async fn claim_request(
        &self,
        context: &AuthContext,
        request: RequestId,
    ) -> Result<(ClaimNumber, RequestRow)> {
        // A person has no agent to work with.
        let token = context.token().ok_or(ServiceError::Forbidden)?;
        let user = context.user();
        let found = self.store.request(user, request, SILENCE).await?;
        let found = found.ok_or(ServiceError::NotFound)?;
        self.require_campaign_role(context, found.campaign, Role::Edit)
            .await?;
        let claim = self
            .store
            .claim_request(user, token, request, SILENCE)
            .await?;
        if let Some(claim) = claim {
            tracing::info!(%user, %token, %request, claim = claim.0, "a request was claimed");
            return Ok((claim, found));
        }
        let now = self.store.request(user, request, SILENCE).await?;
        let status = now.ok_or(ServiceError::NotFound)?.request.status;
        Err(match status {
            RequestStatus::Stopped => ClaimError::Stopped,
            RequestStatus::Done | RequestStatus::Failed => ClaimError::Finished,
            RequestStatus::Queued | RequestStatus::Claimed => ClaimError::Busy,
        }
        .into())
    }

    /// Says what the agent does now, for the request that it claimed.
    pub async fn add_step(&self, context: &AuthContext, step: &str) -> Result<()> {
        let (claim, _) = self.held(context).await?;
        check_step(step)?;
        if self.store.add_step(claim, step).await? {
            Ok(())
        } else {
            Err(self.why_refused(context).await)
        }
    }

    /// Ends the request that the agent claimed. What it found is said about the card, if its person
    /// still sees that. Answers whether it was.
    pub async fn complete_request(
        &self,
        context: &AuthContext,
        outcome: Outcome,
        result: &str,
    ) -> Result<bool> {
        let (claim, found) = self.held(context).await?;
        check_message(result)?;
        check_author(&context.actor())?;
        let card = match found.card.filter(|_| outcome == Outcome::Done) {
            Some(card) => match self.require_card(context, found.campaign, card).await {
                Ok(()) => Some(card),
                Err(ServiceError::Board(OpError::NotFound)) => None,
                Err(error) => return Err(error),
            },
            None => None,
        };
        let said = card.map(|card| {
            let id = Uuid::new_v4().as_u128();
            (card, message(context, id, card, result))
        });
        let user = context.user();
        let failed = outcome == Outcome::Failed;
        let said_of = said.as_ref().map(|(card, message)| (*card, message));
        let done = self
            .store
            .finish_request(user, claim, failed, result, said_of);
        if !done.await? {
            return Err(self.why_refused(context).await);
        }
        tracing::info!(%user, claim = claim.0, ?outcome, "a request is finished");
        Ok(card.is_some())
    }

    /// The claim that came with this call, if it still counts.
    async fn held(&self, context: &AuthContext) -> Result<(ClaimNumber, ClaimRow)> {
        let claim = context.claim().ok_or(ClaimError::Unknown)?;
        let found = self.store.claim(context.user(), claim).await?;
        let found = found.ok_or(ClaimError::Unknown)?;
        self.require_campaign_role(context, found.campaign, Role::Edit)
            .await?;
        check_claim(&found)?;
        Ok((claim.0, found))
    }

    /// For a claim that ended between two looks at it.
    async fn why_refused(&self, context: &AuthContext) -> ServiceError {
        match self.held(context).await {
            Err(error) => error,
            Ok(_) => ClaimError::TakenOver.into(),
        }
    }

    /// Refuses a call whose claim doesn't count any more, and otherwise keeps the claim alive. A
    /// call without one goes on.
    pub(crate) async fn keep_claim(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<()> {
        if context.claim().is_none() {
            return Ok(());
        }
        let (claim, found) = self.held(context).await?;
        if found.campaign != campaign {
            return Err(ClaimError::OtherCampaign.into());
        }
        if self.store.hear_from(claim).await? {
            Ok(())
        } else {
            Err(self.why_refused(context).await)
        }
    }

    /// Lets a request know its suggestions. It is saved with the board, or not at all, so a Stop
    /// that comes meanwhile still counts.
    pub(crate) async fn note_suggestions(
        &self,
        context: &AuthContext,
        open: &mut OpenBoard,
        ops: &[Op],
    ) -> Result<()> {
        let Some((claim, _)) = context.claim() else {
            return Ok(());
        };
        let suggestions = ops.iter().filter_map(|op| match op {
            Op::Propose { id, .. } => Some(*id),
            _ => None,
        });
        let suggestions: Vec<_> = suggestions.collect();
        if open.suggest_for(claim, &suggestions).await? {
            Ok(())
        } else {
            Err(self.why_refused(context).await)
        }
    }
}
