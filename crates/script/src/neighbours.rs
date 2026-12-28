//! Chooses between elements that can give the same label, from the rows around it.

use std::rc::Rc;

use jiff::Timestamp;

use crate::matching::{Candidate, Found, Kind, Node};
use crate::work::Work;

/// A row that waits for its neighbours.
pub(crate) struct Held {
    pub(crate) row: u64,
    pub(crate) start: Timestamp,
    pub(crate) end: Timestamp,
    pub(crate) found: Rc<Found>,
}

/// The most likely element of each row, given rows of one thread in file order and the element
/// of the row before them.
///
/// Two things count. First, a request belongs to the transactions whose rows are around it.
/// Then, a thread goes through its script from top to bottom, so the best path is the one that
/// jumps ahead or starts again the least.
pub(crate) fn decide(nodes: &[Node], held: &[Held], last: Option<u32>, work: &Work) -> Vec<u32> {
    let mut chosen: Vec<u32> = held
        .iter()
        .map(|one| one.found.candidates[0].node)
        .collect();
    if held.iter().all(|one| one.found.sure().is_some()) {
        return chosen;
    }
    let is_request = |&at: &usize| held[at].found.kind == Kind::Request;
    let (requests, transactions): (Vec<usize>, Vec<usize>) = (0..held.len()).partition(is_request);

    // The path: for each request, the lowest cost of ending at each candidate, and from where.
    let around = nodes.len() as u64;
    let mut costs: Vec<(u32, u64)> = last.map(|node| (node, 0)).into_iter().collect();
    let mut from: Vec<Vec<usize>> = Vec::with_capacity(requests.len());
    for &at in &requests {
        let covering: Vec<Covering> = transactions
            .iter()
            .filter(|&&transaction| covers(held, transaction, at))
            .map(|&transaction| Covering {
                found: &held[transaction].found,
                first: transaction < at,
            })
            .collect();
        let candidates = &held[at].found.candidates;
        let depth = |one: &Candidate| nodes[one.node as usize].depth;
        // Each transaction around a candidate is looked for in each of these, twice.
        let level: usize = (covering.iter())
            .map(|one| 4 + 3 * doublings(one.found))
            .sum();
        let looked_at: usize = (candidates.iter()).map(|one| 1 + depth(one) * level).sum();
        // Without the time to compare transactions, the order of the script decides alone.
        let compare = work.spend(transactions.len() + looked_at);
        let steps = steps(&costs, candidates.iter().map(|one| one.node), around);
        costs = candidates
            .iter()
            .zip(&steps)
            .map(|(one, &(_, cost))| {
                let strangers = if compare {
                    mismatches(nodes, one.node, &covering)
                } else {
                    0
                };
                let loose = if one.loose { 4 * around } else { 0 };
                (one.node, cost + loose + 16 * around * strangers)
            })
            .collect();
        from.push(steps.into_iter().map(|(from, _)| from).collect());
    }
    let mut best = cheapest(&costs);
    for (&at, from) in requests.iter().zip(&from).rev() {
        chosen[at] = held[at].found.candidates[best].node;
        best = from[best];
    }

    // A transaction is the one that most requests inside it belong to.
    for &at in &transactions {
        let found = &held[at].found;
        if found.sure().is_some() {
            continue;
        }
        let mut votes = vec![0_usize; found.candidates.len()];
        for &request in &requests {
            let depth = nodes[chosen[request] as usize].depth;
            if covers(held, at, request) && work.spend(1 + depth * (2 + 2 * doublings(found))) {
                for transaction in transactions_around(nodes, chosen[request]) {
                    let position = found
                        .candidates
                        .binary_search_by_key(&transaction, |one| one.node);
                    let first = at < request;
                    if let Ok(position) = position
                        && nodes[transaction as usize].parent_sample == first
                    {
                        votes[position] += 1;
                    }
                }
            }
        }
        let before = at.checked_sub(1).map(|before| chosen[before]).or(last);
        let before: Vec<(u32, u64)> = before.map(|node| (node, 0)).into_iter().collect();
        let steps = steps(&before, found.candidates.iter().map(|one| one.node), around);
        // Of several around the row before, the closest one ends first.
        let inside = at.checked_sub(1).filter(|&row| covers(held, at, row));
        let ending: Vec<u32> = inside
            .map(|row| transactions_around(nodes, chosen[row]).collect())
            .unwrap_or_default();
        work.spend(found.candidates.len() * (1 + ending.len()));
        let costs: Vec<(u32, u64)> = found
            .candidates
            .iter()
            .zip(steps)
            .zip(votes)
            .map(|((one, (_, cost)), votes)| {
                let up = ending
                    .iter()
                    .position(|&transaction| transaction == one.node);
                let cost = up.map_or(cost, |levels| levels as u64);
                let missing = (requests.len() - votes) as u64;
                (one.node, cost + 16 * around * missing)
            })
            .collect();
        chosen[at] = costs[cheapest(&costs)].0;
    }
    chosen
}

/// Steps to find a transaction among the candidates.
fn doublings(found: &Found) -> usize {
    found.candidates.len().max(1).ilog2() as usize
}

fn cheapest(costs: &[(u32, u64)]) -> usize {
    (0..costs.len())
        .min_by_key(|&at| costs[at].1)
        .unwrap_or_default()
}

/// For each candidate, the cheapest way to get there: where from, and the total cost. Going
/// down the script costs the elements in between, and starting again from the top costs all of
/// them once more. Both lists are in the order of the script, so one pass each way is enough.
fn steps(
    before: &[(u32, u64)],
    candidates: impl DoubleEndedIterator<Item = u32> + ExactSizeIterator,
    around: u64,
) -> Vec<(usize, u64)> {
    let candidates: Vec<u32> = candidates.collect();
    if before.is_empty() {
        return candidates
            .iter()
            .map(|&node| (0, u64::from(node)))
            .collect();
    }
    let mut steps = vec![(0, u64::MAX); candidates.len()];
    let keep = |step: &mut (usize, u64), from: usize, cost: u64| {
        if cost < step.1 {
            *step = (from, cost);
        }
    };
    // `cost + around - node` can't go below zero.
    let ahead = |at: usize| before[at].1 + around - u64::from(before[at].0);

    let mut best: Option<usize> = None;
    let mut next = 0;
    for (step, &node) in steps.iter_mut().zip(&candidates) {
        while next < before.len() && before[next].0 < node {
            if best.is_none_or(|best| ahead(next) < ahead(best)) {
                best = Some(next);
            }
            next += 1;
        }
        if let Some(best) = best {
            keep(step, best, ahead(best) + u64::from(node) - around);
        }
        // The same element again takes a whole round, like any other way back. Two elements with
        // one name in a row are more common than a loop around one of them.
        if next < before.len() && before[next].0 == node {
            keep(step, next, before[next].1 + around);
        }
    }
    let mut best: Option<usize> = None;
    let mut next = before.len();
    for (step, &node) in steps.iter_mut().zip(&candidates).rev() {
        while next > 0 && before[next - 1].0 > node {
            next -= 1;
            if best.is_none_or(|best| ahead(next) < ahead(best)) {
                best = Some(next);
            }
        }
        if let Some(best) = best {
            keep(step, best, ahead(best) + u64::from(node));
        }
    }
    steps
}

/// The row of a transaction around another row.
struct Covering<'a> {
    found: &'a Found,
    /// It comes before that row.
    first: bool,
}

impl Covering<'_> {
    fn can_be(&self, nodes: &[Node], transaction: u32) -> bool {
        nodes[transaction as usize].parent_sample == self.first && self.found.holds(transaction)
    }
}

/// Whether a row ran inside a transaction, from the rows alone. The transaction's comes first
/// with a parent sample, and last without. JMeter corrects the clock for each result, so the last
/// request of a parent sample can seem to end after it.
fn covers(held: &[Held], transaction: usize, row: usize) -> bool {
    let around = &held[transaction];
    let inside = &held[row];
    let first = transaction < row;
    inside.start >= around.start
        && (!first || inside.end <= around.end || inside.start < around.end)
        && if first {
            around.found.any_parent
        } else {
            around.found.any_plain
        }
}

fn transactions_around(nodes: &[Node], node: u32) -> impl Iterator<Item = u32> {
    std::iter::successors(nodes[node as usize].transaction, |&transaction| {
        nodes[transaction as usize].transaction
    })
}

/// How many transactions disagree: those around the row that aren't around the element, and the
/// reverse.
fn mismatches(nodes: &[Node], node: u32, covering: &[Covering]) -> u64 {
    let strangers = covering
        .iter()
        .filter(|one| !transactions_around(nodes, node).any(|around| one.can_be(nodes, around)))
        .count();
    let known = |around: &u32| covering.iter().any(|one| one.can_be(nodes, *around));
    // Inside a parent sample, JMeter writes the row of a normal transaction without a thread name.
    let shown = |around: &u32| {
        let around = &nodes[*around as usize];
        around.parent_sample || !around.in_parent
    };
    let levels = transactions_around(nodes, node).filter(shown).count();
    let absent = transactions_around(nodes, node)
        .filter(|around| shown(around) && !known(around))
        .count();
    // Two transactions of one name need two rows.
    (strangers + absent.max(levels.saturating_sub(covering.len()))) as u64
}
