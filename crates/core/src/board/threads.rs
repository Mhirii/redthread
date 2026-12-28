//! Which red threads a board has. They are worked out from it and never stored. The front end does
//! the same in `web/src/board/threads.ts`, and `tests/board/threads.rs` writes the cases for both.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::rules::joins;
use super::visible::links_for_client;
use super::{Board, HypothesisStatus, LinkKind, NodeId, NodeKind, Viewer, Visibility, visible_to};

/// One step of a red thread, from what causes something to what it causes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Thread {
    pub cause: NodeId,
    pub effect: NodeId,
    /// How many threads lie between it and a symptom.
    pub step: u32,
}

/// A link that something causes something else, as a client gets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct CausePair {
    pub from: NodeId,
    pub to: NodeId,
}

type Kinds<'a> = BTreeMap<NodeId, &'a NodeKind>;

/// The threads of a board, as the reader sees it. Each once, in the order of their cards.
pub fn threads(board: &Board) -> Vec<Thread> {
    let causes = board.links.values();
    let causes = causes.filter(|link| link.content.kind == LinkKind::Causes);
    let causes = causes.map(|link| CausePair {
        from: link.from,
        to: link.to,
    });
    threads_among(&causes.collect(), &kinds_of(board))
}

/// From the whole board: the links a client gets, with one across the cards of a thread that are
/// internal. Nothing tells which are which. A thread over something private is only its owner's.
pub fn causes_for_client(board: &Board) -> Vec<CausePair> {
    let visible = visible_to(board, Viewer::Client);
    let public = links_for_client(board, &visible.nodes);
    let public = public.filter(|link| link.content.kind == LinkKind::Causes);
    let mut pairs: BTreeSet<CausePair> = public
        .map(|link| CausePair {
            from: link.from,
            to: link.to,
        })
        .collect();

    // A thread has to start and end at cards that they see, so only hypotheses can be between.
    let between = board.nodes.values().filter(|node| {
        matches!(node.visibility, Visibility::Internal)
            && matches!(node.content.kind, NodeKind::Hypothesis { .. })
    });
    let between: Kinds<'_> = between.map(|node| (node.id, &node.content.kind)).collect();
    let mut kinds = kinds_of(&visible);
    kinds.extend(&between);
    let hidden = board.links.values().filter(|link| {
        // An internal link between two public cards was hidden on purpose, and stays so.
        let passes = between.contains_key(&link.from) || between.contains_key(&link.to);
        let fits = |from, to| joins(LinkKind::Causes, from, to);
        passes
            && link.content.kind == LinkKind::Causes
            && !matches!(link.visibility, Visibility::Private { .. })
            && (kinds.get(&link.from).zip(kinds.get(&link.to))).is_some_and(|(a, b)| fits(a, b))
    });
    let mut all = pairs.clone();
    all.extend(hidden.map(|link| CausePair {
        from: link.from,
        to: link.to,
    }));

    let mut effects: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
    for thread in threads_among(&all, &kinds) {
        effects.entry(thread.cause).or_default().push(thread.effect);
    }
    let after = |card: NodeId| effects.get(&card).into_iter().flatten().copied();
    for from in effects.keys().filter(|card| !between.contains_key(card)) {
        let hidden = after(*from).filter(|card| between.contains_key(card));
        let passed = reach(hidden, |card| {
            after(card).filter(|card| between.contains_key(card))
        });
        let ends = passed.into_iter().flat_map(after);
        let ends = ends.filter(|card| !between.contains_key(card) && card != from);
        pairs.extend(ends.map(|to| CausePair { from: *from, to }));
    }
    pairs.into_iter().collect()
}

/// The threads of a client. `visible` is the board as they see it.
pub fn threads_for_client(visible: &Board, causes: &[CausePair]) -> Vec<Thread> {
    threads_among(&causes.iter().copied().collect(), &kinds_of(visible))
}

fn kinds_of(board: &Board) -> Kinds<'_> {
    let nodes = board.nodes.values();
    nodes.map(|node| (node.id, &node.content.kind)).collect()
}

fn is_confirmed(kind: &NodeKind) -> bool {
    match kind {
        NodeKind::Hypothesis { status, .. } => matches!(status, HypothesisStatus::Confirmed { .. }),
        NodeKind::RootCause { confirmed, .. } => confirmed.is_some(),
        _ => false,
    }
}

/// The cards that these lead to, and themselves. A private link can close a circle.
fn reach<I: Iterator<Item = NodeId>>(
    start: impl Iterator<Item = NodeId>,
    next: impl Fn(NodeId) -> I,
) -> BTreeSet<NodeId> {
    let mut waiting: Vec<NodeId> = start.collect();
    let mut reached = BTreeSet::new();
    while let Some(card) = waiting.pop() {
        if reached.insert(card) {
            waiting.extend(next(card));
        }
    }
    reached
}

/// A thread runs from a root cause to a symptom, with everything on the way confirmed.
fn threads_among(causes: &BTreeSet<CausePair>, kinds: &Kinds<'_>) -> Vec<Thread> {
    let is = |card: NodeId, wanted: fn(&NodeKind) -> bool| {
        kinds.get(&card).is_some_and(|kind| wanted(kind))
    };
    let is_symptom = |card| is(card, |kind| matches!(kind, NodeKind::Symptom { .. }));
    let is_root = |card| is(card, |kind| matches!(kind, NodeKind::RootCause { .. }));
    let is_solid = |pair: &&CausePair| {
        is(pair.from, is_confirmed) && (is_symptom(pair.to) || is(pair.to, is_confirmed))
    };
    let mut effects_of: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
    let mut causes_of: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
    for pair in causes.iter().filter(is_solid) {
        effects_of.entry(pair.from).or_default().push(pair.to);
        causes_of.entry(pair.to).or_default().push(pair.from);
    }
    let effects = |card: NodeId| effects_of.get(&card).into_iter().flatten().copied();
    let causes_of = |card: NodeId| causes_of.get(&card).into_iter().flatten().copied();
    let roots = effects_of.keys().copied().filter(|card| is_root(*card));
    let explained = reach(roots, effects);

    // From the symptoms back, one step after the other.
    let mut steps: BTreeMap<NodeId, u32> = BTreeMap::new();
    let mut cards: BTreeSet<NodeId> = (explained.iter().copied())
        .filter(|card| is_symptom(*card))
        .collect();
    let mut step = 0;
    while !cards.is_empty() {
        steps.extend(cards.iter().map(|card| (*card, step)));
        let further = cards.iter().flat_map(|card| causes_of(*card));
        cards = further.filter(|card| !steps.contains_key(card)).collect();
        step += 1;
    }
    let on_a_thread = causes.iter().filter(is_solid).filter_map(|pair| {
        let step = *steps.get(&pair.to)?;
        explained.contains(&pair.from).then_some(Thread {
            cause: pair.from,
            effect: pair.to,
            step,
        })
    });
    on_a_thread.collect()
}
