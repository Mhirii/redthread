//! What a change names that isn't on the board. `core` can't tell whether it exists.

use std::collections::BTreeSet;

use super::{EvidenceContent, FileId, NodeKind, Op, RunId, Section, Source};

/// Runs, files and parts of a script that a change names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outside {
    pub runs: BTreeSet<RunId>,
    pub files: BTreeSet<FileId>,
    /// Whether it names a part of a script, or the phases of a run. Only algorithms know those.
    pub script: bool,
}

impl Op {
    /// Also of what a suggestion holds.
    pub fn outside(&self) -> Outside {
        let mut found = Outside::default();
        found.add_op(self);
        found
    }
}

impl Outside {
    fn add_op(&mut self, op: &Op) {
        match op {
            Op::AddNode { content, .. } => self.add_kind(&content.kind),
            Op::SetRuns { runs, .. } => self.runs.extend(runs),
            Op::SetLeftOut { left_out, .. } => {
                self.runs.extend(left_out.map(|left_out| left_out.run));
            }
            Op::SetFindings {
                id: _,
                measured,
                consequences,
                time: _,
                phases,
                affected,
            } => {
                let measured = measured.iter().flat_map(|measured| &measured.per_run);
                self.runs.extend(measured.map(|(run, _)| run));
                self.script |= !consequences.is_empty();
                self.script |= phases.is_some() || affected.is_some();
            }
            Op::SetEvidence { run, content, .. } => {
                self.runs.extend(run);
                self.add_evidence(content);
            }
            Op::SetChange { after, before, .. } => {
                self.runs.extend(after.iter().chain(before));
            }
            Op::Propose { ops, .. } => ops.iter().for_each(|op| self.add_op(op)),
            Op::WriteParagraph { section, .. } => {
                if let Section::Results { run, .. } = section {
                    self.runs.insert(*run);
                }
            }
            Op::AddProblem { .. }
            | Op::RenameProblem { .. }
            | Op::PlaceProblem { .. }
            | Op::MergeProblems { .. }
            | Op::EditNode { .. }
            | Op::MoveNode { .. }
            | Op::RemoveNode { .. }
            | Op::SetHypothesis { .. }
            | Op::SetCause { .. }
            | Op::SetRole { .. }
            | Op::SetWouldSettle { .. }
            | Op::SetTime { .. }
            | Op::SetRecommendation { .. }
            | Op::AnswerQuestion { .. }
            | Op::AddLink { .. }
            | Op::EditLink { .. }
            | Op::SetSide { .. }
            | Op::RemoveLink { .. }
            | Op::Verify { .. }
            | Op::Publish { .. }
            | Op::SetLevel { .. }
            | Op::DecideProposal { .. }
            | Op::WithdrawProposal { .. }
            | Op::ExplainNo { .. }
            | Op::RemoveParagraph { .. }
            // Nobody sends one: `change` refuses it.
            | Op::Restore { .. } => {}
        }
    }

    fn add_kind(&mut self, kind: &NodeKind) {
        match kind {
            NodeKind::Symptom {
                run,
                time: _,
                measured,
                consequences,
                phases,
                affected,
                codes: _,
                cut_off: _,
            } => {
                self.runs.insert(*run);
                let measured = measured.iter().flat_map(|measured| &measured.per_run);
                self.runs.extend(measured.map(|(run, _)| run));
                self.script |= !consequences.is_empty();
                self.script |= !phases.is_empty() || !affected.is_empty();
            }
            NodeKind::Evidence { run, content, .. } => {
                self.runs.extend(run);
                self.add_evidence(content);
            }
            NodeKind::Hypothesis { runs, left_out, .. }
            | NodeKind::RootCause { runs, left_out, .. } => {
                self.runs.extend(runs);
                self.runs.extend(left_out.map(|left_out| left_out.run));
            }
            NodeKind::Change { after, before, .. } => {
                self.runs.extend(after.iter().chain(before));
            }
            NodeKind::OpenQuestion {
                impact: _,
                answer: _,
                run,
                element,
            } => {
                self.runs.extend(run);
                self.script |= element.is_some();
            }
            NodeKind::Recommendation { .. } | NodeKind::Note => {}
        }
    }

    fn add_evidence(&mut self, content: &EvidenceContent) {
        match content {
            EvidenceContent::File { file }
            | EvidenceContent::Drawing {
                source: Source::File { file, .. },
                ..
            } => {
                self.files.insert(*file);
            }
            EvidenceContent::Drawing {
                source: Source::Query { .. },
                ..
            }
            | EvidenceContent::Text { .. } => {}
        }
    }
}
