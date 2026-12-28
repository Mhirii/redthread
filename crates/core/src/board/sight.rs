//! What one person can see, as far as the rules here need it.

use super::{
    Actor, Board, Link, LinkId, Node, NodeId, OpError, ParagraphId, Problem, ProblemId, ProposalId,
    Visibility,
};
use crate::UserId;

/// Anything on a board that has an ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Subject {
    Problem(ProblemId),
    Node(NodeId),
    Link(LinkId),
    Paragraph(ParagraphId),
    Proposal(ProposalId),
}

impl Actor {
    /// The user behind it. Only an algorithm can have none.
    pub fn user(&self) -> Option<UserId> {
        match self {
            Self::Person { user } => Some(*user),
            Self::Agent { on_behalf_of, .. } => Some(*on_behalf_of),
            Self::Algorithm { started_by, .. } => *started_by,
        }
    }

    pub(super) fn is_person(&self) -> bool {
        matches!(self, Self::Person { .. })
    }
}

impl<T> Visibility<T> {
    /// Without a user, whether everyone on the team sees it.
    pub(super) fn open_to(&self, user: Option<UserId>) -> bool {
        match self {
            Self::Private { owner } => user == Some(*owner),
            Self::Internal | Self::Public { .. } => true,
        }
    }

    pub(super) fn is_private(&self) -> bool {
        matches!(self, Self::Private { .. })
    }

    pub(super) fn is_public(&self) -> bool {
        matches!(self, Self::Public { .. })
    }
}

impl Board {
    /// A problem that holds only other people's private cards is hidden with them. An empty one
    /// isn't, or nobody could add its first card.
    pub(super) fn problem_for(
        &self,
        user: Option<UserId>,
        id: ProblemId,
    ) -> Result<&Problem, OpError> {
        let problem = self.problems.get(&id).ok_or(OpError::NotFound)?;
        let inside = |node: &&Node| node.home.is_some_and(|home| home.problem == id);
        let mut cards = self.nodes.values().filter(inside).peekable();
        let hidden = cards.peek().is_some() && !cards.any(|node| node.visibility.open_to(user));
        if hidden {
            Err(OpError::NotFound)
        } else {
            Ok(problem)
        }
    }

    pub(super) fn node_for(&self, user: Option<UserId>, id: NodeId) -> Result<&Node, OpError> {
        self.nodes
            .get(&id)
            .filter(|node| node.visibility.open_to(user))
            .ok_or(OpError::NotFound)
    }

    pub(super) fn link_for(&self, user: Option<UserId>, id: LinkId) -> Result<&Link, OpError> {
        self.links
            .get(&id)
            .filter(|link| self.sees_link(user, link))
            .ok_or(OpError::NotFound)
    }

    /// A link is hidden with either of its cards.
    pub(super) fn sees_link(&self, user: Option<UserId>, link: &Link) -> bool {
        link.visibility.open_to(user)
            && self.node_for(user, link.from).is_ok()
            && self.node_for(user, link.to).is_ok()
    }

    pub(super) fn has(&self, subject: Subject) -> bool {
        match subject {
            Subject::Problem(id) => self.problems.contains_key(&id),
            Subject::Node(id) => self.nodes.contains_key(&id),
            Subject::Link(id) => self.links.contains_key(&id),
            Subject::Paragraph(id) => self.paragraphs.contains_key(&id),
            Subject::Proposal(id) => self.proposals.contains_key(&id),
        }
    }

    pub(super) fn sees(&self, user: Option<UserId>, subject: Subject) -> bool {
        match subject {
            Subject::Node(id) => self.node_for(user, id).is_ok(),
            Subject::Link(id) => self.link_for(user, id).is_ok(),
            Subject::Proposal(id) => self.proposal_for(user, id).is_ok(),
            Subject::Problem(id) => self.problem_for(user, id).is_ok(),
            Subject::Paragraph(_) => self.has(subject),
        }
    }
}
