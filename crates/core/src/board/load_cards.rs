//! Puts what went wrong with the load generator on the board, one card for each kind of problem.

use std::collections::BTreeSet;

use super::incidents::went_with_an_undo;
use super::{
    Board, DrawingKind, EvidenceContent, Filled, Home, IncidentWords, Level, Lines, LinkContent,
    LinkId, LinkKind, NodeContent, NodeId, NodeKind, ObservedTime, Op, OpRecord, ProblemId, RunId,
    Source, TimeSource,
};
use crate::{FileId, LoadProblem, LoadProblemKind, TimeWindow};

/// How many lines of the log hang under a card, and how many of them come before the problem.
const LINES: u64 = 20;
const LINES_BEFORE: u64 = 3;

/// The problem that a card was made for. It is kept when the card is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadCard {
    pub card: NodeId,
    pub run: RunId,
    pub kind: LoadProblemKind,
    pub window: TimeWindow,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewLoadCards {
    /// Empty when every problem has its card.
    pub ops: Vec<Op>,
    pub cards: Vec<LoadCard>,
}

/// One kind of problem in all the logs of a run.
struct Found {
    kind: LoadProblemKind,
    window: TimeWindow,
    /// Where it was written first.
    file: FileId,
    line: u64,
}

/// The first one that happened comes first.
fn found_in(logs: &[(FileId, Vec<LoadProblem>)]) -> Vec<Found> {
    let mut all: Vec<Found> = Vec::new();
    for (file, problem) in logs
        .iter()
        .flat_map(|(file, it)| it.iter().map(|it| (*file, it)))
    {
        let Ok(window) = TimeWindow::new(problem.first, problem.last) else {
            continue;
        };
        let found = Found {
            kind: problem.kind,
            window,
            file,
            line: problem.line,
        };
        let Some(known) = all.iter_mut().find(|it| it.kind == problem.kind) else {
            all.push(found);
            continue;
        };
        let start = known.window.start().min(window.start());
        let end = known.window.end().max(window.end());
        if window.start() < known.window.start() {
            *known = found;
        }
        known.window = TimeWindow::new(start, end).unwrap_or(known.window);
    }
    all.sort_by_key(|it| it.window.start());
    all
}

/// The changes that give every problem in the logs of a run a card, with its lines as evidence.
/// `known` holds the cards made before in this run, and `log` is that of
/// [`super::cards_for_incidents`].
pub fn cards_for_load_problems(
    board: &Board,
    run: RunId,
    logs: &[(FileId, Vec<LoadProblem>)],
    known: &[LoadCard],
    log: &[OpRecord],
    words: &IncidentWords,
    mut new_id: impl FnMut() -> u128,
) -> NewLoadCards {
    let mut new = NewLoadCards::default();
    for found in found_in(logs) {
        let before = known
            .iter()
            .find(|it| it.run == run && it.kind == found.kind);
        let card = match before.map(|it| it.card) {
            None => NodeId(new_id()),
            Some(id) if !board.nodes.contains_key(&id) && went_with_an_undo(log, id) => id,
            Some(_) => continue,
        };
        let title = match found.kind {
            LoadProblemKind::OutOfMemory => &words.out_of_memory,
            LoadProblemKind::OutOfPorts => &words.out_of_ports,
            LoadProblemKind::LostRemote => &words.lost_remote,
        };
        let time = Some(ObservedTime {
            window: found.window,
            source: TimeSource::Data,
            whole_test: false,
        });
        let problem = ProblemId(new_id());
        new.ops.push(Op::AddProblem {
            id: problem,
            name: title.clone(),
            place: None,
        });
        new.ops.push(Op::AddNode {
            id: card,
            home: Some(Home {
                problem,
                place: None,
            }),
            level: Some(Level::Internal),
            content: NodeContent {
                title: title.clone(),
                body: String::new(),
                kind: NodeKind::Symptom {
                    run,
                    time,
                    measured: None,
                    consequences: Vec::new(),
                    phases: Vec::new(),
                    affected: Vec::new(),
                    codes: Vec::new(),
                    cut_off: None,
                },
                by_person: BTreeSet::new(),
            },
        });
        let lines = NodeId(new_id());
        new.ops.push(Op::AddNode {
            id: lines,
            home: None,
            level: Some(Level::Internal),
            content: lines_of(run, &found, time, words),
        });
        new.ops.push(Op::AddLink {
            id: LinkId(new_id()),
            from: lines,
            to: card,
            level: Level::Internal,
            content: LinkContent {
                kind: LinkKind::About,
                rationale: String::new(),
                rationale_by: Filled::Open,
                side_by: Filled::Open,
            },
        });
        new.cards.push(LoadCard {
            card,
            run,
            kind: found.kind,
            window: found.window,
        });
    }
    new
}

/// The lines around the first time it was written.
fn lines_of(
    run: RunId,
    found: &Found,
    time: Option<ObservedTime>,
    words: &IncidentWords,
) -> NodeContent {
    let first = found.line.saturating_sub(LINES_BEFORE).max(1);
    NodeContent {
        title: words.from_log.clone(),
        body: String::new(),
        kind: NodeKind::Evidence {
            run: Some(run),
            time,
            content: EvidenceContent::Drawing {
                kind: DrawingKind::Log,
                source: Source::File {
                    file: found.file,
                    lines: vec![Lines {
                        first,
                        last: first + LINES - 1,
                    }],
                    columns: Vec::new(),
                    window: None,
                    highlight: vec![Lines {
                        first: found.line,
                        last: found.line,
                    }],
                },
            },
            strokes: Vec::new(),
            body_by: Filled::Open,
        },
        by_person: BTreeSet::new(),
    }
}
