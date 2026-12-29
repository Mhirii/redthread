//! What the failures of an incident say about their cause. Each rule can suggest one hypothesis,
//! and a person decides.

use std::collections::BTreeSet;

use super::full::full_metrics;
use super::incidents::{Script, Trouble, main_sign};
use super::{
    Board, Confidence, Filled, Findings, HypothesisStatus, IncidentCard, IncidentWords, Level,
    LinkContent, LinkId, LinkKind, NodeContent, NodeId, NodeKind, Op, Proposal, ProposalId,
    ProposalStatus, RunId, Seq, is_stale,
};
use crate::{FailureCode, Incident, Millis, Signal, UserId};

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
    let mut ops = Vec::new();
    for incident in &findings.incidents {
        let card = main_sign(incident)
            .map(|main| script.card(incident, main))
            .and_then(|card| card.made_before(board, known, &[]));
        let Some(card) = card else { continue };
        let mut guesses = Vec::from_iter(from_failures(&script, incident, &words.hypotheses));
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
    ops
}

/// The first rule that fits. What failed because of something else doesn't count.
fn from_failures(
    script: &Script<'_>,
    incident: &Incident,
    words: &HypothesisWords,
) -> Option<Guess> {
    let mut signs = incident.signs.iter();
    if !signs.any(|it| Trouble::of(it.measure) == Trouble::Fails) {
        return None;
    }
    let guess = |words: &GuessWords, seen: String, sure| Guess {
        title: words.title.clone(),
        seen,
        settles: words.settles.clone(),
        sure,
    };
    if let Some(timeout) = incident.timeouts.first() {
        let words = &words.gives_up;
        let seen = words.seen.replace("{seconds}", &seconds(timeout.after));
        let seen = seen.replace("{name}", script.name(&timeout.of));
        return Some(guess(words, seen, Confidence::High));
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
        Some(guess(words, seen.replace("{code}", &code), sure))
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
fn seconds(time: Millis) -> String {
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
    let same = board
        .proposals
        .values()
        .filter(|it| it.status != ProposalStatus::Withdrawn && is_about(it, card, &guess.title));
    let is_off = |it: &Proposal| it.status == ProposalStatus::Pending && is_stale(board, it);
    if !matches!(symptom.content.kind, NodeKind::Symptom { .. })
        || same.clone().any(|it| !is_off(it))
    {
        return Vec::new();
    }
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

/// Whether it suggests a cause with this title for the card.
fn is_about(proposal: &Proposal, card: NodeId, wanted: &str) -> bool {
    match proposal.ops.as_slice() {
        [
            Op::AddNode { content: node, .. },
            Op::AddLink { to, content, .. },
        ] => node.title == wanted && *to == card && content.kind == LinkKind::Causes,
        _ => false,
    }
}
