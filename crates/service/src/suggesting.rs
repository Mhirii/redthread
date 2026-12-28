//! What a token may not do to a board, and what nobody may, beyond the rules of `core`.
//! `change_board` asks here for every change, whichever way it came in.

use redthread_core::{
    Action, Board, EvidenceContent, ItemId, NodeKind, Op, OpError, OpRecord, ProposalStatus, Seq,
    is_stale,
};

use crate::{AuthContext, Result, ServiceError};

/// Why an AI agent can't do something that a person could.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("this token may not decide about suggestions")]
    NeedsApprove,
    /// A person said no to publishing this, and nothing about it is new.
    #[error("publishing this was denied, and nothing changed since")]
    DeniedBefore,
    /// It names what to read. The app reads the values itself.
    #[error("evidence from an agent names a file or a query, and holds no text or drawing")]
    ValuesInEvidence,
}

/// What can be said without looking at the board, so the answer tells nothing about it.
pub(crate) fn check_action(context: &AuthContext, action: &Action) -> Result<()> {
    if context.token().is_none() {
        return Ok(());
    }
    match action {
        Action::Accept(_) => check_approve(context),
        Action::Do(ops) => ops.iter().try_for_each(|op| check_op(context, op)),
    }
}

/// Only the report's own functions write paragraphs, or anyone could say what the fixed sentence is.
/// `records` is what would be stored, so this also finds one in a suggestion that is accepted.
pub(crate) fn check_no_paragraphs(records: &[OpRecord]) -> Result<()> {
    fn is_of_the_report(op: &Op) -> bool {
        match op {
            Op::WriteParagraph { .. } | Op::RemoveParagraph { .. } => true,
            Op::Propose { ops, .. } => ops.iter().any(is_of_the_report),
            _ => false,
        }
    }
    if records.iter().any(|record| is_of_the_report(&record.op)) {
        Err(OpError::NotAllowed.into())
    } else {
        Ok(())
    }
}

fn check_approve(context: &AuthContext) -> Result<()> {
    if context.may_approve() {
        Ok(())
    } else {
        Err(Refusal::NeedsApprove.into())
    }
}

fn check_op(context: &AuthContext, op: &Op) -> Result<()> {
    match op {
        // Asking for it is a suggestion. No token does it, whatever it allows.
        Op::Verify { .. } | Op::Publish { .. } => Err(ServiceError::Forbidden),
        Op::DecideProposal { .. } => check_approve(context),
        Op::Propose { ops, .. } if ops.iter().any(holds_values) => {
            Err(Refusal::ValuesInEvidence.into())
        }
        op if holds_values(op) => Err(Refusal::ValuesInEvidence.into()),
        _ => Ok(()),
    }
}

fn holds_values(op: &Op) -> bool {
    let (content, strokes) = match op {
        Op::SetEvidence {
            content, strokes, ..
        } => (content, strokes),
        Op::AddNode { content, .. } => match &content.kind {
            NodeKind::Evidence {
                content, strokes, ..
            } => (content, strokes),
            _ => return false,
        },
        _ => return false,
    };
    matches!(content, EvidenceContent::Text { .. }) || !strokes.is_empty()
}

/// Refuses to ask again for something that a person denied. `board` is only what the agent's person
/// sees, or the answer would tell of a hidden no or of hidden evidence.
pub(crate) fn check_asked_again(board: &Board, ops: &[Op]) -> Result<()> {
    let mut items = ops.iter().flat_map(asks_to_publish);
    if items.any(|item| denied_at(board, item).is_some_and(|no| !is_new_since(board, item, no))) {
        Err(Refusal::DeniedBefore.into())
    } else {
        Ok(())
    }
}

/// The items that a suggestion would make public.
pub(crate) fn asks_to_publish(op: &Op) -> impl Iterator<Item = ItemId> {
    let ops = match op {
        Op::Propose { ops, .. } => ops.as_slice(),
        _ => &[],
    };
    published(ops)
}

fn published(ops: &[Op]) -> impl Iterator<Item = ItemId> {
    ops.iter().filter_map(|op| match op {
        Op::Publish { item } => Some(*item),
        _ => None,
    })
}

/// Where the newest no to publishing this item is.
fn denied_at(board: &Board, item: ItemId) -> Option<Seq> {
    let denied = board.proposals().values().filter(|proposal| {
        proposal.status == ProposalStatus::Denied
            && published(&proposal.ops).any(|asked| asked == item)
    });
    // One from before format 4 doesn't say when it was decided.
    denied
        .map(|proposal| (proposal.decided.as_ref()).map_or(proposal.base_seq, |no| no.seq))
        .max()
}

/// Whether the item has other content than the person who said no had read, or new evidence.
fn is_new_since(board: &Board, item: ItemId, no: Seq) -> bool {
    let changed = match item {
        ItemId::Problem(id) => board.problems().get(&id).map(|it| it.content_seq),
        ItemId::Node(id) => board.nodes().get(&id).map(|it| it.content_seq),
        ItemId::Link(id) => board.links().get(&id).map(|it| it.content_seq),
    };
    let is_evidence = |id| {
        let node = board.nodes().get(id);
        node.is_some_and(|node| matches!(node.content.kind, NodeKind::Evidence { .. }))
    };
    let mut links = board.links().values();
    changed.is_some_and(|seq| seq > no)
        || links.any(|link| {
            ItemId::Node(link.to) == item && link.added.seq > no && is_evidence(&link.from)
        })
}

/// A suggestion that is out of date when it arrives could never be accepted. Its author read an
/// older board than they thought.
pub(crate) fn check_up_to_date(board: &Board, ops: &[Op]) -> Result<()> {
    let old = ops.iter().any(|op| match op {
        Op::Propose { id, .. } => {
            let proposal = board.proposals().get(id);
            proposal.is_some_and(|proposal| is_stale(board, proposal))
        }
        _ => false,
    });
    if old {
        Err(OpError::Stale.into())
    } else {
        Ok(())
    }
}
