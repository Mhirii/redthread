//! Talk about a board, and work waiting for an AI.

use serde::{Deserialize, Serialize};

use super::rules::filled;
use super::who::says_who_it_is;
use super::{
    Actor, LONG_TEXT_CHARS, LinkId, MessageId, NodeId, OpError, ProposalId, RequestId, TITLE_CHARS,
};
use crate::{Timestamp, UserId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Target {
    Node(NodeId),
    Link(LinkId),
    Proposal(ProposalId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Message {
    pub id: MessageId,
    pub target: Target,
    pub actor: Actor,
    pub at: Timestamp,
    pub body: String,
}

/// Whether this can be said.
pub fn check_message(body: &str) -> Result<(), OpError> {
    filled(body, LONG_TEXT_CHARS)
}

/// Whether an agent says who it is in a way that can be kept.
pub fn check_author(actor: &Actor) -> Result<(), OpError> {
    says_who_it_is(actor)
}

/// Whether an AI can say this about what it does now. It stands on the edge of a card.
pub fn check_step(step: &str) -> Result<(), OpError> {
    filled(step, TITLE_CHARS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum RequestKind {
    Ask,
    Reverify,
    Reconcile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum RequestStatus {
    Queued,
    Claimed,
    Done,
    Failed,
    /// By the person who asked. Nothing more happens for it.
    Stopped,
}

/// Says that an agent works on a request. It belongs to one claim, and a later claim of the same
/// request has another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimNumber(pub i64);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AgentRequest {
    pub id: RequestId,
    pub kind: RequestKind,
    /// None means the whole board.
    pub target: Option<Target>,
    pub prompt: String,
    pub requested_by: UserId,
    pub status: RequestStatus,
    pub at: Timestamp,
}
