//! What the failures of an incident say about their cause. Each rule can suggest one hypothesis,
//! and a person decides.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::from_clues::{from_clue, overlap};
use super::full::full_metrics;
use super::incidents::{NAME_IN_TITLE, Script, Trouble, main_sign, shorten};
use super::{
    Board, Confidence, Filled, Findings, HypothesisStatus, IncidentCard, IncidentWords, Level,
    LinkContent, LinkId, LinkKind, NodeContent, NodeId, NodeKind, Op, Proposal, ProposalId,
    ProposalStatus, RunId, Seq, is_stale,
};
use crate::{FailureCode, Incident, Millis, Signal, TimeWindow, Timeout, UserId};

/// Codes that JMeter makes up itself start with this, and end with the name of an exception.
const NOT_HTTP: &str = "Non HTTP response code: ";

/// The sentences of one rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuessWords {
    /// Without a number: a rule knows its own suggestion by it.
    pub title: String,
    /// With `{count}`, `{all}` and `{code}`, or with `{name}` and `{seconds}`.
    pub seen: String,
    pub settles: String,
}

/// The sentences about a metric that is full.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FullWords {
    /// With `{name}`.
    pub title: String,
    /// With `{name}`, `{value}` and `{seconds}`.
    pub before: String,
    /// With `{name}` and `{value}`.
    pub at_once: String,
    pub settles: String,
}

/// The sentences about what stands out in a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClueWords {
    /// `seen` with `{count}`, `{users}` and `{most}`.
    pub limit: GuessWords,
    /// `seen` with `{share}`, `{all}` and `{name}`.
    pub generator: GuessWords,
    /// Results without the name of a load generator, with `{number}`.
    pub file: String,
    /// `seen` with `{times}` and `{seconds}`.
    pub job: GuessWords,
    /// `seen` with `{name}`, `{times}` and `{minutes}`.
    pub regular_failures: GuessWords,
    /// `seen` with `{name}`, `{from}` and `{to}`.
    pub fills: GuessWords,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HypothesisWords {
    /// Something gives up after a fixed time.
    pub gives_up: GuessWords,
    /// The load generator has no ports or memory left.
    pub no_room: GuessWords,
    /// A rate limit.
    pub refuses: GuessWords,
    pub gateway: GuessWords,
    pub overloaded: GuessWords,
    pub full: FullWords,
    pub clues: ClueWords,
}

/// A possible cause of one symptom.
pub(super) struct Guess {
    pub title: String,
    pub seen: String,
    pub settles: String,
    pub sure: Confidence,
}

/// The suggestions for the incidents of a run whose cards this person sees. `known` holds all cards
/// of incidents, also those that were just made.
pub fn hypotheses_for(
    board: &Board,
    user: UserId,
    findings: &Findings,
    known: &[IncidentCard],
    words: &IncidentWords,
    mut new_id: impl FnMut() -> u128,
) -> Vec<Op> {
    let script = Script::of(findings);
    let card_of = |incident: &Incident| {
        let card = script.card(incident, main_sign(incident)?);
        card.made_before(board, known, &[])
    };
    let mut ops = Vec::new();
    let mut symptoms = Vec::new();
    let mut found = Vec::new();
    for incident in &findings.incidents {
        let Some(card) = card_of(incident) else {
            continue;
        };
        // A removed one, or one this person can't see, would take a clue away from the others.
        if board.node_for(Some(user), card).is_ok() {
            symptoms.push((incident.window, card));
        }
        let guess = from_failures(&script, incident, &words.hypotheses);
        found.extend(guess.map(|(guess, failures)| (card, guess, failures)));
        for timeout in &incident.timeouts {
            // It only explains one request here, which may have a card of its own.
            let is_its_own = script.gave_up(incident).is_some();
            let mut others = findings.incidents.iter().filter(|_| !is_its_own);
            let own = others.find(|it| {
                script.is_only_about(it, &timeout.of)
                    && overlap(it.window, incident.window).is_some()
            });
            let own = own.and_then(card_of);
            let guess = gives_up(&script, timeout, &words.hypotheses.gives_up);
            found.extend(own.map(|card| (card, guess, timeout.failures)));
        }
        let mut guesses = Vec::new();
        if matches!(
            incident.signal,
            Signal::Errors | Signal::Sla | Signal::Latency
        ) {
            guesses.extend(full_metrics(
                &findings.beside,
                incident,
                &words.hypotheses.full,
            ));
        }
        for guess in guesses {
            let new = suggestion(
                board,
                user,
                (findings.run, card),
                guess,
                &mut new_id,
                ops.len(),
            );
            ops.extend(new);
        }
    }
    let is_seen = |card: NodeId| board.node_for(Some(user), card).is_ok();
    found.retain(|(card, ..)| is_seen(*card));
    // The one that explains most comes first, and the same one isn't said about the others too.
    found.sort_by_key(|(.., failures)| Reverse(*failures));
    let of_run = known.iter().filter(|it| it.run == findings.run);
    let of_run: BTreeSet<NodeId> = of_run.map(|it| it.card).collect();
    let mut said = BTreeSet::new();
    for (card, guess, _) in found {
        let counts = |other| is_seen(other) && of_run.contains(&other);
        if !said.insert(guess.title.clone()) || is_on_another(board, card, &guess.title, counts) {
            continue;
        }
        let new = suggestion(
            board,
            user,
            (findings.run, card),
            guess,
            &mut new_id,
            ops.len(),
        );
        ops.extend(new);
    }
    for clue in &findings.beside.clues {
        let Some(guess) = from_clue(&script, clue, &words.hypotheses.clues) else {
            continue;
        };
        let Some(card) = clue.window.and_then(|window| longest(&symptoms, window)) else {
            continue;
        };
        // Two load generators can both be slow at the time of the same symptom.
        if ops.iter().any(|op| suggests(op, card, &guess.title)) {
            continue;
        }
        // After a new analysis, another symptom can be the one that it overlaps most.
        let mut others = symptoms.iter().filter(|(_, other)| *other != card);
        if others.any(|(_, other)| was_suggested(board, *other, &guess.title)) {
            continue;
        }
        let new = suggestion(
            board,
            user,
            (findings.run, card),
            guess,
            &mut new_id,
            ops.len(),
        );
        ops.extend(new);
    }
    ops
}

/// The card of the incident that is at this time for longest. Of several, the shortest one, which
/// is about this time and not about the whole test, and then the first.
fn longest(symptoms: &[(TimeWindow, NodeId)], window: TimeWindow) -> Option<NodeId> {
    let at_once = symptoms.iter().rev();
    let at_once = at_once.filter_map(|(it, card)| {
        let length = it.end().as_millis() - it.start().as_millis();
        Some(((overlap(*it, window)?, Reverse(length)), *card))
    });
    at_once.max_by_key(|(fit, _)| *fit).map(|(_, card)| card)
}

fn suggests(op: &Op, card: NodeId, title: &str) -> bool {
    matches!(op, Op::Propose { ops, .. } if is_cause(ops, card, title))
}

/// The first rule that fits, and how many failures it explains. What failed because of something
/// else doesn't count.
fn from_failures(
    script: &Script<'_>,
    incident: &Incident,
    words: &HypothesisWords,
) -> Option<(Guess, u64)> {
    let mut signs = incident.signs.iter();
    if !signs.any(|it| Trouble::of(it.measure) == Trouble::Fails) {
        return None;
    }
    if let Some(timeout) = script.gave_up(incident) {
        let guess = gives_up(script, timeout, &words.gives_up);
        return Some((guess, timeout.failures));
    }
    let first = incident.codes.iter().filter(|it| !it.is_consequence);
    let first: Vec<&FailureCode> = first.collect();
    let all: u64 = first.iter().map(|it| it.failures).sum();
    let rules: [(&GuessWords, &[&str], Confidence); 4] = [
        (
            &words.no_room,
            &["BindException", "OutOfMemoryError"],
            Confidence::High,
        ),
        (&words.refuses, &["429"], Confidence::High),
        (&words.gateway, &["502", "504"], Confidence::Medium),
        (&words.overloaded, &["503"], Confidence::Low),
    ];
    rules.into_iter().find_map(|(words, codes, sure)| {
        let fits = |it: &&&FailureCode| {
            let is_it = |code: &&str| it.code == **code || is_exception(&it.code, code);
            codes.iter().any(is_it)
        };
        let fitting: Vec<_> = first.iter().filter(fits).collect();
        let count: u64 = fitting.iter().map(|it| it.failures).sum();
        if count == 0 || count * 2 < all {
            return None;
        }
        let codes = fitting.iter().map(|it| short(&it.code));
        let code = codes.collect::<Vec<_>>().join(", ");
        let seen = words.seen.replace("{count}", &count.to_string());
        let seen = seen.replace("{all}", &all.to_string());
        let seen = seen.replace("{code}", &code);
        Some((guess(words, seen, sure), count))
    })
}

fn gives_up(script: &Script<'_>, timeout: &Timeout, words: &GuessWords) -> Guess {
    let seen = words.seen.replace("{seconds}", &seconds(timeout.after));
    let name = shorten(script.name(&timeout.of), NAME_IN_TITLE);
    guess(words, seen.replace("{name}", &name), Confidence::High)
}

fn guess(words: &GuessWords, seen: String, sure: Confidence) -> Guess {
    Guess {
        title: words.title.clone(),
        seen,
        settles: words.settles.clone(),
        sure,
    }
}

/// Whether this cause is already suggested for a card other than this one, and still counts.
fn is_on_another(
    board: &Board,
    card: NodeId,
    title: &str,
    counts: impl Fn(NodeId) -> bool,
) -> bool {
    board.proposals.values().any(|it| match it.ops.as_slice() {
        [Op::AddNode { .. }, Op::AddLink { to, .. }] if *to != card => {
            is_cause(&it.ops, *to, title)
                && it.status != ProposalStatus::Withdrawn
                && (it.status != ProposalStatus::Pending || !is_stale(board, it))
                && counts(*to)
        }
        _ => false,
    })
}

fn is_exception(code: &str, name: &str) -> bool {
    code.starts_with(NOT_HTTP) && short(code) == name
}

/// `java.net.BindException` is only its last word here.
fn short(code: &str) -> &str {
    match code.strip_prefix(NOT_HTTP) {
        Some(class) => class.rsplit('.').next().unwrap_or(class),
        None => code,
    }
}

/// Such as 30 or 2.5. They are never exactly the time that was set.
pub(super) fn seconds(time: Millis) -> String {
    let tenths = (time.0 + 50) / 100;
    match tenths % 10 {
        0 => (tenths / 10).to_string(),
        rest => format!("{}.{rest}", tenths / 10),
    }
}

/// Nothing when this person can't see the symptom, or when it was suggested before and not taken
/// back. One that waits and went stale can't be accepted any more, so a new one takes its place.
/// `before` is how many ops of this batch come first.
pub(super) fn suggestion(
    board: &Board,
    user: UserId,
    (run, card): (RunId, NodeId),
    guess: Guess,
    mut new_id: impl FnMut() -> u128,
    before: usize,
) -> Vec<Op> {
    let Ok(symptom) = board.node_for(Some(user), card) else {
        return Vec::new();
    };
    if !matches!(symptom.content.kind, NodeKind::Symptom { .. })
        || was_suggested(board, card, &guess.title)
    {
        return Vec::new();
    }
    let same = suggested(board, card, &guess.title);
    let mut ops: Vec<Op> = same.map(|it| Op::WithdrawProposal { id: it.id }).collect();
    let id = NodeId(new_id());
    let node = Op::AddNode {
        id,
        home: symptom.home.map(|home| super::Home {
            problem: home.problem,
            place: None,
        }),
        level: Some(Level::Internal),
        content: NodeContent {
            title: guess.title,
            body: guess.seen.clone(),
            kind: NodeKind::Hypothesis {
                runs: [run].into(),
                status: HypothesisStatus::Open,
                would_settle: guess.settles,
                left_out: None,
            },
            by_person: BTreeSet::new(),
        },
    };
    let link = Op::AddLink {
        id: LinkId(new_id()),
        from: id,
        to: card,
        level: Level::Internal,
        content: LinkContent {
            kind: LinkKind::Causes,
            rationale: String::new(),
            rationale_by: Filled::Open,
            side_by: Filled::Open,
        },
    };
    let before = before + ops.len();
    ops.push(Op::Propose {
        id: ProposalId(new_id()),
        base_seq: Seq(board.seq.0 + u64::try_from(before).unwrap_or_default()),
        ops: vec![node, link],
        reason: guess.seen,
        publish_case: None,
        confidence: Some(guess.sure),
        rests_on: BTreeSet::new(),
    });
    ops
}

/// Every suggestion of this cause for the card that wasn't taken back.
fn suggested<'a>(
    board: &'a Board,
    card: NodeId,
    title: &'a str,
) -> impl Iterator<Item = &'a Proposal> {
    let all = board.proposals.values();
    all.filter(move |it| it.status != ProposalStatus::Withdrawn && is_about(it, card, title))
}

/// Whether one of them still counts. One that waits and went stale doesn't.
fn was_suggested(board: &Board, card: NodeId, title: &str) -> bool {
    suggested(board, card, title)
        .any(|it| it.status != ProposalStatus::Pending || !is_stale(board, it))
}

/// Whether it suggests a cause with this title for the card.
fn is_about(proposal: &Proposal, card: NodeId, wanted: &str) -> bool {
    is_cause(&proposal.ops, card, wanted)
}

fn is_cause(ops: &[Op], card: NodeId, wanted: &str) -> bool {
    match ops {
        [
            Op::AddNode { content: node, .. },
            Op::AddLink { to, content, .. },
        ] => node.title == wanted && *to == card && content.kind == LinkKind::Causes,
        _ => false,
    }
}
