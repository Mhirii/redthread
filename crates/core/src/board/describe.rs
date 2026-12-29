//! The whole board in a few lines, for an AI that starts to work with it. It is written from the
//! board as its reader sees it, so it says nothing that they couldn't read card by card.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    Amount, Board, FixStatus, HypothesisStatus, LinkKind, Measured, Node, NodeId, NodeKind,
    ObservedTime, Op, ProposalStatus, RunId,
};
use crate::Timestamp;

pub const MOST_LINES: usize = 60;
pub const MOST_CHARACTERS: usize = 6_000;
/// Of what isn't confirmed or broken, for each sort.
const MOST_OF_A_SORT: usize = 10;
/// Kept free for the lines that count what was cut.
const FREE_LINES: usize = 9;
const FREE_CHARACTERS: usize = 500;
const LONGEST_NAME: usize = 100;
const LONGEST_SENTENCE: usize = 160;

/// Who gets it first, wherever they stand in the text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Room {
    First,
    Second,
    Rest,
}

/// What is counted together when it is cut.
struct Sort {
    lines: Vec<String>,
    /// Such as "open ideas".
    called: &'static str,
    room: Room,
}

/// `name` is that of the campaign, and `runs` are its runs with their names.
pub fn describe(board: &Board, name: &str, runs: &[(RunId, String)]) -> String {
    let names: BTreeMap<RunId, &str> = runs.iter().map(|(id, it)| (*id, it.as_str())).collect();
    let mut first = format!("{}. ", short(name, LONGEST_NAME));
    match runs {
        [] => first += "No runs yet.",
        _ => {
            let shown = runs.iter().take(12).map(|(_, name)| short(name, 40));
            let more = runs.len().saturating_sub(12);
            first += &(match runs.len() {
                1 => "1 run: ".to_owned(),
                many => format!("{many} runs: "),
            });
            first += &shown.collect::<Vec<_>>().join(", ");
            first += &(if more > 0 {
                format!(" and {more} more.")
            } else {
                ".".to_owned()
            });
        }
    }

    let sorts = sorts(board, &names);
    let waiting = board.proposals().values();
    let waiting = waiting.filter(|it| it.status == ProposalStatus::Pending);
    let last = match waiting.count() {
        0 => None,
        1 => Some("Waiting for a person: 1 suggestion.".to_owned()),
        many => Some(format!("Waiting for a person: {many} suggestions.")),
    };

    let mut lines = MOST_LINES - FREE_LINES;
    let mut room = (MOST_CHARACTERS - FREE_CHARACTERS).saturating_sub(first.chars().count());
    let mut kept = vec![0; sorts.len()];
    for room_of in [Room::First, Room::Second, Room::Rest] {
        for (sort, kept) in sorts.iter().zip(&mut kept) {
            if sort.room != room_of {
                continue;
            }
            let most = if room_of == Room::Rest {
                MOST_OF_A_SORT
            } else {
                usize::MAX
            };
            for line in sort.lines.iter().take(most) {
                let length = line.chars().count() + 1;
                if lines == 0 || length > room {
                    break;
                }
                (lines, room) = (lines - 1, room - length);
                *kept += 1;
            }
        }
    }

    let mut all = vec![first];
    for (sort, kept) in sorts.iter().zip(kept) {
        all.extend(sort.lines.iter().take(kept).cloned());
        let cut = sort.lines.len() - kept;
        if cut > 0 {
            all.push(format!("And {cut} more {}.", sort.called));
        }
    }
    all.extend(last);
    all.join("\n")
}

fn sorts(board: &Board, runs: &BTreeMap<RunId, &str>) -> Vec<Sort> {
    let sort = |called, room| Sort {
        lines: Vec::new(),
        called,
        room,
    };
    let mut broken = sort("broken limits", Room::Second);
    let mut causes = sort("confirmed causes", Room::First);
    let mut seen = sort("other symptoms", Room::Rest);
    let mut open = sort("open ideas", Room::Rest);
    let mut suggested = sort("suggested ideas", Room::Rest);
    let mut ruled_out = sort("ideas that were ruled out", Room::Rest);
    let mut questions = sort("open questions", Room::Rest);
    let mut fixes = sort("recommendations", Room::Rest);
    for node in board.nodes().values() {
        let title = short(&node.content.title, LONGEST_NAME);
        let id = node.id;
        match &node.content.kind {
            NodeKind::Symptom {
                run,
                time,
                measured,
                ..
            } => {
                let limit = measured.as_ref().is_some_and(|it| it.limit.is_some());
                let (sort, word) = if limit {
                    (&mut broken, "Broken")
                } else {
                    (&mut seen, "Seen")
                };
                let when = time.as_ref().map(when).unwrap_or_default();
                let numbers = measured.as_ref().map(numbers).unwrap_or_default();
                let run = runs.get(run).map(|it| format!(" ({})", short(it, 40)));
                let run = run.unwrap_or_default();
                sort.lines
                    .push(format!("{word}: {title}{when}{numbers}{run}. [{id}]"));
            }
            NodeKind::RootCause {
                confirmed: Some(_), ..
            }
            | NodeKind::Hypothesis {
                status: HypothesisStatus::Confirmed { .. },
                ..
            } => {
                let explains = explains(board, id);
                causes
                    .lines
                    .push(format!("Cause, confirmed: {title}.{explains} [{id}]"));
            }
            NodeKind::RootCause { .. } => {
                let (explains, sides) = (explains(board, id), sides(board, node));
                open.lines
                    .push(format!("Open cause: {title}.{explains}{sides} [{id}]"));
            }
            NodeKind::Hypothesis {
                status: HypothesisStatus::RuledOut { reason, .. },
                ..
            } => {
                let reason = short(reason, LONGEST_SENTENCE);
                ruled_out
                    .lines
                    .push(format!("Ruled out: {title}. Because: {reason} [{id}]"));
            }
            NodeKind::Hypothesis { would_settle, .. } => {
                let (explains, sides) = (explains(board, id), sides(board, node));
                let settles = settles(would_settle);
                open.lines
                    .push(format!("Open: {title}.{explains}{sides}{settles} [{id}]"));
            }
            NodeKind::OpenQuestion { answer: None, .. } => {
                questions.lines.push(format!("Question: {title} [{id}]"));
            }
            NodeKind::Recommendation { status, .. } => {
                let status = match status {
                    FixStatus::Open => "open",
                    FixStatus::Done => "done",
                    FixStatus::Worked => "it worked",
                };
                fixes
                    .lines
                    .push(format!("Recommendation, {status}: {title}. [{id}]"));
            }
            NodeKind::Evidence { .. }
            | NodeKind::Change { .. }
            | NodeKind::OpenQuestion { .. }
            | NodeKind::Note => {}
        }
    }
    for proposal in board.proposals().values() {
        if proposal.status != ProposalStatus::Pending {
            continue;
        }
        for op in &proposal.ops {
            if let Op::AddNode { content, .. } = op
                && let NodeKind::Hypothesis { would_settle, .. } = &content.kind
            {
                let title = short(&content.title, LONGEST_NAME);
                let (settles, id) = (settles(would_settle), proposal.id);
                suggested
                    .lines
                    .push(format!("Suggested: {title}.{settles} [suggestion {id}]"));
            }
        }
    }
    vec![
        broken, causes, open, suggested, ruled_out, questions, seen, fixes,
    ]
}

/// In one line, and cut where it is too long.
fn short(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // The line ends with its own.
    let text = text.trim_end_matches('.');
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let cut: String = text.chars().take(most).collect();
    format!("{}…", cut.trim_end())
}

fn settles(text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    format!(" Would settle it: {}.", short(text, LONGEST_SENTENCE))
}

fn sides(board: &Board, node: &Node) -> String {
    let to_it = board.links().values().filter(|it| it.to == node.id);
    let (mut speaks, mut against) = (0, 0);
    for link in to_it {
        match link.content.kind {
            LinkKind::Supports => speaks += 1,
            LinkKind::Contradicts => against += 1,
            _ => {}
        }
    }
    format!(" For: {speaks}. Against: {against}.")
}

/// The symptoms that it leads to, also across others.
pub(super) fn symptoms_of(
    board: &Board,
    more: &[(NodeId, NodeId)],
    start: NodeId,
) -> BTreeSet<NodeId> {
    let (mut found, mut known) = (BTreeSet::new(), BTreeSet::from([start]));
    let mut next = vec![start];
    while let Some(id) = next.pop() {
        let links = board.links().values();
        let links = links.filter(|it| it.content.kind == LinkKind::Causes);
        let links = links.map(|it| (it.from, it.to)).chain(more.iter().copied());
        for (_, to) in links.filter(|(from, _)| *from == id) {
            let node = board.nodes().get(&to);
            if node.is_some_and(|it| matches!(it.content.kind, NodeKind::Symptom { .. })) {
                found.insert(to);
            }
            if known.insert(to) {
                next.push(to);
            }
        }
    }
    found
}

fn explains(board: &Board, id: NodeId) -> String {
    let symptoms = symptoms_of(board, &[], id);
    let names = symptoms.iter().filter_map(|it| board.nodes().get(it));
    let names: Vec<_> = names.map(|it| short(&it.content.title, 60)).collect();
    match names.len() {
        0 => String::new(),
        1..=3 => format!(" Explains: {}.", names.join("; ")),
        many => format!(
            " Explains: {} and {} more.",
            names[..3].join("; "),
            many - 3
        ),
    }
}

fn when(time: &ObservedTime) -> String {
    if time.whole_test {
        return ", during the whole test".to_owned();
    }
    let (start, end) = (time.window.start(), time.window.end());
    format!(", {} to {} UTC", in_utc(start), in_utc(end))
}

fn numbers(measured: &Measured) -> String {
    let metric = measured.metric.replace('_', " ");
    let mut text = format!(", {metric} {}", amount(measured.value));
    if let Some(limit) = measured.limit {
        text += &format!(", limit {}", amount(limit));
    } else if let Some(normal) = measured.normal {
        text += &format!(", normal {}", amount(normal));
    }
    text
}

fn amount(amount: Amount) -> String {
    /// Without zeros at the end.
    fn decimal(whole: u64, rest: u64, digits: usize) -> String {
        let text = format!("{whole}.{rest:0digits$}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
    match amount {
        Amount::Time { millis } => format!("{} ms", millis.0),
        Amount::Share { ratio } => {
            let millionths = u64::from(ratio.millionths());
            format!("{}%", decimal(millionths / 10_000, millionths % 10_000, 4))
        }
        Amount::PerSecond { thousandths } => {
            format!("{}/s", decimal(thousandths / 1000, thousandths % 1000, 3))
        }
    }
}

/// Such as 2026-03-04 14:31:02. This crate has no date library, and a calendar is small.
fn in_utc(at: Timestamp) -> String {
    let seconds = at.as_millis().div_euclid(1000);
    let (days, second) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Years that start in March, in eras of 400 years, so that a leap day is always the last.
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let date = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (second / 3600, second / 60 % 60, second % 60);
    format!("{year:04}-{month:02}-{date:02} {hour:02}:{minute:02}:{second:02}")
}
