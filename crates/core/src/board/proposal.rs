use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{Actor, CampaignId, NodeId, Op, ParagraphId, ProposalId, Seq, Stamp};
use crate::Timestamp;

/// Changes someone suggests. They reach the board when accepted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Proposal {
    pub id: ProposalId,
    pub campaign: CampaignId,
    pub actor: Actor,
    pub at: Timestamp,
    pub base_seq: Seq,
    pub ops: Vec<Op>,
    pub reason: String,
    /// Required when an op makes something public.
    pub publish_case: Option<PublishCase>,
    /// The paragraphs that existed when it was written, among those it writes. If one is removed
    /// later, accepting must not bring it back.
    pub rewrites: BTreeSet<ParagraphId>,
    pub status: ProposalStatus,
    /// How sure its author is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<Confidence>,
    /// The cards that led to it. Nobody gets one here that they can't see, or that is gone.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub rests_on: BTreeSet<NodeId>,
    /// Who said yes or no or took it back, and at which position. Empty while it waits, and in
    /// records from before format 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided: Option<Stamp>,
    /// Why someone said no, in their words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
}

/// Three steps, because a percentage would look measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// Stale is worked out, not stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ProposalStatus {
    Pending,
    Accepted,
    Denied,
    /// The algorithm behind it took it back. Neither a yes nor a no.
    Withdrawn,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PublishCase {
    pub impact: String,
    pub if_hidden: String,
}
