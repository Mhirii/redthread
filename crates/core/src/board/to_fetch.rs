//! Which data is worth getting, from when to when, and why. It is worked out anew each time, so a
//! row goes away with its reason.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::describe::symptoms_of;
use super::{
    Actor, Board, FileId, HypothesisStatus, LinkKind, Node, NodeId, NodeKind, Op, ProposalId,
    ProposalStatus, RunId,
};
use crate::{TimeWindow, Timestamp};

/// Added on both sides of the time of a symptom: what caused it often began before.
const AROUND: i64 = 5 * 60 * 1000;

/// What is known of a run and its files.
#[derive(Clone, Debug)]
pub struct KnownRun {
    pub run: RunId,
    /// `None` without results.
    pub window: Option<TimeWindow>,
    pub is_baseline: bool,
    pub has_log: bool,
    /// The files with curves, and the time each covers.
    pub metrics: Vec<(FileId, TimeWindow)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Wanted {
    /// As a card says it.
    Text {
        text: String,
    },
    ServerMetrics,
    LoadGeneratorLog,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Why {
    /// It would settle this hypothesis.
    Hypothesis {
        card: NodeId,
        title: String,
    },
    /// The same, and nobody said yes or no to it yet.
    Suggested {
        suggestion: ProposalId,
        title: String,
    },
    Question {
        card: NodeId,
        title: String,
    },
    /// Nothing says yet what may have caused it.
    NoCauseYet {
        card: NodeId,
        title: String,
    },
    /// Without it nobody knows whether the load generator had problems.
    LoadGenerator,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Compare {
    pub run: RunId,
    pub window: TimeWindow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToFetch {
    pub fetch: Wanted,
    pub run: Option<RunId>,
    pub window: Option<TimeWindow>,
    /// Just as long, right before it, or the same part of the baseline. Something else can have been
    /// wrong then.
    pub compare: Option<Compare>,
    pub why: Vec<Why>,
    /// Files of metrics that are there already and cover all of the time.
    pub already_here: Vec<FileId>,
    #[serde(skip)]
    impact: u8,
}

impl ToFetch {
    fn new(fetch: Wanted, run: Option<RunId>, window: Option<TimeWindow>, why: Why) -> Self {
        Self {
            fetch,
            run,
            window,
            compare: None,
            why: vec![why],
            already_here: Vec::new(),
            impact: 0,
        }
    }

    fn ideas(&self) -> usize {
        let is_idea = |it: &&Why| matches!(it, Why::Hypothesis { .. } | Why::Suggested { .. });
        self.why.iter().filter(is_idea).count()
    }
}

/// `board` is already only what its reader sees, and the reader isn't a client.
pub fn to_fetch(board: &Board, runs: &[KnownRun]) -> Vec<ToFetch> {
    let known: BTreeMap<RunId, &KnownRun> = runs.iter().map(|it| (it.run, it)).collect();
    let mut rows = Vec::new();
    // The symptoms that something may have caused.
    let mut explained: BTreeSet<NodeId> = BTreeSet::new();
    for link in board.links().values() {
        let from = board.nodes().get(&link.from).map(|it| &it.content.kind);
        let is_ruled_out = matches!(
            from,
            Some(NodeKind::Hypothesis {
                status: HypothesisStatus::RuledOut { .. },
                ..
            })
        );
        if link.content.kind == LinkKind::Causes && !is_ruled_out {
            explained.insert(link.to);
        }
    }

    for node in board.nodes().values() {
        let title = node.content.title.clone();
        match &node.content.kind {
            NodeKind::Hypothesis {
                status: HypothesisStatus::Open,
                would_settle,
                runs,
                ..
            } => {
                let why = Why::Hypothesis {
                    card: node.id,
                    title,
                };
                let symptoms = symptoms_of(board, &[], node.id);
                add_idea(
                    &mut rows,
                    board,
                    &known,
                    would_settle,
                    runs,
                    &symptoms,
                    &why,
                );
            }
            NodeKind::OpenQuestion {
                answer: None,
                impact,
                run,
                ..
            } if !is_by_an_algorithm(node) => {
                let text = title.clone();
                let why = Why::Question {
                    card: node.id,
                    title,
                };
                let mut row = ToFetch::new(Wanted::Text { text }, *run, None, why);
                row.impact = *impact;
                rows.push(row);
            }
            _ => {}
        }
    }

    for proposal in board.proposals().values() {
        if proposal.status != ProposalStatus::Pending {
            continue;
        }
        let causes = proposal.ops.iter().filter_map(|op| match op {
            Op::AddLink {
                from, to, content, ..
            } if content.kind == LinkKind::Causes => Some((*from, *to)),
            _ => None,
        });
        let causes: Vec<_> = causes.collect();
        explained.extend(causes.iter().map(|(_, to)| *to));
        for op in &proposal.ops {
            if let Op::AddNode { id, content, .. } = op
                && let NodeKind::Hypothesis {
                    status: HypothesisStatus::Open,
                    would_settle,
                    runs,
                    ..
                } = &content.kind
            {
                let why = Why::Suggested {
                    suggestion: proposal.id,
                    title: content.title.clone(),
                };
                let symptoms = symptoms_of(board, &causes, *id);
                add_idea(
                    &mut rows,
                    board,
                    &known,
                    would_settle,
                    runs,
                    &symptoms,
                    &why,
                );
            }
        }
    }

    for node in board.nodes().values() {
        let NodeKind::Symptom { run, .. } = &node.content.kind else {
            continue;
        };
        let window = around(node, known.get(run).copied());
        let has_metrics = window.is_some_and(|window| !covering(&known, *run, window).is_empty());
        if explained.contains(&node.id) || has_metrics {
            continue;
        }
        let why = Why::NoCauseYet {
            card: node.id,
            title: node.content.title.clone(),
        };
        rows.push(ToFetch::new(Wanted::ServerMetrics, Some(*run), window, why));
    }
    for run in runs.iter().filter(|it| !it.has_log) {
        let why = Why::LoadGenerator;
        let log = Wanted::LoadGeneratorLog;
        rows.push(ToFetch::new(log, Some(run.run), run.window, why));
    }

    let mut rows = merged(rows);
    let baseline = runs.iter().find(|it| it.is_baseline);
    for row in &mut rows {
        if let (Some(run), Some(window)) = (row.run, row.window)
            && row.fetch != Wanted::LoadGeneratorLog
        {
            row.already_here = covering(&known, run, window);
            row.compare = compare(known.get(&run).copied(), baseline, window);
        }
    }
    rows.sort_by_key(|row| {
        (
            std::cmp::Reverse((row.ideas(), row.impact)),
            // One without a time comes last.
            row.window.is_none(),
            row.window,
        )
    });
    rows
}

/// One for each run that it had a symptom in, or was thought of for.
fn add_idea(
    rows: &mut Vec<ToFetch>,
    board: &Board,
    known: &BTreeMap<RunId, &KnownRun>,
    would_settle: &str,
    runs: &BTreeSet<RunId>,
    symptoms: &BTreeSet<NodeId>,
    why: &Why,
) {
    let text = would_settle.trim();
    if text.is_empty() {
        return;
    }
    let mut times: BTreeMap<RunId, Option<TimeWindow>> = BTreeMap::new();
    for node in symptoms.iter().filter_map(|id| board.nodes().get(id)) {
        if let NodeKind::Symptom { run, .. } = &node.content.kind {
            let window = around(node, known.get(run).copied());
            let time = times.entry(*run).or_default();
            *time = both(*time, window);
        }
    }
    if times.is_empty() {
        times.extend(runs.iter().map(|run| (*run, None)));
    }
    let fetch = || Wanted::Text {
        text: text.to_owned(),
    };
    if times.is_empty() {
        rows.push(ToFetch::new(fetch(), None, None, why.clone()));
    }
    for (run, window) in times {
        rows.push(ToFetch::new(fetch(), Some(run), window, why.clone()));
    }
}

/// One that a rule asked, such as about a gap in the script, isn't about data to fetch.
fn is_by_an_algorithm(node: &Node) -> bool {
    let author = node.suggested_by.as_ref().unwrap_or(&node.added.by);
    matches!(author, Actor::Algorithm { .. })
}

/// The time of a symptom and what is around it, inside its run.
fn around(node: &Node, run: Option<&KnownRun>) -> Option<TimeWindow> {
    let NodeKind::Symptom { time, .. } = &node.content.kind else {
        return None;
    };
    let window = time.as_ref()?.window;
    let (mut start, mut end) = (moved(window.start(), -AROUND), moved(window.end(), AROUND));
    if let Some(run) = run.and_then(|it| it.window) {
        start = start.clamp(run.start(), run.end());
        end = end.clamp(run.start(), run.end());
    }
    TimeWindow::new(start, end).ok()
}

fn moved(at: Timestamp, by: i64) -> Timestamp {
    Timestamp::from_millis(at.as_millis().saturating_add(by))
}

fn both(one: Option<TimeWindow>, other: Option<TimeWindow>) -> Option<TimeWindow> {
    let (Some(one), Some(other)) = (one, other) else {
        return one.or(other);
    };
    let (start, end) = (one.start().min(other.start()), one.end().max(other.end()));
    TimeWindow::new(start, end).ok()
}

/// Rows with the same thing to fetch in the same run become one.
fn merged(rows: Vec<ToFetch>) -> Vec<ToFetch> {
    let mut all: Vec<ToFetch> = Vec::new();
    for row in rows {
        let same = all
            .iter_mut()
            .find(|it| it.run == row.run && is_same(&it.fetch, &row.fetch));
        let Some(same) = same else {
            all.push(row);
            continue;
        };
        same.window = both(same.window, row.window);
        same.impact = same.impact.max(row.impact);
        same.why.extend(row.why);
    }
    all
}

fn is_same(one: &Wanted, other: &Wanted) -> bool {
    match (one, other) {
        (Wanted::Text { text: one }, Wanted::Text { text: other }) => {
            one.trim().to_lowercase() == other.trim().to_lowercase()
        }
        _ => one == other,
    }
}

fn covering(known: &BTreeMap<RunId, &KnownRun>, run: RunId, window: TimeWindow) -> Vec<FileId> {
    let files = known.get(&run).into_iter().flat_map(|it| &it.metrics);
    let covers = |time: &TimeWindow| time.start() <= window.start() && time.end() >= window.end();
    let files = files.filter(|(_, time)| covers(time));
    files.map(|(file, _)| *file).collect()
}

/// Just as long, right before it. When the run hadn't started then, the same part of the baseline.
fn compare(
    run: Option<&KnownRun>,
    baseline: Option<&KnownRun>,
    window: TimeWindow,
) -> Option<Compare> {
    let run = run?;
    let own = run.window?;
    let length = window.end().as_millis() - window.start().as_millis();
    let before = moved(window.start(), -length);
    if before >= own.start() {
        let window = TimeWindow::new(before, window.start()).ok()?;
        let run = run.run;
        return Some(Compare { run, window });
    }
    let baseline = baseline.filter(|it| it.run != run.run)?;
    let theirs = baseline.window?;
    let later = window.start().as_millis() - own.start().as_millis();
    let start = moved(theirs.start(), later);
    let end = moved(start, length);
    let window = TimeWindow::new(start, end).ok()?;
    (end <= theirs.end()).then_some(Compare {
        run: baseline.run,
        window,
    })
}
