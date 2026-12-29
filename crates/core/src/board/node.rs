use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{
    Actor, Amount, DependencyId, ElementId, FileId, NodeId, Place, ProblemId, RunId, Seq, Stamp,
    Verification, Visibility,
};
use crate::{FailureCode, Millis, PhaseKind, TimeWindow};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Node {
    pub id: NodeId,
    pub added: Stamp,
    /// The author of the accepted proposal.
    pub suggested_by: Option<Actor>,
    /// None for evidence only.
    pub home: Option<Home>,
    pub visibility: Visibility<NodeContent>,
    /// Of the content below.
    pub verified: Option<Verification>,
    /// Whether a person ever checked it, as they do before publishing. An edit or an undo doesn't
    /// clear this, and an AI or algorithm can't remove the item any more.
    pub was_checked: bool,
    pub content: NodeContent,
    /// When the content last changed.
    pub content_seq: Seq,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Home {
    pub problem: ProblemId,
    /// Relative to the problem. Empty: the board arranges the card.
    pub place: Option<Place>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct NodeContent {
    pub title: String,
    pub body: String,
    pub kind: NodeKind,
    /// What a person wrote or confirmed, so that an AI doesn't replace it. Two fields
    /// aren't listed, because they say themselves where they come from: the sentence of evidence
    /// and a time.
    pub by_person: BTreeSet<Field>,
}

/// A field of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Field {
    /// Hypothesis or root cause.
    Role,
    Title,
    Body,
    Runs,
    WouldSettle,
    LeftOut,
    Measured,
    Consequences,
    /// Of evidence.
    Run,
    /// What evidence shows.
    Shown,
    Strokes,
    /// Of a recommendation, or what was decided about an idea, also when it was reopened.
    Status,
    Answer,
    Effort,
    Values,
    /// The runs around a change.
    After,
    Before,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum NodeKind {
    Symptom {
        run: RunId,
        time: Option<ObservedTime>,
        measured: Option<Measured>,
        consequences: Vec<Consequence>,
        /// The parts of the run it was in. Empty when nobody worked them out.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        phases: Vec<SymptomPhase>,
        /// What the script calls the requests and user actions it is about. Those that failed
        /// because of it are in `consequences`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        affected: Vec<String>,
        /// What the requests that failed ended with, and those that failed because of them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        codes: Vec<FailureCode>,
        /// The time after which most of its failures were given up.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cut_off: Option<Millis>,
    },
    Evidence {
        run: Option<RunId>,
        time: Option<ObservedTime>,
        content: EvidenceContent,
        strokes: Vec<Stroke>,
        body_by: Filled,
    },
    Hypothesis {
        runs: BTreeSet<RunId>,
        status: HypothesisStatus,
        would_settle: String,
        left_out: Option<LeftOut>,
    },
    RootCause {
        runs: BTreeSet<RunId>,
        confirmed: Option<Stamp>,
        left_out: Option<LeftOut>,
    },
    Recommendation {
        status: FixStatus,
        effort: String,
        values: Vec<BeforeAfter>,
    },
    Change {
        after: Option<RunId>,
        before: Option<RunId>,
        values: Vec<BeforeAfter>,
    },
    OpenQuestion {
        /// 0 to 100, sorts the questions.
        impact: u8,
        answer: Option<Answer>,
        /// The run it is about.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run: Option<RunId>,
        /// The step of that run's script. Only algorithms know it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        element: Option<ElementId>,
    },
    Note,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum HypothesisStatus {
    Open,
    Confirmed { by: Stamp },
    RuledOut { reason: String, by: Stamp },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum FixStatus {
    Open,
    Done,
    Worked,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct BeforeAfter {
    pub what: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Answer {
    pub text: String,
    pub by: Stamp,
}

/// Who filled in a sentence, a side, a reason or a name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Filled {
    Open,
    Ai { agent: String },
    Algorithm { name: String },
    Person,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum TimeSource {
    Data,
    Human,
    InheritedFromCard,
    FileName,
    Ai,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ObservedTime {
    pub window: TimeWindow,
    pub source: TimeSource,
    /// Whether it was there during nearly all of the test. Then the window is the whole run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_test: bool,
}

/// The number on a symptom, its limit, and one value per run for the small line.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Measured {
    pub metric: String,
    pub value: Amount,
    pub limit: Option<Amount>,
    pub per_run: Vec<(RunId, Amount)>,
    /// The value without the failures in `consequences`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub without_consequences: Option<Amount>,
    /// What is normal in the same run, when no limit was broken. A client gets it, so what another
    /// run measured never goes here, only into `per_run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<Amount>,
}

/// A part of a run that a symptom was in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SymptomPhase {
    pub kind: PhaseKind,
    pub window: TimeWindow,
}

/// Results that can't be trusted. Counts only while the card is confirmed and not private.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LeftOut {
    pub run: RunId,
    pub window: TimeWindow,
}

/// Failures explained by a symptom, stacked under its card.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Consequence {
    /// None without a script.
    pub element: Option<ElementId>,
    /// What the script or the results call it. Empty in records from before format 3.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub failed_samples: u64,
    /// How many never ran because of the failure.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub skipped_samples: u64,
    pub via: Vec<DependencyId>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
fn is_zero(count: &u64) -> bool {
    *count == 0
}

/// What a piece of evidence shows. It names what to read and holds no value from it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum EvidenceContent {
    /// Shown as it is, such as a screenshot.
    File {
        file: FileId,
    },
    Drawing {
        kind: DrawingKind,
        source: Source,
    },
    Text {
        text: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DrawingKind {
    Curve,
    Log,
    Trace,
    Values,
    Bars,
    Heat,
    Plan,
    Code,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Source {
    File {
        file: FileId,
        lines: Vec<Lines>,
        columns: Vec<String>,
        window: Option<TimeWindow>,
        /// The lines drawn in red.
        highlight: Vec<Lines>,
    },
    Query {
        sql: String,
    },
}

/// A range of lines in a file, counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Lines {
    pub first: u64,
    pub last: u64,
}

/// One freehand line on a drawing.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Stroke(pub Vec<Point>);

/// In tenths of the 288 by 152 drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Point {
    pub x: u16,
    pub y: u16,
}

impl NodeKind {
    pub(super) fn time(&self) -> Option<ObservedTime> {
        match self {
            Self::Symptom { time, .. } | Self::Evidence { time, .. } => *time,
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Timestamp, UserId};

    #[test]
    fn a_node_reads_back_as_written() {
        let text = r#"{
            "id": "00000000-0000-0000-0000-000000000001",
            "added": {
                "by": {"type": "person", "user": "00000000-0000-0000-0000-000000000002"},
                "at": 1000,
                "seq": 3
            },
            "suggested_by": null,
            "home": {"problem": "00000000-0000-0000-0000-000000000003", "place": {"x": -4, "y": 8}},
            "visibility": {"level": "internal"},
            "verified": null,
            "was_checked": false,
            "content": {
                "title": "Checkout is slow",
                "body": "",
                "kind": {
                    "type": "symptom",
                    "run": "00000000-0000-0000-0000-000000000004",
                    "time": {"window": {"start": 1, "end": 2}, "source": "data"},
                    "measured": {
                        "metric": "p95",
                        "value": {"type": "time", "millis": 4200},
                        "limit": null,
                        "per_run": [
                            ["00000000-0000-0000-0000-000000000004", {"type": "share", "ratio": 5000}]
                        ]
                    },
                    "consequences": []
                },
                "by_person": ["title"]
            },
            "content_seq": 3
        }"#;
        let run = RunId(4);
        let at = Timestamp::from_millis;
        let node = Node {
            id: NodeId(1),
            added: Stamp {
                by: Actor::Person { user: UserId(2) },
                at: at(1000),
                seq: Seq(3),
            },
            suggested_by: None,
            home: Some(Home {
                problem: ProblemId(3),
                place: Some(Place { x: -4, y: 8 }),
            }),
            visibility: Visibility::Internal,
            verified: None,
            was_checked: false,
            content: NodeContent {
                title: "Checkout is slow".to_owned(),
                body: String::new(),
                kind: NodeKind::Symptom {
                    run,
                    time: Some(ObservedTime {
                        window: TimeWindow::new(at(1), at(2)).unwrap(),
                        source: TimeSource::Data,
                        whole_test: false,
                    }),
                    measured: Some(Measured {
                        metric: "p95".to_owned(),
                        value: Amount::Time {
                            millis: crate::Millis(4200),
                        },
                        limit: None,
                        per_run: vec![(
                            run,
                            Amount::Share {
                                ratio: crate::Ratio::new(5000).unwrap(),
                            },
                        )],
                        without_consequences: None,
                        normal: None,
                    }),
                    consequences: Vec::new(),
                    phases: Vec::new(),
                    affected: Vec::new(),
                    codes: Vec::new(),
                    cut_off: None,
                },
                by_person: [Field::Title].into(),
            },
            content_seq: Seq(3),
        };
        assert_eq!(serde_json::from_str::<Node>(text).unwrap(), node);
        assert_eq!(
            serde_json::to_value(&node).unwrap(),
            serde_json::from_str::<serde_json::Value>(text).unwrap()
        );
    }
}
