use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{Actor, CampaignId, Op, ParagraphId, ProposalId, Seq};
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
}

/// Stale is worked out, not stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ProposalStatus {
    Pending,
    Accepted,
    Denied,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PublishCase {
    pub impact: String,
    pub if_hidden: String,
}
