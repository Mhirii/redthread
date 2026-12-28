use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{NodeId, ParagraphId, RunId, Seq};
use crate::UserId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ReportVersion {
    Internal,
    Client,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Section {
    Summary,
    HowWeTested,
    Results {
        run: RunId,
        /// Its name, because its ID changes with every edit of the script. Records from before format
        /// 5 have the ID here.
        scenario: Option<String>,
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
    /// The fixed sentence behind the text, as it was when the text was written. Paragraphs from
    /// before format 5 don't have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<String>,
    pub rests_on: BTreeSet<NodeId>,
    /// The board position its author had read. When a proposal is accepted and nothing it touches
    /// changed since, the position just before.
    pub written_from: Seq,
    /// Set once a person changes it. Empty again when they write exactly the fixed sentence.
    pub edited_by: Option<UserId>,
    /// When the text last changed.
    pub content_seq: Seq,
}
