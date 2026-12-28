use std::collections::BTreeSet;

use jiff::tz::TimeZone;
use redthread_core::{
    AnalysisResult, Board, NodeId, NodeKind, Outcome, ReportVersion, RunId, RunKind, Slas,
    TimeWindow,
};

use crate::findings::findings;
use crate::names::Names;
use crate::numbers::Clock;
use crate::results::results;
use crate::summary::{how_we_tested, summary};
use crate::words::fill;
use crate::{Report, Sight, Words};

/// A run with results.
#[derive(Clone, Debug)]
pub struct ReportRun {
    pub id: RunId,
    pub name: Option<String>,
    /// Its place in the campaign, for one without a name.
    pub number: i32,
    pub kind: Option<RunKind>,
    pub result: AnalysisResult,
}

/// Everything a report is written from.
#[derive(Clone, Copy, Debug)]
pub struct Facts<'a> {
    pub project: &'a str,
    pub campaign: &'a str,
    pub sight: &'a Sight,
    /// In their order. The report says nothing about others.
    pub runs: &'a [ReportRun],
    /// Once a person confirmed them.
    pub limits: Option<&'a Slas>,
    /// The version of our calculation.
    pub calculation: i32,
    pub zone: &'a TimeZone,
}

pub fn write(facts: &Facts, words: &Words) -> Report {
    let mut sections = vec![summary(facts, words), how_we_tested(facts, words)];
    sections.extend(results(facts, words));
    sections.extend(findings(facts, words));
    Report {
        title: facts.campaign.to_owned(),
        about: fill(&words.report.written.about, &[("project", facts.project)]),
        sections,
    }
}

impl Facts<'_> {
    pub(crate) fn clock(&self) -> Clock<'_> {
        Clock(self.zone)
    }
}

impl ReportRun {
    pub(crate) fn called(&self, words: &Words) -> String {
        let number = self.number.to_string();
        let unnamed = || fill(&words.runs.unnamed, &[("number", &number)]);
        self.name.clone().unwrap_or_else(unnamed)
    }

    /// `None` when nothing ran.
    pub(crate) fn window(&self) -> Option<TimeWindow> {
        let phases = &self.result.phases;
        let (first, last) = (phases.first()?, phases.last()?);
        TimeWindow::new(first.phase.window.start(), last.phase.window.end()).ok()
    }

    fn broke_a_limit(&self) -> bool {
        let judged = self.result.judged.iter();
        let mut verdicts = judged.flat_map(|it| &it.verdicts.verdicts);
        verdicts.any(|it| it.run.outcome == Outcome::Broken)
    }
}

/// The runs that broke a limit, those that a finding is about, and the baseline. All of them when
/// that leaves none.
pub fn what_matters(runs: &[ReportRun], sight: &Sight) -> Vec<ReportRun> {
    let cards = sight.causes().flat_map(|cause| sight.chain(cause.id));
    let mut named: BTreeSet<RunId> = BTreeSet::new();
    for card in cards {
        match sight.board.nodes().get(&card).map(|it| &it.content.kind) {
            Some(NodeKind::Symptom { run, .. }) => {
                named.insert(*run);
            }
            Some(NodeKind::Hypothesis { runs, .. } | NodeKind::RootCause { runs, .. }) => {
                named.extend(runs);
            }
            _ => {}
        }
    }
    let mut baselines = runs.iter().filter(|it| it.kind == Some(RunKind::Baseline));
    let baseline = baselines.next().map(|it| it.id);
    let matters = runs
        .iter()
        .filter(|it| it.broke_a_limit() || named.contains(&it.id) || baseline == Some(it.id));
    let matters: Vec<ReportRun> = matters.cloned().collect();
    if matters.is_empty() {
        runs.to_vec()
    } else {
        matters
    }
}

/// What the file for us explains and the one for the client doesn't. Private cards count in
/// neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unexplained {
    pub causes: usize,
    pub limits: usize,
}

impl Unexplained {
    pub fn new(board: &Board, runs: &[ReportRun]) -> Self {
        Self::between(
            &Sight::new(board, ReportVersion::Internal),
            &Sight::new(board, ReportVersion::Client),
            runs,
        )
    }

    pub fn between(ours: &Sight, theirs: &Sight, runs: &[ReportRun]) -> Self {
        let causes =
            |sight: &Sight| -> BTreeSet<NodeId> { sight.causes().map(|it| it.id).collect() };
        let (known, told) = (explained(ours, runs), explained(theirs, runs));
        Self {
            causes: causes(ours).difference(&causes(theirs)).count(),
            limits: known.difference(&told).count(),
        }
    }
}

/// The broken limits that a finding is about, by the run and the place among its verdicts.
fn explained(sight: &Sight, runs: &[ReportRun]) -> BTreeSet<(RunId, usize)> {
    let cards = sight.causes().flat_map(|cause| sight.chain(cause.id));
    let cards: BTreeSet<NodeId> = cards.collect();
    let mut found = BTreeSet::new();
    for card in cards {
        let node = sight.board.nodes().get(&card);
        let Some(NodeKind::Symptom {
            run,
            affected,
            consequences,
            ..
        }) = node.map(|it| &it.content.kind)
        else {
            continue;
        };
        let failed = consequences.iter().map(|it| &it.name);
        let about: BTreeSet<&String> = affected.iter().chain(failed).collect();
        let Some(run) = runs.iter().find(|it| it.id == *run) else {
            continue;
        };
        let Some(judged) = &run.result.judged else {
            continue;
        };
        let names = Names::of(&run.result);
        for (at, verdict) in judged.verdicts.verdicts.iter().enumerate() {
            if verdict.run.outcome == Outcome::Broken && names.is_about(verdict.element, &about) {
                found.insert((run.id, at));
            }
        }
    }
    found
}
