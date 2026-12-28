use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{ElementId, NodeId, ParagraphId, RunId, Seq};
use crate::UserId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ReportVersion {
    Internal,
    Client,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Section {
    Summary,
    HowWeTested,
    Results {
        run: RunId,
        scenario: Option<ElementId>,
    },
    Finding {
        cause: NodeId,
    },
    Recommendation {
        node: NodeId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Paragraph {
    pub id: ParagraphId,
    pub version: ReportVersion,
    pub section: Section,
    pub order: u32,
    pub text: String,
    pub rests_on: BTreeSet<NodeId>,
    /// The board position its author had read. When a proposal is accepted and nothing it touches
    /// changed since, the position just before.
    pub written_from: Seq,
    /// Set once a person changes it.
    pub edited_by: Option<UserId>,
    /// When the text last changed.
    pub content_seq: Seq,
}
