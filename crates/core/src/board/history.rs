//! What happened to one card, as one person may know it. Made from the log each time and never
//! stored.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{
    Actor, BatchKind, Board, Confidence, ItemId, Level, Link, Node, NodeId, Op, OpError, OpRecord,
    Proposal, ProposalId, ProposalStatus, Subject, Verdict, Viewer, visible_to,
};
use crate::Timestamp;

/// One change of a card. It never holds the change itself, which can name old values and hidden
/// things. Only the reasons for ruling it out and for a no are there, and only for the team.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct HistoryEntry {
    /// From 1, counting only what this person gets, so that no gap tells of more.
    pub number: u32,
    pub who: Actor,
    pub at: Timestamp,
    pub what: Happened,
    /// Of a suggestion: how sure its author was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<Confidence>,
    /// Of a suggestion: the cards that led to it, without saying that there are others.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub rests_on: BTreeSet<NodeId>,
    /// Of a no.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Happened {
    /// This person sees it from here on. Whether it was private before isn't said.
    Appeared,
    Added,
    Suggested,
    /// Someone said yes to the suggestion that added it.
    Accepted,
    /// Someone said no to a suggestion about it.
    Denied,
    /// The algorithm behind a suggestion about it took it back.
    Withdrawn,
    Edited,
    Confirmed,
    RuledOut {
        reason: String,
    },
    Reopened,
    Checked,
    Published,
    MadePrivate,
    MadeInternal,
    Moved,
    Linked,
    Unlinked,
    Answered,
    /// What would settle it was written.
    Settled,
    Measured,
    /// Anything else.
    Changed,
    Undone,
    Redone,
}

/// A card with all that its history is about.
#[derive(PartialEq)]
struct Seen {
    /// Empty while it is only suggested.
    node: Option<Node>,
    links: Vec<Link>,
    proposals: Vec<Proposal>,
}

impl Seen {
    /// From a board that only holds what this person sees.
    fn on(board: &Board, card: NodeId) -> Option<Self> {
        let is_there = board.nodes.contains_key(&card);
        let is_about = |proposal: &Proposal| {
            let card = Subject::Node(card);
            if proposal.ops.iter().any(|op| op.adds() == Some(card)) {
                return is_there || proposal.status != ProposalStatus::Accepted;
            }
            let mut touched = proposal.touches().into_iter();
            // Without the card, it may have become private before it was removed.
            is_there && touched.any(|(subject, _)| subject == card)
        };
        let links = board.links.values();
        let proposals = board.proposals.values();
        let seen = Self {
            node: board.nodes.get(&card).cloned(),
            links: links
                .filter(|link| link.from == card || link.to == card)
                .cloned()
                .collect(),
            // What it rests on is about other cards. A change of those would show here as one of this
            // card, also when one became private.
            proposals: proposals
                .filter(|it| is_about(it))
                .map(|proposal| Proposal {
                    rests_on: BTreeSet::new(),
                    ..proposal.clone()
                })
                .collect(),
        };
        (seen.node.is_some() || !seen.proposals.is_empty()).then_some(seen)
    }
}

/// Whether the card is on what [`visible_to`] gave this person, or an open suggestion to add it.
pub fn has_card(visible: &Board, card: NodeId) -> bool {
    Seen::on(visible, card).is_some()
}

/// What happened to a card, from the oldest. `None` when this person doesn't see it now.
pub fn history(
    records: &[OpRecord],
    viewer: Viewer,
    card: NodeId,
) -> Result<Option<Vec<HistoryEntry>>, OpError> {
    let mut board = Board::default();
    let mut seen = None;
    let mut entries: Vec<HistoryEntry> = Vec::new();
    // The suggestion that each entry is about.
    let mut about: Vec<Option<ProposalId>> = Vec::new();
    // The change before, if it was part of the same action.
    let mut before: Option<(&OpRecord, Happened)> = None;
    for record in records {
        board = super::apply(&board, record)?;
        let now = Seen::on(&visible_to(&board, viewer), card);
        if now == seen {
            continue;
        }
        before = before.filter(|(before, _)| before.batch == record.batch);
        if let Some(now) = &now
            && let Some(what) = what_happened(record, viewer, seen.as_ref(), now, card)
        {
            let follows = before.as_ref().is_some_and(|(before, last)| {
                // Confirming also checks, and showing a card shows its links.
                let little = matches!(what, Happened::Checked | Happened::Changed);
                let again = what == Happened::Linked && *last == what;
                !matches!(before.op, Op::Propose { .. }) && (little || again)
            });
            if !follows {
                entries.push(HistoryEntry {
                    number: u32::try_from(entries.len()).map_or(u32::MAX, |count| count + 1),
                    who: who(record, viewer, now),
                    at: record.at,
                    what: what.clone(),
                    confidence: None,
                    rests_on: BTreeSet::new(),
                    why_not: None,
                });
                about.push(match &record.op {
                    Op::Propose { id, .. } | Op::DecideProposal { id, .. } => Some(*id),
                    _ => None,
                });
            }
            before = Some((record, what));
        }
        for proposal in now.iter().flat_map(|now| &now.proposals) {
            if proposal.status == ProposalStatus::Denied
                && let Some(last) = about.iter().rposition(|id| *id == Some(proposal.id))
            {
                // It can be said, or undone, after the no itself.
                entries[last].why_not.clone_from(&proposal.why_not);
            }
        }
        seen = now;
    }
    // As this person sees each suggestion now, because what it names can have become private.
    let visible = visible_to(&board, viewer);
    for (entry, id) in entries.iter_mut().zip(about) {
        let proposal = id.and_then(|id| visible.proposals.get(&id));
        match (proposal, &entry.what) {
            (None, _) => entry.why_not = None,
            (Some(proposal), Happened::Suggested) => {
                entry.confidence = proposal.confidence;
                entry.rests_on.clone_from(&proposal.rests_on);
            }
            _ => {}
        }
    }
    Ok(seen.map(|_| entries))
}

/// A client only hears of whoever checked it, who is named with the card too.
fn who(record: &OpRecord, viewer: Viewer, now: &Seen) -> Actor {
    let checked_by = now.node.as_ref().and_then(|node| node.verified);
    match (viewer, checked_by) {
        (Viewer::Client, Some(check)) => Actor::Person { user: check.by },
        _ => record.actor.clone(),
    }
}

/// Empty for a yes to a suggestion, which shows in what it changed.
fn what_happened(
    record: &OpRecord,
    viewer: Viewer,
    before: Option<&Seen>,
    now: &Seen,
    card: NodeId,
) -> Option<Happened> {
    let was = before.and_then(|before| before.node.as_ref());
    let links = before.map_or(0, |before| before.links.len());
    let by_links = match now.links.len().cmp(&links) {
        std::cmp::Ordering::Greater => Happened::Linked,
        std::cmp::Ordering::Less => Happened::Unlinked,
        std::cmp::Ordering::Equal => Happened::Changed,
    };
    let is_card = |item: ItemId| item == ItemId::Node(card);
    Some(match &record.op {
        Op::Propose { .. } if was.is_none() || before.is_some_and(|it| it.node == now.node) => {
            Happened::Suggested
        }
        Op::DecideProposal { accepted: true, .. } => return None,
        Op::DecideProposal { .. } => Happened::Denied,
        Op::WithdrawProposal { .. } => Happened::Withdrawn,
        // It shows with the no.
        Op::ExplainNo { .. } => return None,
        Op::AddNode { id, .. } if *id == card => match record.from_proposal {
            _ if viewer == Viewer::Client => Happened::Appeared,
            Some(_) => Happened::Accepted,
            None => Happened::Added,
        },
        _ if was.is_none() && now.node.is_some() => Happened::Appeared,
        // Nothing that the team did with it, but only what is different for them.
        _ if viewer == Viewer::Client => {
            let is = now.node.as_ref();
            if by_links != Happened::Changed
                || was.map(|it| &it.content) != is.map(|it| &it.content)
            {
                by_links
            } else if was.map(|it| it.verified) != is.map(|it| it.verified) {
                Happened::Checked
            } else {
                Happened::Moved
            }
        }
        Op::Restore { .. } => match record.batch_kind {
            BatchKind::Redo { .. } => Happened::Redone,
            BatchKind::Undo { .. } | BatchKind::Change => Happened::Undone,
        },
        Op::EditNode { id, .. } if *id == card => Happened::Edited,
        Op::SetHypothesis { id, verdict } if *id == card => match verdict {
            Verdict::Open => Happened::Reopened,
            Verdict::Confirmed => Happened::Confirmed,
            Verdict::RuledOut { reason } => Happened::RuledOut {
                reason: reason.clone(),
            },
        },
        Op::SetCause { id, confirmed } if *id == card => {
            if *confirmed {
                Happened::Confirmed
            } else {
                Happened::Reopened
            }
        }
        Op::SetWouldSettle { id, .. } if *id == card => Happened::Settled,
        Op::SetFindings { id, .. } if *id == card => Happened::Measured,
        Op::AnswerQuestion { id, .. } if *id == card => Happened::Answered,
        Op::MoveNode { id, .. } if *id == card => Happened::Moved,
        Op::MergeProblems { .. } => Happened::Moved,
        Op::Verify { item } if is_card(*item) => Happened::Checked,
        Op::Publish { item } if is_card(*item) => Happened::Published,
        Op::SetLevel { item, level } if is_card(*item) => match level {
            Level::Private => Happened::MadePrivate,
            Level::Internal => Happened::MadeInternal,
        },
        _ => by_links,
    })
}
