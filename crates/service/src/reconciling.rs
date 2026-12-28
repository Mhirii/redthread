//! Reconcile: brings new results to the board, suggests what follows from them, and asks the AI of
//! the person who started it to look at the rest. The button and the tool both end here.

use redthread_core::{
    Actor, Batch, BatchId, Board, CampaignId, IncidentWords, Newness, Op, OpError, ProposalId,
    ProposalStatus, ReconcileFact, RequestId, RequestKind, Results, Role, RunId, UserId, Viewer,
    facts_for, is_stale, reconcile, visible_to,
};
use redthread_storage::{NewReconcile, OpenBoard, ReconcileRow, StoredResult};
use uuid::Uuid;

use crate::board::now;
use crate::requests::SILENCE;
use crate::{AuthContext, Result, Service, ServiceError};

const ALGORITHM: &str = "reconcile";
const VERSION: &str = "1";

/// How often the results are read again when newer ones come in meanwhile.
const TRIES: usize = 3;

/// What a Reconcile brought, as far as the person who started it sees it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reconciled {
    /// False when the board had everything already, and nothing was written.
    pub is_new: bool,
    /// A card or a suggestion that it brought isn't on the board any more, so it can be brought
    /// again.
    pub is_undone: bool,
    pub facts: Vec<ReconcileFact>,
    pub proposals: Vec<ProposalId>,
    /// What the AI was asked. It waits until one takes it.
    pub request: Option<RequestId>,
}

/// What an AI needs to know for a request to reconcile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhatChanged {
    pub facts: Vec<ReconcileFact>,
    /// The AI's own suggestions that wait and don't fit the board any more.
    pub out_of_date: Vec<ProposalId>,
}

/// What a finished one answers, without what its person can't see any more.
pub(crate) fn answer(board: &Board, user: UserId, done: ReconcileRow) -> Reconciled {
    let seen = visible_to(board, Viewer::Team(user));
    let is_on = |id| board.nodes().contains_key(id);
    let all_there = done.facts.iter().all(|fact| match fact {
        ReconcileFact::Run { .. } => true,
        ReconcileFact::Gone { card, .. } | ReconcileFact::New { card, .. } => is_on(card),
        ReconcileFact::Again { card, earlier, .. } => is_on(card) && is_on(earlier),
    });
    let mut proposals = done.proposals;
    let is_undone = !all_there
        || !proposals
            .iter()
            .all(|id| board.proposals().contains_key(id));
    proposals.retain(|id| seen.proposals().contains_key(id));
    Reconciled {
        is_new: true,
        is_undone,
        facts: facts_for(board, user, &done.facts),
        proposals,
        request: done.request,
    }
}

impl Service {
    /// Brings every newer result of a campaign to its board, for everything that this person sees.
    /// The same batch a second time does nothing more. Without anything new it only asks the AI
    /// again, and that only if the last request was stopped.
    pub async fn reconcile(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        batch: BatchId,
        words: &IncidentWords,
    ) -> Result<Reconciled> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let user = context.user();
        for _ in 0..TRIES {
            // Reading them takes longer than anyone should wait for the board.
            let stored = self.store.stored_results(campaign).await?;
            let results = self.results(&stored, |_| true).await?;
            let (mut open, done) = self.start(campaign, batch, user).await?;
            if let Some(row) = open.reconcile(batch).await? {
                return if row.by == user {
                    Ok(answer(&open.board, user, row))
                } else {
                    Err(OpError::IdInUse.into())
                };
            }
            if done.is_some() {
                return Err(OpError::IdInUse.into());
            }
            let unfinished = open.unfinished_runs().await?;
            if !unfinished.is_empty() {
                return Err(ServiceError::StillWorking(unfinished));
            }
            // One that finished in between counts too.
            if open.stored_results().await? == stored {
                let batch = Batch {
                    id: batch,
                    campaign,
                    actor: Actor::Algorithm {
                        name: ALGORITHM.to_owned(),
                        version: VERSION.to_owned(),
                        started_by: Some(user),
                    },
                    at: now(),
                };
                return bring(open, (user, &batch), &stored, results, words).await;
            }
        }
        Err(ServiceError::StillWorking(Vec::new()))
    }

    /// What the results behind a request showed, for the AI that took it.
    pub async fn what_changed(
        &self,
        context: &AuthContext,
        request: RequestId,
    ) -> Result<WhatChanged> {
        let user = context.user();
        let found = self.store.request(user, request, SILENCE).await?;
        let found = found.ok_or(ServiceError::NotFound)?;
        if found.request.kind != RequestKind::Reconcile {
            return Err(ServiceError::NotFound);
        }
        self.require_campaign_role(context, found.campaign, Role::Edit)
            .await?;
        let facts = self.store.reconciled_facts(request).await?;
        let board = self.store.board(found.campaign).await?;
        let seen = visible_to(&board, Viewer::Team(user));
        let own = seen.proposals().values().filter(|it| {
            it.status == ProposalStatus::Pending
                && it.actor.is_agent_of(user)
                && is_stale(&board, it)
        });
        Ok(WhatChanged {
            facts: facts_for(&board, user, &facts),
            out_of_date: own.map(|it| it.id).collect(),
        })
    }
}

/// Writes all of it in one step, or nothing.
async fn bring(
    mut open: OpenBoard,
    (user, batch): (UserId, &Batch),
    stored: &[StoredResult],
    mut results: Results,
    words: &IncidentWords,
) -> Result<Reconciled> {
    let campaign = batch.campaign;
    let had = open.board_runs().await?;
    // Also those without limits, which have nothing for the board.
    let runs = stored
        .iter()
        .filter(|it| it.is_newest && had.get(&it.run) != Some(&it.version))
        .map(|it| (it.run, it.version));
    let runs: Vec<(RunId, i32)> = runs.collect();
    for judged in &mut results.judged {
        if runs.iter().any(|(run, _)| *run == judged.run) {
            judged.newness = if had.contains_key(&judged.run) {
                Newness::Again
            } else {
                Newness::New
            };
        }
    }

    let known = open.incident_cards().await?;
    let is_gone = known
        .iter()
        .any(|it| !open.board.nodes().contains_key(&it.card));
    let log = if is_gone {
        open.records().await?
    } else {
        Vec::new()
    };
    let new_id = || Uuid::new_v4().as_u128();
    let done = reconcile(&open.board, batch, results, &known, &log, words, new_id)?;

    if runs.is_empty() && done.records.is_empty() {
        let mut request = None;
        if let Some(last) = open.last_reconcile(user).await? {
            request = last.request;
            if last.is_request_stopped {
                let again = open.ask_to_reconcile(user, RequestId(new_id())).await?;
                open.ask_again(last.id, again).await?;
                open.save_beside().await?;
                tracing::info!(%user, %campaign, request = %again, "the AI was asked again");
                request = Some(again);
            }
        }
        return Ok(Reconciled {
            is_new: false,
            is_undone: false,
            facts: Vec::new(),
            proposals: Vec::new(),
            request,
        });
    }

    let proposals = done.records.iter().filter_map(|it| match &it.op {
        Op::Propose { id, .. } => Some(*id),
        _ => None,
    });
    let proposals: Vec<ProposalId> = proposals.collect();
    let request = open.ask_to_reconcile(user, RequestId(new_id())).await?;
    let is_added = open
        .add_reconcile(&NewReconcile {
            id: batch.id,
            by: user,
            has_changes: !done.records.is_empty(),
            proposals: &proposals,
            facts: &done.facts,
            request,
        })
        .await?;
    if !is_added {
        return Err(OpError::IdInUse.into());
    }
    open.set_board_runs(&runs).await?;
    open.add_incident_cards(&done.cards).await?;
    if done.records.is_empty() {
        open.save_beside().await?;
    } else {
        open.save(&done.board, &done.records).await?;
    }
    let (seq, new_results, suggestions) = (done.board.seq().0, runs.len(), proposals.len());
    tracing::info!(
        %user, %campaign, batch = %batch.id, %request, seq, new_results, suggestions,
        "the board was reconciled"
    );
    Ok(Reconciled {
        is_new: true,
        is_undone: false,
        facts: done.facts,
        proposals,
        request: Some(request),
    })
}
