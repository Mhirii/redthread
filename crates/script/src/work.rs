//! A limit on the time that matching takes.

use std::cell::Cell;

/// Steps allowed, whatever the size of the file and for each of its rows. A script made to be
/// slow would take days without them. The start is half a minute, because a real test can have
/// hundreds of names with variables and a new label on every row.
const START: u64 = 30_000_000_000;
const PER_ROW: u64 = 20_000;

/// Counts the steps, each about a nanosecond. Once they run out, matching is given up for good:
/// what a search found until then may be wrong.
pub(crate) struct Work {
    left: Cell<u64>,
}

impl Work {
    pub(crate) fn new() -> Self {
        Self {
            left: Cell::new(START),
        }
    }

    /// Makes room for one more row, unless matching was given up.
    pub(crate) fn add_row(&self) {
        if !self.is_spent() {
            self.left.set(self.left.get().saturating_add(PER_ROW));
        }
    }

    /// False when there is nothing left, so the work must not be done.
    pub(crate) fn spend(&self, steps: usize) -> bool {
        self.left.set(self.left.get().saturating_sub(steps as u64));
        !self.is_spent()
    }

    pub(crate) fn is_spent(&self) -> bool {
        self.left.get() == 0
    }

    #[cfg(test)]
    pub(crate) fn left(&self) -> u64 {
        self.left.get()
    }

    #[cfg(test)]
    pub(crate) fn leave(&self, steps: u64) {
        self.left.set(steps);
    }
}
