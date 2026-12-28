//! What a proposal is about, and whether that changed since it was written.

use std::collections::BTreeSet;

use super::sight::Subject;
use super::{Board, ItemId, Level, NodeId, Op, OpError, Proposal, ProposalId, Section, Seq};
use crate::UserId;

impl From<ItemId> for Subject {
    fn from(item: ItemId) -> Self {
        match item {
            ItemId::Problem(id) => Self::Problem(id),
            ItemId::Node(id) => Self::Node(id),
            ItemId::Link(id) => Self::Link(id),
        }
    }
}

/// Whether something the proposal touches is gone or has other content than its author read.
/// Moving a card doesn't count.
pub fn is_stale(board: &Board, proposal: &Proposal) -> bool {
    proposal
        .touches()
        .into_iter()
        .any(|(subject, need)| match board.content_seq(subject) {
            Some(changed) => need != Need::Exists && changed > proposal.base_seq,
            None => need != Need::SameIfThere,
        })
}

/// What an op needs of an item it names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Need {
    Exists,
    /// It exists, with the content its author read.
    Same,
    /// The same, for an op that can also create it.
    SameIfThere,
}

impl Proposal {
    pub(super) fn publishes(&self) -> bool {
        self.ops.iter().any(|op| matches!(op, Op::Publish { .. }))
    }

    /// What it needs of the items that were on the board before it.
    pub(super) fn touches(&self) -> Vec<(Subject, Need)> {
        let mut added = BTreeSet::new();
        let mut found = Vec::new();
        for op in &self.ops {
            let named = op.names().into_iter();
            let named = named.map(|(subject, need)| match subject {
                Subject::Paragraph(id) if self.rewrites.contains(&id) => (subject, Need::Same),
                _ => (subject, need),
            });
            found.extend(named.filter(|(subject, _)| !added.contains(subject)));
            added.extend(op.adds());
        }
        found
    }

    /// Everything it works on, also what it adds.
    pub fn subjects(&self) -> Vec<Subject> {
        let named = self.touches().into_iter().map(|(subject, _)| subject);
        named.chain(self.ops.iter().filter_map(Op::adds)).collect()
    }
}

impl Board {
    /// A proposal about something private exists only for its owner. One that would make something
    /// private belongs to its author. When what it was about is gone, nobody can tell any more
    /// whether that was private, so it is left to the author too.
    pub(super) fn proposal_for(
        &self,
        user: Option<UserId>,
        id: ProposalId,
    ) -> Result<&Proposal, OpError> {
        let proposal = self.proposals.get(&id).ok_or(OpError::NotFound)?;
        let author = proposal.actor.user();
        let is_author = author.is_none() || author == user;
        let sees = |(subject, need)| {
            if self.has(subject) {
                self.sees(user, subject)
            } else {
                need == Need::SameIfThere || is_author
            }
        };
        let makes_private = proposal.ops.iter().any(Op::makes_private);
        if (is_author || !makes_private) && proposal.touches().into_iter().all(sees) {
            Ok(proposal)
        } else {
            Err(OpError::NotFound)
        }
    }

    fn content_seq(&self, subject: Subject) -> Option<Seq> {
        match subject {
            Subject::Problem(id) => self.problems.get(&id).map(|it| it.content_seq),
            Subject::Node(id) => self.nodes.get(&id).map(|it| it.content_seq),
            Subject::Link(id) => self.links.get(&id).map(|it| it.content_seq),
            Subject::Paragraph(id) => self.paragraphs.get(&id).map(|it| it.content_seq),
            Subject::Proposal(id) => self.proposals.get(&id).map(|it| it.base_seq),
        }
    }
}

impl Section {
    /// The card a section is about.
    pub(super) fn card(&self) -> Option<NodeId> {
        match self {
            Self::Finding { cause } => Some(*cause),
            Self::Recommendation { node } => Some(*node),
            Self::Summary | Self::HowWeTested | Self::Results { .. } => None,
        }
    }
}

impl Op {
    fn makes_private(&self) -> bool {
        match self {
            Self::AddNode { level, .. } => *level == Some(Level::Private),
            Self::AddLink { level, .. } | Self::SetLevel { level, .. } => *level == Level::Private,
            _ => false,
        }
    }

    pub(super) fn adds(&self) -> Option<Subject> {
        match self {
            Self::AddProblem { id, .. } => Some(Subject::Problem(*id)),
            Self::AddNode { id, .. } => Some(Subject::Node(*id)),
            Self::AddLink { id, .. } => Some(Subject::Link(*id)),
            Self::Propose { id, .. } => Some(Subject::Proposal(*id)),
            _ => None,
        }
    }

    /// The items it works on, apart from the one it adds.
    fn names(&self) -> Vec<(Subject, Need)> {
        match self {
            Self::AddProblem { .. } | Self::Propose { .. } | Self::Restore { .. } => Vec::new(),
            Self::RenameProblem { id, .. } | Self::PlaceProblem { id, .. } => {
                vec![(Subject::Problem(*id), Need::Same)]
            }
            Self::MergeProblems { from, into } => vec![
                (Subject::Problem(*from), Need::Same),
                (Subject::Problem(*into), Need::Same),
            ],
            Self::AddNode { home, .. } => {
                let problem = home.map(|home| (Subject::Problem(home.problem), Need::Exists));
                problem.into_iter().collect()
            }
            Self::MoveNode { id, home } => vec![
                (Subject::Node(*id), Need::Same),
                (Subject::Problem(home.problem), Need::Exists),
            ],
            Self::EditNode { id, .. }
            | Self::RemoveNode { id }
            | Self::SetHypothesis { id, .. }
            | Self::SetCause { id, .. }
            | Self::SetRole { id, .. }
            | Self::SetRuns { id, .. }
            | Self::SetWouldSettle { id, .. }
            | Self::SetLeftOut { id, .. }
            | Self::SetTime { id, .. }
            | Self::SetFindings { id, .. }
            | Self::SetEvidence { id, .. }
            | Self::SetRecommendation { id, .. }
            | Self::SetChange { id, .. }
            | Self::AnswerQuestion { id, .. } => vec![(Subject::Node(*id), Need::Same)],
            Self::AddLink { from, to, .. } => {
                vec![
                    (Subject::Node(*from), Need::Same),
                    (Subject::Node(*to), Need::Same),
                ]
            }
            Self::EditLink { id, .. } | Self::SetSide { id, .. } | Self::RemoveLink { id } => {
                vec![(Subject::Link(*id), Need::Same)]
            }
            Self::Verify { item } | Self::Publish { item } | Self::SetLevel { item, .. } => {
                vec![(Subject::from(*item), Need::Same)]
            }
            Self::DecideProposal { id, .. }
            | Self::WithdrawProposal { id }
            | Self::ExplainNo { id, .. } => vec![(Subject::Proposal(*id), Need::Exists)],
            Self::WriteParagraph {
                id,
                section,
                rests_on,
                ..
            } => {
                let cards = rests_on.iter().copied().chain(section.card());
                let cards = cards.map(|card| (Subject::Node(card), Need::Same));
                cards
                    .chain([(Subject::Paragraph(*id), Need::SameIfThere)])
                    .collect()
            }
            Self::RemoveParagraph { id } => vec![(Subject::Paragraph(*id), Need::Same)],
        }
    }
}
