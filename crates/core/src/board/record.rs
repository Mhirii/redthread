use serde::{Deserialize, Serialize};

use super::{
    Actor, BatchId, CampaignId, Home, ItemId, Level, Link, LinkContent, LinkId, Node, NodeContent,
    NodeId, Op, Paragraph, ParagraphId, Place, Problem, ProblemId, ProblemName, Proposal,
    ProposalId, Seq, Verification,
};
use crate::Timestamp;

/// The version of the stored format. Any change to the format raises it.
pub const FORMAT: u32 = 5;

/// One entry of a campaign's log, which is only ever added to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct OpRecord {
    pub format: u32,
    pub campaign: CampaignId,
    pub seq: Seq,
    pub at: Timestamp,
    pub actor: Actor,
    /// One action by a person, undone in one step.
    pub batch: BatchId,
    pub batch_kind: BatchKind,
    pub from_proposal: Option<ProposalId>,
    pub op: Op,
    /// What the op replaced, for undo. Never leaves the server.
    #[cfg_attr(test, ts(skip))]
    pub before: Vec<Part>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum BatchKind {
    Change,
    Undo { of: BatchId },
    Redo { of: BatchId },
}

/// One touched part of an item, as it was. An empty `was` for a whole item means it didn't exist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Problem {
        id: ProblemId,
        was: Option<Problem>,
    },
    ProblemName {
        id: ProblemId,
        was: ProblemName,
        verified: Option<Verification>,
    },
    ProblemPlace {
        id: ProblemId,
        was: Option<Place>,
    },
    Node {
        id: NodeId,
        was: Option<Box<Node>>,
    },
    NodeContent {
        id: NodeId,
        was: NodeContent,
        verified: Option<Verification>,
    },
    NodeHome {
        id: NodeId,
        was: Home,
    },
    NodeLevel {
        id: NodeId,
        was: Level,
    },
    Link {
        id: LinkId,
        was: Option<Box<Link>>,
    },
    LinkContent {
        id: LinkId,
        was: LinkContent,
        verified: Option<Verification>,
    },
    LinkLevel {
        id: LinkId,
        was: Level,
    },
    Verified {
        item: ItemId,
        was: Option<Verification>,
    },
    Paragraph {
        id: ParagraphId,
        was: Option<Paragraph>,
    },
    Proposal {
        id: ProposalId,
        was: Box<Proposal>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::UserId;

    #[test]
    fn a_record_reads_back_as_written() {
        let text = r#"{
            "format": 5,
            "campaign": "00000000-0000-0000-0000-000000000001",
            "seq": 7,
            "at": 1000,
            "actor": {
                "type": "algorithm",
                "name": "sla",
                "version": "1",
                "started_by": null
            },
            "batch": "00000000-0000-0000-0000-000000000002",
            "batch_kind": {"type": "undo", "of": "00000000-0000-0000-0000-000000000003"},
            "from_proposal": null,
            "op": {"type": "set_level", "item": {"type": "node", "id": "00000000-0000-0000-0000-000000000004"}, "level": "private"},
            "before": [
                {"type": "node_level", "id": "00000000-0000-0000-0000-000000000004", "was": "internal"},
                {"type": "verified", "item": {"type": "link", "id": "00000000-0000-0000-0000-000000000005"}, "was": {"by": "00000000-0000-0000-0000-000000000006", "at": 500}}
            ]
        }"#;
        let record = OpRecord {
            format: FORMAT,
            campaign: CampaignId(1),
            seq: Seq(7),
            at: Timestamp::from_millis(1000),
            actor: Actor::Algorithm {
                name: "sla".to_owned(),
                version: "1".to_owned(),
                started_by: None,
            },
            batch: BatchId(2),
            batch_kind: BatchKind::Undo { of: BatchId(3) },
            from_proposal: None,
            op: Op::SetLevel {
                item: ItemId::Node(NodeId(4)),
                level: Level::Private,
            },
            before: vec![
                Part::NodeLevel {
                    id: NodeId(4),
                    was: Level::Internal,
                },
                Part::Verified {
                    item: ItemId::Link(LinkId(5)),
                    was: Some(Verification {
                        by: UserId(6),
                        at: Timestamp::from_millis(500),
                    }),
                },
            ],
        };
        assert_eq!(serde_json::from_str::<OpRecord>(text).unwrap(), record);
        assert_eq!(
            serde_json::to_value(&record).unwrap(),
            serde_json::from_str::<serde_json::Value>(text).unwrap()
        );
    }

    #[test]
    fn an_op_is_named_as_it_is_stored() {
        for op in [
            Op::RemoveNode { id: NodeId(1) },
            Op::MergeProblems {
                from: ProblemId(1),
                into: ProblemId(2),
            },
            Op::Restore { parts: Vec::new() },
        ] {
            assert_eq!(serde_json::to_value(&op).unwrap()["type"], op.name());
        }
    }
}
