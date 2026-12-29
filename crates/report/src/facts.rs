use std::collections::BTreeSet;

use jiff::tz::TimeZone;
use redthread_core::{
    AnalysisResult, Board, NodeId, NodeKind, Outcome, ReportVersion, RunId, RunKind, SampleOf,
    ScenarioPoint, Slas, TimeWindow,
};

use crate::findings::findings;
use crate::names::Names;
use crate::numbers::Clock;
use crate::results::results;
use crate::summary::{how_we_tested, summary};
use crate::verdict::Verdict;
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
    /// By its log, so much went wrong with the load generator that the result says nothing about
    /// the application.
    pub load_generator_decides: bool,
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

/// So many points at the end of a run can hold fewer samples than usual because it stops.
const MOST_THIN: usize = 3;

/// Two times the median of the samples in the ten points before those at the end. `None` for a run
/// that is too short to tell.
fn twice_the_usual(points: &[ScenarioPoint]) -> Option<u64> {
    let (_, before) = points[..points.len().checked_sub(MOST_THIN)?].split_last_chunk::<10>()?;
    let mut samples = before.map(|it| it.samples);
    samples.sort_unstable();
    Some(samples[4] + samples[5])
}

impl ReportRun {
    pub(crate) fn called(&self, words: &Words) -> String {
        let number = self.number.to_string();
        let unnamed = || fill(&words.runs.unnamed, &[("number", &number)]);
        self.name.clone().unwrap_or_else(unnamed)
    }

    /// Its results say nothing about the application, by its log or by what failed.
    pub(crate) fn is_spoiled(&self) -> bool {
        self.load_generator_decides || self.result.own_failures_decide
    }

    /// `None` when nothing ran.
    pub(crate) fn window(&self) -> Option<TimeWindow> {
        let phases = &self.result.phases;
        let (first, last) = (phases.first()?, phases.last()?);
        TimeWindow::new(first.phase.window.start(), last.phase.window.end()).ok()
    }

    /// What a chart draws of it. The response time ends before the last points when those hold only
    /// what still ran as the test stopped, because that is mostly what is slow, or only what is
    /// quick when each user finishes its last round.
    pub(crate) fn drawn(&self, points: &[ScenarioPoint]) -> Vec<ScenarioPoint> {
        let mut points = points.to_vec();
        let last = points.iter().rposition(|it| it.average.is_some());
        let Some(last @ 1..) = last else {
            return points;
        };
        let (before, end) = (points[last - 1], points[last]);
        let end = end.at.as_millis() * 2 - before.at.as_millis();
        let ends_inside = self.window().is_some_and(|it| it.end().as_millis() < end);
        let usual = twice_the_usual(&points[..=last]);
        let thin = points[..=last].iter().rev().take(MOST_THIN);
        let thin = match usual {
            // Less than 80 %.
            Some(twice) => thin.take_while(|it| it.samples * 10 < twice * 4).count(),
            None => usize::from(points[last].samples * 2 < before.samples),
        };
        for point in &mut points[last + 1 - thin.max(usize::from(ends_inside))..] {
            point.average = None;
        }
        points
    }

    /// The most at one time. 0 when the results don't say.
    pub(crate) fn users(&self) -> u64 {
        let users = self.result.phases.iter().map(|it| it.phase.users);
        users.max().unwrap_or_default()
    }

    fn broke_a_limit(&self) -> bool {
        let judged = self.result.judged.iter();
        let mut verdicts = judged.flat_map(|it| &it.verdicts.verdicts);
        verdicts.any(|it| it.run.outcome == Outcome::Broken)
    }
}

/// The runs that broke a limit, those that a finding is about, the baseline and the latest one, which
/// says whether a fix helped. All of them when there is only the latest.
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
    let mut matters: BTreeSet<RunId> = matters.map(|it| it.id).collect();
    if matters.is_empty() {
        return runs.to_vec();
    }
    // Files can be added in any order, so its number doesn't say when it ran.
    let latest = runs
        .iter()
        .max_by_key(|it| (it.window().map(|it| it.end()), it.number));
    matters.extend(latest.map(|it| it.id));
    let kept = runs.iter().filter(|it| matters.contains(&it.id));
    kept.cloned().collect()
}

/// What the page says about a run beside its sentences.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunFacts {
    pub id: RunId,
    pub name: String,
    /// `None` when nothing ran.
    pub window: Option<TimeWindow>,
    /// The most at one time. 0 when the results don't say.
    pub users: u64,
    /// How many requests and user actions broke a limit. `None` without limits, and when it can't
    /// be judged.
    pub over: Option<usize>,
    /// There are limits, but nobody can say whether they were met.
    pub cannot_be_judged: bool,
    /// Not in any number, because a confirmed card says so.
    pub left_out: Vec<TimeWindow>,
    pub lines: Vec<RunLines>,
}

/// What a chart draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunLines {
    /// `None` for the whole run.
    pub scenario: Option<String>,
    pub points: Vec<ScenarioPoint>,
}

impl RunFacts {
    pub fn of(run: &ReportRun, facts: &Facts, words: &Words) -> Self {
        let cannot_be_judged = Verdict::of(run, facts).cannot_be_judged();
        let judged = run.result.judged.as_ref();
        let judged = judged.filter(|_| !cannot_be_judged);
        let over = judged.map(|it| {
            let broken = it.verdicts.verdicts.iter();
            let broken = broken.filter(|it| it.run.outcome == Outcome::Broken);
            broken.map(|it| it.element).collect::<BTreeSet<_>>().len()
        });
        let lines = run.result.scenarios.iter().map(|it| RunLines {
            scenario: it.name.clone(),
            points: run.drawn(&it.points),
        });
        Self {
            id: run.id,
            name: run.called(words),
            window: run.window(),
            users: run.users(),
            over,
            cannot_be_judged,
            left_out: run.result.left_out.clone(),
            lines: lines.collect(),
        }
    }
}

/// A limit that is broken, and that no finding is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WithoutCause {
    /// Of the request or user action.
    pub name: String,
    /// The symptom that shows it.
    pub card: Option<NodeId>,
}

/// Each name once, in the order of the runs.
pub fn without_cause(sight: &Sight, runs: &[ReportRun], words: &Words) -> Vec<WithoutCause> {
    let explained = explained(sight, runs);
    let mut found: Vec<WithoutCause> = Vec::new();
    for run in runs {
        let names = Names::of(&run.result);
        let verdicts = run
            .result
            .judged
            .iter()
            .flat_map(|it| &it.verdicts.verdicts);
        for (at, verdict) in verdicts.enumerate() {
            let of = SampleOf::Element(verdict.element);
            let Some(name) = names.clear(&of, &words.report.written.results.within) else {
                continue;
            };
            let is_known = found.iter().any(|it| it.name == name);
            let is_open =
                verdict.run.outcome == Outcome::Broken && !explained.contains(&(run.id, at));
            if is_known || !is_open {
                continue;
            }
            let mut nodes = sight.board.nodes().values();
            let card = nodes.find(|node| {
                about(&node.content.kind, run.id)
                    .is_some_and(|about| names.is_about(verdict.element, &about))
            });
            let card = card.map(|it| it.id);
            found.push(WithoutCause { name, card });
        }
    }
    found
}

/// The names that a symptom of this run is about. `None` for any other card.
fn about(kind: &NodeKind, of: RunId) -> Option<BTreeSet<&String>> {
    let NodeKind::Symptom {
        run,
        affected,
        consequences,
        ..
    } = kind
    else {
        return None;
    };
    let failed = consequences.iter().map(|it| &it.name);
    (*run == of).then(|| affected.iter().chain(failed).collect())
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
