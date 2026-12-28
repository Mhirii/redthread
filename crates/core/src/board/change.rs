//! The one way to change a board, apart from undo. All of a batch happens, or none of it.

use super::apply::Entry;
use super::stale::is_stale;
use super::{
    Actor, BatchId, BatchKind, Board, CampaignId, FORMAT, Op, OpError, OpRecord, Part, ProposalId,
    ProposalStatus,
};
use super::{rules, who};
use crate::Timestamp;

/// Who is acting, when, and on which campaign.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub id: BatchId,
    pub campaign: CampaignId,
    pub actor: Actor,
    pub at: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Do(Vec<Op>),
    /// Several for "accept the rest".
    Accept(Vec<ProposalId>),
}

pub fn change(
    board: &Board,
    batch: &Batch,
    action: Action,
) -> Result<(Board, Vec<OpRecord>), OpError> {
    let mut work = Work {
        board: board.clone(),
        batch,
        records: Vec::new(),
    };
    who::says_who_it_is(&batch.actor)?;
    match action {
        Action::Do(ops) => {
            for op in ops {
                who::may_do(&work.board, &batch.actor, &op)?;
                work.step(op, None)?;
            }
        }
        Action::Accept(ids) => work.accept(&ids)?,
    }
    if work.records.is_empty() {
        return Err(OpError::Empty);
    }
    Ok((work.board, work.records))
}

impl Batch {
    /// The next position in the log, filled in by this batch.
    pub(super) fn entry(&self, board: &Board, from_proposal: Option<ProposalId>) -> Entry<'_> {
        Entry {
            campaign: self.campaign,
            seq: board.next_seq(),
            at: self.at,
            actor: &self.actor,
            from_proposal,
        }
    }

    pub(super) fn record(
        &self,
        kind: BatchKind,
        entry: &Entry<'_>,
        op: Op,
        before: Vec<Part>,
    ) -> OpRecord {
        OpRecord {
            format: FORMAT,
            campaign: self.campaign,
            seq: entry.seq,
            at: self.at,
            actor: self.actor.clone(),
            batch: self.id,
            batch_kind: kind,
            from_proposal: entry.from_proposal,
            op,
            before,
        }
    }
}

struct Work<'a> {
    board: Board,
    batch: &'a Batch,
    records: Vec<OpRecord>,
}

impl Work<'_> {
    fn accept(&mut self, ids: &[ProposalId]) -> Result<(), OpError> {
        let actor = &self.batch.actor;
        // Checked before the first is applied, or one could make the next one stale.
        for id in ids {
            let proposal = self.board.proposal_for(actor.user(), *id)?;
            who::may_accept(actor, proposal)?;
            if proposal.status != ProposalStatus::Pending {
                return Err(OpError::AlreadyDecidedProposal);
            }
            if is_stale(&self.board, proposal) {
                return Err(OpError::Stale);
            }
        }
        for id in ids {
            let proposal = self.board.proposals.get(id).ok_or(OpError::NotFound)?;
            if proposal.status != ProposalStatus::Pending {
                return Err(OpError::AlreadyDecidedProposal);
            }
            // Only when one accepted just before changed what this one touches.
            let old = is_stale(&self.board, proposal).then_some(proposal.base_seq);
            for mut op in proposal.ops.clone() {
                if let Op::WriteParagraph { base_seq, .. } = &mut op {
                    *base_seq = old.unwrap_or(self.board.seq);
                }
                self.step(op, Some(*id))?;
            }
            let entry = self.batch.entry(&self.board, Some(*id));
            let decision = Op::DecideProposal {
                id: *id,
                accepted: true,
                why: None,
                position: Some(entry.seq),
            };
            let before = entry.run(&mut self.board, &decision, &[])?;
            let kind = BatchKind::Change;
            self.records
                .push(self.batch.record(kind, &entry, decision, before));
        }
        Ok(())
    }

    fn step(&mut self, op: Op, from_proposal: Option<ProposalId>) -> Result<(), OpError> {
        let entry = self.batch.entry(&self.board, from_proposal);
        let (op, before) = rules::checked(&mut self.board, &entry, op)?;
        who::keeps_what_a_person_entered(&self.board, &self.batch.actor, &before)?;
        self.records
            .push(self.batch.record(BatchKind::Change, &entry, op, before));
        Ok(())
    }
}
