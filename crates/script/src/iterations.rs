//! Which iteration each row belongs to. The results don't say, so it comes from the order of the
//! rows in each thread.

use std::collections::{HashMap, HashSet};

use crate::flow::{Repeats, Tree};

/// Where one thread is in the script.
#[derive(Default)]
pub(crate) struct Position {
    /// From 1. 0 before the first row.
    pub iteration: u64,
    last: Option<usize>,
    /// The last request failed, and the thread group starts the next loop then.
    cut: bool,
    /// How often each loop around the last row has run what is in it.
    passes: HashMap<usize, u64>,
    /// Elements that ran in this iteration, where the order says nothing.
    seen: HashSet<usize>,
}

impl Position {
    /// Moves to the element of the next row.
    pub(crate) fn step(&mut self, tree: &Tree, at: usize) {
        let starts = match self.last {
            None => true,
            Some(_) if self.cut => true,
            Some(last) => {
                let again = if tree.mixes(at, last) {
                    self.seen.contains(&at)
                } else {
                    at <= last
                };
                again && !self.repeats(tree, at, last)
            }
        };
        if starts {
            self.iteration += 1;
            self.passes.clear();
            self.seen.clear();
        } else {
            // A loop that it left starts from the beginning when it comes back.
            self.passes.retain(|&one, _| tree.holds(one, at));
        }
        self.cut = false;
        self.last = Some(at);
        self.seen.insert(at);
    }

    /// After a request that ends the iteration.
    pub(crate) fn cut(&mut self) {
        self.cut = true;
    }

    /// Whether a loop inside the thread group runs it again, and has passes left.
    fn repeats(&mut self, tree: &Tree, at: usize, last: usize) -> bool {
        for (one, repeats) in tree.loops(at, last) {
            let passes = self.passes.get(&one).copied().unwrap_or(1);
            if let Repeats::Times(times) = repeats
                && passes >= times
            {
                continue;
            }
            self.passes
                .retain(|&inner, _| inner == one || !tree.holds(one, inner));
            self.passes.insert(one, passes + 1);
            self.seen.retain(|&seen| !tree.holds(one, seen));
            return true;
        }
        false
    }
}
