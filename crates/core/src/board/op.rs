use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{
    BeforeAfter, Consequence, EvidenceContent, FixStatus, Home, ItemId, LeftOut, Level,
    LinkContent, LinkId, Measured, NodeContent, NodeId, ObservedTime, ParagraphId, Part, Place,
    ProblemId, ProposalId, PublishCase, ReportVersion, RunId, Section, Seq, Stroke,
};

/// One change to a board. `core` fills in every stamp, owner and mark itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Op {
    AddProblem {
        id: ProblemId,
        name: String,
        place: Option<Place>,
    },
    RenameProblem {
        id: ProblemId,
        name: String,
    },
    PlaceProblem {
        id: ProblemId,
        place: Option<Place>,
    },
    /// Moves every card of `from` into `into`, clears their places, removes `from`.
    MergeProblems {
        from: ProblemId,
        into: ProblemId,
    },

    AddNode {
        id: NodeId,
        home: Option<Home>,
        /// Empty: the usual level for its kind.
        level: Option<Level>,
        content: NodeContent,
    },
    EditNode {
        id: NodeId,
        title: Option<String>,
        body: Option<String>,
    },
    /// Without a place, the board arranges the card again.
    MoveNode {
        id: NodeId,
        home: Home,
    },
    /// Removes its links too.
    RemoveNode {
        id: NodeId,
    },
    SetHypothesis {
        id: NodeId,
        verdict: Verdict,
    },
    SetCause {
        id: NodeId,
        confirmed: bool,
    },
    /// Hypothesis to root cause, or back. The result is open again.
    SetRole {
        id: NodeId,
        role: CardRole,
    },
    SetRuns {
        id: NodeId,
        runs: BTreeSet<RunId>,
    },
    SetWouldSettle {
        id: NodeId,
        text: String,
    },
    SetLeftOut {
        id: NodeId,
        left_out: Option<LeftOut>,
    },
    SetTime {
        id: NodeId,
        time: Option<ObservedTime>,
    },
    SetFindings {
        id: NodeId,
        measured: Option<Measured>,
        consequences: Vec<Consequence>,
    },
    SetEvidence {
        id: NodeId,
        run: Option<RunId>,
        content: EvidenceContent,
        strokes: Vec<Stroke>,
    },
    SetRecommendation {
        id: NodeId,
        status: FixStatus,
        effort: String,
        values: Vec<BeforeAfter>,
    },
    SetChange {
        id: NodeId,
        after: Option<RunId>,
        before: Option<RunId>,
        values: Vec<BeforeAfter>,
    },
    AnswerQuestion {
        id: NodeId,
        text: Option<String>,
    },

    AddLink {
        id: LinkId,
        from: NodeId,
        to: NodeId,
        level: Level,
        content: LinkContent,
    },
    EditLink {
        id: LinkId,
        rationale: String,
    },
    SetSide {
        id: LinkId,
        side: Side,
    },
    RemoveLink {
        id: LinkId,
    },

    Verify {
        item: ItemId,
    },
    Publish {
        item: ItemId,
    },
    SetLevel {
        item: ItemId,
        level: Level,
    },

    Propose {
        id: ProposalId,
        /// The board position its author had read.
        base_seq: Seq,
        ops: Vec<Op>,
        reason: String,
        publish_case: Option<PublishCase>,
    },
    DecideProposal {
        id: ProposalId,
        accepted: bool,
    },

    WriteParagraph {
        id: ParagraphId,
        /// The board position its author had read. In a proposal, the one of the proposal counts.
        base_seq: Seq,
        version: ReportVersion,
        section: Section,
        order: u32,
        text: String,
        rests_on: BTreeSet<NodeId>,
    },
    RemoveParagraph {
        id: ParagraphId,
    },

    /// Puts things back. Only undo and redo create it.
    Restore {
        #[cfg_attr(test, ts(skip))]
        parts: Vec<Part>,
    },
}

impl Op {
    /// The name it is stored under.
    pub fn name(&self) -> &'static str {
        match self {
            Self::AddProblem { .. } => "add_problem",
            Self::RenameProblem { .. } => "rename_problem",
            Self::PlaceProblem { .. } => "place_problem",
            Self::MergeProblems { .. } => "merge_problems",
            Self::AddNode { .. } => "add_node",
            Self::EditNode { .. } => "edit_node",
            Self::MoveNode { .. } => "move_node",
            Self::RemoveNode { .. } => "remove_node",
            Self::SetHypothesis { .. } => "set_hypothesis",
            Self::SetCause { .. } => "set_cause",
            Self::SetRole { .. } => "set_role",
            Self::SetRuns { .. } => "set_runs",
            Self::SetWouldSettle { .. } => "set_would_settle",
            Self::SetLeftOut { .. } => "set_left_out",
            Self::SetTime { .. } => "set_time",
            Self::SetFindings { .. } => "set_findings",
            Self::SetEvidence { .. } => "set_evidence",
            Self::SetRecommendation { .. } => "set_recommendation",
            Self::SetChange { .. } => "set_change",
            Self::AnswerQuestion { .. } => "answer_question",
            Self::AddLink { .. } => "add_link",
            Self::EditLink { .. } => "edit_link",
            Self::SetSide { .. } => "set_side",
            Self::RemoveLink { .. } => "remove_link",
            Self::Verify { .. } => "verify",
            Self::Publish { .. } => "publish",
            Self::SetLevel { .. } => "set_level",
            Self::Propose { .. } => "propose",
            Self::DecideProposal { .. } => "decide_proposal",
            Self::WriteParagraph { .. } => "write_paragraph",
            Self::RemoveParagraph { .. } => "remove_paragraph",
            Self::Restore { .. } => "restore",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Verdict {
    Open,
    Confirmed,
    RuledOut { reason: String },
}

/// What an idea is on the board. `Role` is taken by access rights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum CardRole {
    Hypothesis,
    RootCause,
}

/// Which side a piece of evidence takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Side {
    For,
    Against,
    Neither,
}
