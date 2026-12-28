//! What a person wrote or filled in, field by field. An AI can't replace any of it.

use std::collections::BTreeSet;

use super::{
    Actor, Answer, BeforeAfter, Board, Consequence, EvidenceContent, Field, Filled, FixStatus,
    HypothesisStatus, LeftOut, Link, Measured, Node, NodeContent, NodeKind, Op, Part, Problem,
    ProblemName, RunId, Stamp, Stroke, TimeSource,
};
use crate::UserId;

/// What is in a field.
#[derive(PartialEq)]
enum Value<'a> {
    Text(&'a str),
    Runs(&'a BTreeSet<RunId>),
    Run(RunId),
    LeftOut(LeftOut),
    Measured(&'a Measured),
    Consequences(&'a [Consequence]),
    Shown(&'a EvidenceContent),
    Strokes(&'a [Stroke]),
    Status(FixStatus),
    Values(&'a [BeforeAfter]),
}

impl Field {
    const ALL: [Self; 15] = [
        Self::Title,
        Self::Body,
        Self::Runs,
        Self::WouldSettle,
        Self::LeftOut,
        Self::Measured,
        Self::Consequences,
        Self::Run,
        Self::Shown,
        Self::Strokes,
        Self::Status,
        Self::Effort,
        Self::Values,
        Self::After,
        Self::Before,
    ];
}

impl NodeContent {
    /// Nothing when the field is empty, or when this kind of card has no such field.
    fn value(&self, field: Field) -> Option<Value<'_>> {
        fn text(text: &str) -> Option<Value<'_>> {
            (!text.is_empty()).then_some(Value::Text(text))
        }
        match (field, &self.kind) {
            (Field::Title, _) => text(&self.title),
            // Evidence has its own mark for this.
            (Field::Body, NodeKind::Evidence { .. }) => None,
            (Field::Body, _) => text(&self.body),
            (Field::Runs, NodeKind::Hypothesis { runs, .. } | NodeKind::RootCause { runs, .. }) => {
                Some(Value::Runs(runs))
            }
            (Field::WouldSettle, NodeKind::Hypothesis { would_settle, .. }) => text(would_settle),
            (
                Field::LeftOut,
                NodeKind::Hypothesis { left_out, .. } | NodeKind::RootCause { left_out, .. },
            ) => left_out.map(Value::LeftOut),
            (Field::Measured, NodeKind::Symptom { measured, .. }) => {
                measured.as_ref().map(Value::Measured)
            }
            (Field::Consequences, NodeKind::Symptom { consequences, .. }) => {
                (!consequences.is_empty()).then_some(Value::Consequences(consequences))
            }
            (Field::Run, NodeKind::Evidence { run, .. }) => run.map(Value::Run),
            (Field::Shown, NodeKind::Evidence { content, .. }) => Some(Value::Shown(content)),
            (Field::Strokes, NodeKind::Evidence { strokes, .. }) => {
                (!strokes.is_empty()).then_some(Value::Strokes(strokes))
            }
            (Field::Status, NodeKind::Recommendation { status, .. }) => {
                (*status != FixStatus::Open).then_some(Value::Status(*status))
            }
            (Field::Effort, NodeKind::Recommendation { effort, .. }) => text(effort),
            (
                Field::Values,
                NodeKind::Recommendation { values, .. } | NodeKind::Change { values, .. },
            ) => (!values.is_empty()).then_some(Value::Values(values)),
            (Field::After, NodeKind::Change { after, .. }) => after.map(Value::Run),
            (Field::Before, NodeKind::Change { before, .. }) => before.map(Value::Run),
            _ => None,
        }
    }

    /// Marks a new card.
    pub(super) fn mark_new(&mut self, author: &Actor) {
        self.by_person = BTreeSet::new();
        self.mark(author, &Field::ALL);
    }

    /// Marks an edited card. Saving a value again is how a person confirms it.
    pub(super) fn mark_edited(&mut self, was: &Self, author: &Actor, op: &Op) {
        let mut marks = was.by_person.clone();
        marks.retain(|field| self.value(*field) == was.value(*field));
        self.by_person = marks;
        self.mark(author, op.fields());
    }

    fn mark(&mut self, author: &Actor, fields: &[Field]) {
        if author.is_person() {
            let filled = fields
                .iter()
                .copied()
                .filter(|it| self.value(*it).is_some());
            let filled: Vec<_> = filled.collect();
            self.by_person.extend(filled);
        }
    }

    /// The person's decision about the card.
    fn decision(&self) -> Option<&Stamp> {
        match &self.kind {
            NodeKind::Hypothesis {
                status: HypothesisStatus::Confirmed { by } | HypothesisStatus::RuledOut { by, .. },
                ..
            } => Some(by),
            NodeKind::RootCause { confirmed, .. } => confirmed.as_ref(),
            _ => None,
        }
        .filter(|stamp| stamp.by.is_person())
    }

    fn answer(&self) -> Option<&Answer> {
        match &self.kind {
            NodeKind::OpenQuestion { answer, .. } => answer.as_ref(),
            _ => None,
        }
        .filter(|answer| answer.by.by.is_person())
    }

    /// What a person entered in the fields that say themselves where they come from.
    fn sentence(&self) -> Option<&str> {
        match &self.kind {
            NodeKind::Evidence {
                body_by: Filled::Person,
                ..
            } => Some(&self.body),
            _ => None,
        }
    }

    fn has_any(&self) -> bool {
        let time = self.kind.time();
        !self.by_person.is_empty()
            || self.decision().is_some()
            || self.answer().is_some()
            || self.sentence().is_some()
            || time.is_some_and(|time| time.source == TimeSource::Human)
    }

    /// Whether everything a person entered is still here, and still theirs.
    fn is_kept_in(&self, now: &Self) -> bool {
        let time = self.kind.time();
        let set_by_hand = time.is_some_and(|time| time.source == TimeSource::Human);
        let kept = |field: &Field| {
            now.by_person.contains(field) && now.value(*field) == self.value(*field)
        };
        self.by_person.iter().all(kept)
            && (self.decision().is_none() || self.decision() == now.decision())
            && (self.answer().is_none() || self.answer() == now.answer())
            && (self.sentence().is_none() || self.sentence() == now.sentence())
            && (!set_by_hand || time == now.kind.time())
    }
}

impl Op {
    /// The fields of a card it writes, except those with a mark of their own.
    fn fields(&self) -> &'static [Field] {
        match self {
            Self::EditNode { title, body, .. } => match (title, body) {
                (Some(_), Some(_)) => &[Field::Title, Field::Body],
                (Some(_), None) => &[Field::Title],
                (None, Some(_)) => &[Field::Body],
                (None, None) => &[],
            },
            Self::SetRuns { .. } => &[Field::Runs],
            Self::SetWouldSettle { .. } => &[Field::WouldSettle],
            Self::SetLeftOut { .. } => &[Field::LeftOut],
            Self::SetFindings { .. } => &[Field::Measured, Field::Consequences],
            Self::SetEvidence { .. } => &[Field::Run, Field::Shown, Field::Strokes],
            Self::SetRecommendation { .. } => &[Field::Status, Field::Effort, Field::Values],
            Self::SetChange { .. } => &[Field::After, Field::Before, Field::Values],
            _ => &[],
        }
    }
}

impl Problem {
    fn is_a_persons(&self) -> bool {
        self.name.by == Filled::Person || self.place.is_some()
    }
}

impl Node {
    fn is_a_persons(&self) -> bool {
        let made = self.suggested_by.is_none() && self.added.by.is_person();
        let placed = self.home.is_some_and(|home| home.place.is_some());
        made || placed || self.content.has_any()
    }
}

impl Link {
    fn is_a_persons(&self) -> bool {
        let made = self.suggested_by.is_none() && self.added.by.is_person();
        let content = &self.content;
        made || content.side_by == Filled::Person || content.rationale_by == Filled::Person
    }
}

/// Whether an op replaced or removed something a person entered. `part` is one thing it replaced.
/// A place on the board counts as a person's, because the board never stores its own arranging.
/// What this user can't see doesn't count, or the answer would give it away.
pub(super) fn replaces_a_persons(now: &Board, user: Option<UserId>, part: &Part) -> bool {
    let there = |link: &Link| {
        let mut ends = [link.from, link.to].into_iter();
        // An end that is gone was removed by the same op, so the user saw it.
        ends.all(|id| {
            let node = now.nodes.get(&id);
            node.is_none_or(|node| node.visibility.open_to(user))
        }) && link.visibility.open_to(user)
    };
    match part {
        Part::Problem { was, .. } => was.as_ref().is_some_and(Problem::is_a_persons),
        Part::ProblemName { id, was, .. } => {
            let name = now.problems.get(id).map(|problem| &problem.name);
            let theirs = |name: &ProblemName| name.by == Filled::Person;
            theirs(was) && name != Some(was)
        }
        Part::ProblemPlace { id, was } => {
            let place = now.problems.get(id).and_then(|problem| problem.place);
            was.is_some() && place != *was
        }
        Part::Node { was, .. } => was.as_ref().is_some_and(|node| node.is_a_persons()),
        Part::NodeContent { id, was, .. } => {
            let node = now.nodes.get(id);
            !node.is_some_and(|node| was.is_kept_in(&node.content))
        }
        Part::NodeHome { id, was } => now.nodes.get(id).is_some_and(|node| {
            was.place.is_some() && node.home != Some(*was) && node.visibility.open_to(user)
        }),
        Part::Link { was, .. } => was
            .as_ref()
            .is_some_and(|link| there(link) && link.is_a_persons()),
        Part::LinkContent { id, was, .. } => {
            let link = now.links.get(id).map(|link| &link.content);
            let side = was.side_by == Filled::Person
                && link.map(|it| (it.kind, &it.side_by)) != Some((was.kind, &was.side_by));
            let reason = was.rationale_by == Filled::Person
                && link.map(|it| (&it.rationale, &it.rationale_by))
                    != Some((&was.rationale, &was.rationale_by));
            side || reason
        }
        Part::Paragraph { was, .. } => was.as_ref().is_some_and(|it| it.edited_by.is_some()),
        // These aren't written, they are decided. `who.rs` has the rules.
        Part::NodeLevel { .. }
        | Part::LinkLevel { .. }
        | Part::Verified { .. }
        | Part::Proposal { .. } => false,
    }
}
