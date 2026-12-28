//! Changing the board of a campaign.

use jiff::Timestamp;
use opentelemetry::{KeyValue, global};
use redthread_core::{
    Action, Actor, Batch, BatchId, Board, CampaignId, Changes, Op, OpError, OpRecord, Role,
    UndoError, UserId, Viewer, change, changes, next_redo, next_undo, undo, visible_to,
};
use redthread_storage::OpenBoard;

use crate::suggesting::{
    asks_to_publish, check_action, check_asked_again, check_no_paragraphs, check_up_to_date,
};
use crate::{AuthContext, Result, Service, ServiceError};

/// What a person does with their own changes.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Undo,
    Redo,
}

impl Service {
    /// Makes all of it happen, or nothing, and answers with the board's new position. The same
    /// batch a second time changes nothing and gets the same answer. A token can suggest and fill in
    /// what is open. It decides only with `approve`, and never checks or publishes. Nobody
    /// writes a paragraph of the report here.
    pub async fn change_board(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        batch: BatchId,
        action: Action,
    ) -> Result<u64> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        check_action(context, &action)?;
        // What an agent asks for. A person needs no such check.
        let mut asked = Vec::new();
        if let Action::Do(ops) = &action {
            self.check_outside(campaign, ops).await?;
            if context.token().is_some() {
                asked.clone_from(ops);
            }
        }
        // Before the board, so that a refused change keeps the claim alive too.
        self.keep_claim(context, campaign).await?;
        let user = context.user();
        let (mut open, done) = self.start(campaign, batch, user).await?;
        if let Some(seq) = done {
            return Ok(seq);
        }
        if asked.iter().flat_map(asks_to_publish).next().is_some() {
            check_asked_again(&visible_to(&open.board, Viewer::Team(user)), &asked)?;
        }
        let batch = by(context, batch, campaign);
        let (board, records) = change(&open.board, &batch, action)?;
        check_no_paragraphs(&records)?;
        check_up_to_date(&board, &asked)?;
        self.note_suggestions(context, &mut open, &asked).await?;
        open.save(&board, &records).await?;
        count_decisions(&board, &records);
        let seq = board.seq().0;
        tracing::info!(%user, %campaign, seq, "the board changed");
        Ok(seq)
    }

    /// Takes back this person's newest change, or does the last one taken back again. Answers with
    /// the board's new position and what this person sees that is different. The same batch a second
    /// time does nothing more, and its answer has no differences. A token is refused.
    pub async fn step_on_board(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        batch: BatchId,
        step: Step,
    ) -> Result<(u64, Changes)> {
        context.session()?;
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let user = context.user();
        let (mut open, done) = self.start(campaign, batch, user).await?;
        if let Some(seq) = done {
            return Ok((seq, Changes::default()));
        }
        let own = open.records_of(user).await?;
        let next = match step {
            Step::Undo => next_undo(&own, user),
            Step::Redo => next_redo(&own, user),
        };
        let next = next.ok_or(UndoError::Nothing)?;
        let records = open.records_from(next).await?;
        let later = records.iter().position(|record| record.batch != next);
        let (undone, later) = records.split_at(later.unwrap_or(records.len()));
        let batch = by(context, batch, campaign);
        let (board, records) = undo(&open.board, &batch, undone, later)?;
        let [before, after] = [&open.board, &board].map(|it| visible_to(it, Viewer::Team(user)));
        open.save(&board, &records).await?;
        let seq = board.seq().0;
        tracing::info!(%user, %campaign, seq, ?step, "a step on the board");
        Ok((seq, changes(&before, &after)))
    }

    /// Waits for the board, and says at which position this batch ended when it is already there.
    pub(crate) async fn start(
        &self,
        campaign: CampaignId,
        batch: BatchId,
        user: UserId,
    ) -> Result<(OpenBoard, Option<u64>)> {
        let open = self.store.open_board(campaign).await?;
        let mut open = open.ok_or(ServiceError::NotFound)?;
        match open.batch(batch).await? {
            Some((_, by)) if by != Some(user) => Err(OpError::IdInUse.into()),
            done => Ok((open, done.map(|(seq, _)| seq))),
        }
    }

    /// The runs and files that these changes name have to be in the same campaign. One that isn't
    /// gets the same answer as one that doesn't exist.
    async fn check_outside(&self, campaign: CampaignId, ops: &[Op]) -> Result<()> {
        let named: Vec<_> = ops.iter().map(Op::outside).collect();
        if named.iter().any(|it| it.script) {
            return Err(OpError::NotAllowed.into());
        }
        let runs = named.iter().flat_map(|it| it.runs.iter().copied());
        let files = named.iter().flat_map(|it| it.files.iter().copied());
        if self.store.are_in_campaign(campaign, runs, files).await? {
            Ok(())
        } else {
            Err(OpError::NotFound.into())
        }
    }
}

pub(crate) fn by(context: &AuthContext, id: BatchId, campaign: CampaignId) -> Batch {
    Batch {
        id,
        campaign,
        actor: context.actor(),
        at: now(),
    }
}

pub(crate) fn now() -> redthread_core::Timestamp {
    redthread_core::Timestamp::from_millis(Timestamp::now().as_millisecond())
}

/// How often people agree with what is suggested to them.
fn count_decisions(board: &Board, records: &[OpRecord]) {
    for record in records {
        let Op::DecideProposal { id, accepted, .. } = record.op else {
            continue;
        };
        let by = match board.proposals().get(&id).map(|proposal| &proposal.actor) {
            Some(Actor::Person { .. }) => "person",
            Some(Actor::Agent { .. }) => "agent",
            Some(Actor::Algorithm { .. }) => "algorithm",
            None => continue,
        };
        let decision = if accepted { "accepted" } else { "denied" };
        global::meter("redthread")
            .u64_counter("redthread.board.suggestions")
            .build()
            .add(
                1,
                &[KeyValue::new("by", by), KeyValue::new("decision", decision)],
            );
    }
}
