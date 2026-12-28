use serde::{Deserialize, Serialize};

use super::{Actor, Filled, LinkId, NodeId, Seq, Stamp, Verification, Visibility};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum LinkKind {
    Supports,
    Contradicts,
    /// Evidence that takes no side.
    About,
    Causes,
    Fixes,
    Answers,
    Recurs,
    Affects,
    /// What a card says depends on the answer to a question.
    Needs,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Link {
    pub id: LinkId,
    pub added: Stamp,
    /// The author of the accepted proposal.
    pub suggested_by: Option<Actor>,
    pub from: NodeId,
    pub to: NodeId,
    pub visibility: Visibility<LinkContent>,
    /// Of the content below.
    pub verified: Option<Verification>,
    /// Whether a person ever checked it, as they do before publishing. An edit or an undo doesn't
    /// clear this, and an AI or algorithm can't remove the item any more.
    pub was_checked: bool,
    pub content: LinkContent,
    /// When the content last changed.
    pub content_seq: Seq,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LinkContent {
    pub kind: LinkKind,
    pub rationale: String,
    pub rationale_by: Filled,
    pub side_by: Filled,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Timestamp, UserId};

    #[test]
    fn a_link_reads_back_as_written() {
        let text = r#"{
            "id": "00000000-0000-0000-0000-000000000001",
            "added": {
                "by": {
                    "type": "agent",
                    "name": "claude",
                    "on_behalf_of": "00000000-0000-0000-0000-000000000002"
                },
                "at": 1000,
                "seq": 5
            },
            "suggested_by": null,
            "from": "00000000-0000-0000-0000-000000000003",
            "to": "00000000-0000-0000-0000-000000000004",
            "visibility": {
                "level": "public",
                "shown": {"kind": "causes", "rationale": "", "rationale_by": {"type": "open"}, "side_by": {"type": "open"}},
                "verified": {"by": "00000000-0000-0000-0000-000000000002", "at": 2000}
            },
            "verified": null,
            "was_checked": true,
            "content": {
                "kind": "causes",
                "rationale": "The pool ran out",
                "rationale_by": {"type": "person"},
                "side_by": {"type": "ai", "agent": "claude"}
            },
            "content_seq": 6
        }"#;
        let link = Link {
            id: LinkId(1),
            added: Stamp {
                by: Actor::Agent {
                    name: "claude".to_owned(),
                    model: None,
                    on_behalf_of: UserId(2),
                },
                at: Timestamp::from_millis(1000),
                seq: Seq(5),
            },
            suggested_by: None,
            from: NodeId(3),
            to: NodeId(4),
            visibility: Visibility::Public {
                shown: LinkContent {
                    kind: LinkKind::Causes,
                    rationale: String::new(),
                    rationale_by: Filled::Open,
                    side_by: Filled::Open,
                },
                verified: Verification {
                    by: UserId(2),
                    at: Timestamp::from_millis(2000),
                },
            },
            verified: None,
            was_checked: true,
            content: LinkContent {
                kind: LinkKind::Causes,
                rationale: "The pool ran out".to_owned(),
                rationale_by: Filled::Person,
                side_by: Filled::Ai {
                    agent: "claude".to_owned(),
                },
            },
            content_seq: Seq(6),
        };
        assert_eq!(serde_json::from_str::<Link>(text).unwrap(), link);
        assert_eq!(
            serde_json::to_value(&link).unwrap(),
            serde_json::from_str::<serde_json::Value>(text).unwrap()
        );
    }
}
