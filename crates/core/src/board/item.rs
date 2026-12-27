use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    Link, LinkId, Node, NodeId, Paragraph, ParagraphId, ProblemId, Proposal, ProposalId, Seq,
    Verification,
};
use crate::UserId;

/// The state of one campaign's board. Only this crate changes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Board {
    pub(crate) seq: Seq,
    pub(crate) problems: BTreeMap<ProblemId, Problem>,
    pub(crate) nodes: BTreeMap<NodeId, Node>,
    pub(crate) links: BTreeMap<LinkId, Link>,
    pub(crate) paragraphs: BTreeMap<ParagraphId, Paragraph>,
    pub(crate) proposals: BTreeMap<ProposalId, Proposal>,
}

impl Board {
    pub fn seq(&self) -> Seq {
        self.seq
    }

    pub fn problems(&self) -> &BTreeMap<ProblemId, Problem> {
        &self.problems
    }

    pub fn nodes(&self) -> &BTreeMap<NodeId, Node> {
        &self.nodes
    }

    pub fn links(&self) -> &BTreeMap<LinkId, Link> {
        &self.links
    }

    pub fn paragraphs(&self) -> &BTreeMap<ParagraphId, Paragraph> {
        &self.paragraphs
    }

    pub fn proposals(&self) -> &BTreeMap<ProposalId, Proposal> {
        &self.proposals
    }
}

/// Who sees an item. A public one carries what viewers see.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "level", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Visibility<T> {
    Private {
        owner: UserId,
    },
    Internal,
    Public {
        /// The last verified version.
        shown: T,
        verified: Verification,
    },
}

/// What can be asked for directly. Public isn't here on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Level {
    Internal,
    Private,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ItemId {
    Problem(ProblemId),
    Node(NodeId),
    Link(LinkId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Problem {
    pub id: ProblemId,
    pub name: String,
    /// On the board.
    pub place: Option<Place>,
    pub visibility: Visibility<String>,
    pub verified: Option<Verification>,
    /// When the name last changed.
    pub content_seq: Seq,
}

/// In whole board units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Place {
    pub x: i32,
    pub y: i32,
}
