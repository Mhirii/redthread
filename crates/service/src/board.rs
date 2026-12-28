//! Changing the board of a campaign.

use jiff::Timestamp;
use opentelemetry::{KeyValue, global};
use redthread_core::{
    Action, Actor, Batch, BatchId, Board, CampaignId, Op, OpError, OpRecord, Role, change,
};

use crate::{AuthContext, Result, Service, ServiceError};

impl Service {
    /// Makes all of it happen, or nothing, and answers with the board's new position. The same
    /// batch a second time changes nothing and gets the same answer.
    pub async fn change_board(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        batch: BatchId,
        action: Action,
    ) -> Result<u64> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        if let Action::Do(ops) = &action {
            self.check_outside(campaign, ops).await?;
        }
        let user = context.user();
        let open = self.store.open_board(campaign).await?;
        let mut open = open.ok_or(ServiceError::NotFound)?;
        if let Some((seq, by)) = open.batch(batch).await? {
            return if by == Some(user) {
                Ok(seq)
            } else {
                Err(OpError::IdInUse.into())
            };
        }
        let batch = Batch {
            id: batch,
            campaign,
            actor: Actor::Person { user },
            at: redthread_core::Timestamp::from_millis(Timestamp::now().as_millisecond()),
        };
        let (board, records) = change(&open.board, &batch, action)?;
        open.save(&board, &records).await?;
        count_decisions(&board, &records);
        let seq = board.seq().0;
        tracing::info!(%user, %campaign, seq, "the board changed");
        Ok(seq)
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

/// How often people agree with what is suggested to them.
fn count_decisions(board: &Board, records: &[OpRecord]) {
    for record in records {
        let Op::DecideProposal { id, accepted } = record.op else {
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
