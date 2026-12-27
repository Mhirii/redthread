//! Talk about a board, and work waiting for an AI. Types only.

use serde::{Deserialize, Serialize};

use super::{Actor, LinkId, MessageId, NodeId, ProposalId, RequestId};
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
}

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
