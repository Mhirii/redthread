use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    Filled, Link, LinkContent, LinkId, Node, NodeContent, NodeId, Paragraph, ParagraphId, Part,
    ProblemId, Proposal, ProposalId, Seq, Verification,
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
    pub name: ProblemName,
    /// On the board.
    pub place: Option<Place>,
    pub visibility: Visibility<ProblemName>,
    pub verified: Option<Verification>,
    /// Whether a person ever checked it, as they do before publishing. An edit or an undo doesn't
    /// clear this, and an AI or algorithm can't remove the item any more.
    pub was_checked: bool,
    /// When the name last changed.
    pub content_seq: Seq,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ProblemName {
    pub text: String,
    pub by: Filled,
}

/// In whole board units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Place {
    pub x: i32,
    pub y: i32,
}

/// What problems, cards and links have in common: content that a person checks and publishes.
pub(super) trait BoardItem {
    type Id: Copy + Ord;
    type Content: Clone + PartialEq;

    fn state(&mut self) -> ItemState<'_, Self::Content>;
    fn item(id: Self::Id) -> ItemId;
    fn content_part(id: Self::Id, was: Self::Content, verified: Option<Verification>) -> Part;
}

pub(super) struct ItemState<'a, C> {
    pub content: &'a mut C,
    pub visibility: &'a mut Visibility<C>,
    pub verified: &'a mut Option<Verification>,
    pub was_checked: &'a mut bool,
    pub content_seq: &'a mut Seq,
}

impl<C: PartialEq> ItemState<'_, C> {
    /// Puts back content and returns what it replaced. On a public item, old content counts as
    /// checked only if it is what viewers see.
    pub fn put_content(
        &mut self,
        content: C,
        verified: Option<Verification>,
    ) -> (C, Option<Verification>) {
        let checked = match &*self.visibility {
            Visibility::Public { shown, .. } => *shown == content,
            _ => true,
        };
        let verified = verified.filter(|_| checked);
        (
            std::mem::replace(self.content, content),
            std::mem::replace(self.verified, verified),
        )
    }

    /// Leaves a public item alone: what viewers see stays checked.
    pub fn put_verified(&mut self, back: Option<Verification>) -> Option<Verification> {
        if self.visibility.is_public() {
            *self.verified
        } else {
            std::mem::replace(self.verified, back)
        }
    }
}

impl BoardItem for Problem {
    type Id = ProblemId;
    type Content = ProblemName;

    fn state(&mut self) -> ItemState<'_, ProblemName> {
        ItemState {
            content: &mut self.name,
            visibility: &mut self.visibility,
            verified: &mut self.verified,
            was_checked: &mut self.was_checked,
            content_seq: &mut self.content_seq,
        }
    }

    fn item(id: ProblemId) -> ItemId {
        ItemId::Problem(id)
    }

    fn content_part(id: ProblemId, was: ProblemName, verified: Option<Verification>) -> Part {
        Part::ProblemName { id, was, verified }
    }
}

impl BoardItem for Node {
    type Id = NodeId;
    type Content = NodeContent;

    fn state(&mut self) -> ItemState<'_, NodeContent> {
        ItemState {
            content: &mut self.content,
            visibility: &mut self.visibility,
            verified: &mut self.verified,
            was_checked: &mut self.was_checked,
            content_seq: &mut self.content_seq,
        }
    }

    fn item(id: NodeId) -> ItemId {
        ItemId::Node(id)
    }

    fn content_part(id: NodeId, was: NodeContent, verified: Option<Verification>) -> Part {
        Part::NodeContent { id, was, verified }
    }
}

impl BoardItem for Link {
    type Id = LinkId;
    type Content = LinkContent;

    fn state(&mut self) -> ItemState<'_, LinkContent> {
        ItemState {
            content: &mut self.content,
            visibility: &mut self.visibility,
            verified: &mut self.verified,
            was_checked: &mut self.was_checked,
            content_seq: &mut self.content_seq,
        }
    }

    fn item(id: LinkId) -> ItemId {
        ItemId::Link(id)
    }

    fn content_part(id: LinkId, was: LinkContent, verified: Option<Verification>) -> Part {
        Part::LinkContent { id, was, verified }
    }
}
