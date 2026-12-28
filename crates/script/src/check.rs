//! Compares the dependencies with what the results show: how often a request fails after the one
//! it needs failed, and how often otherwise.

use std::collections::{HashMap, HashSet, VecDeque};

use redthread_core::{DependencyCheck, DependencyId, ElementId, ElementKind, Skipped};
use redthread_ingest::jtl::Row;

use crate::dependencies::{Dependencies, Link, affected, goes_on};
use crate::flow::Tree;
use crate::iterations::Position;
use crate::matching::Match;
use crate::structure::Script;
use crate::uses::Use;

/// Where a row of the results is. Unmatched rows, and those without a thread, have none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed<'a> {
    /// The number it was given.
    pub row: u64,
    pub element: ElementId,
    /// From 1 in each thread.
    pub iteration: u64,
    /// The requests whose values it had. Empty for a transaction.
    pub needs: &'a [Need],
}

/// The run of a request that gave a row its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    pub dependency: DependencyId,
    pub row: u64,
    pub failed: bool,
}

/// What one file of results says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// One for each dependency, in the same order.
    pub checks: Vec<DependencyCheck>,
    /// In the order of the script.
    pub skipped: Vec<Skipped>,
    /// Rows that couldn't be checked because they don't say which thread they are from.
    pub without_thread: u64,
}

/// Takes the rows of one file with the answers of the [`Matcher`](crate::Matcher). Give it each
/// row first, and then the answers as they come.
pub struct Checker<'a> {
    script: &'a Script,
    tree: Tree,
    /// By position in the script.
    kinds: Vec<Kind>,
    dependencies: Vec<Edge>,
    /// The dependencies of each reader. Those of the same variable have the same number.
    readers: HashMap<usize, Vec<usize>>,
    /// Requests whose last run counts.
    followed: HashSet<usize>,
    affected: HashMap<ElementId, Vec<ElementId>>,
    /// What never runs after a request fails, worked out when it first does.
    drags: HashMap<usize, Vec<Dragged>>,
    threads: HashMap<String, usize>,
    states: Vec<Thread>,
    /// The thread of each row that has no answer yet.
    waiting: HashMap<u64, usize>,
    checks: Vec<DependencyCheck>,
    skipped: HashMap<(usize, usize), u64>,
    without_thread: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Request,
    /// Its row comes before those of what is in it.
    ParentSample,
    Other,
}

struct Edge {
    from: usize,
    /// Which other ones set the same variable for the same reader.
    variable: usize,
    last: usize,
    link: Link,
    /// Its source doesn't run in every iteration, so an earlier one counts too.
    any_iteration: bool,
    /// The reader then gives the variable a new value itself, as with the next page of a list.
    renews: Option<Renews>,
}

#[derive(Clone, Copy)]
struct Renews {
    /// Not when it fails.
    keeps: bool,
}

/// An element that never runs, with the rows that would show that it did.
struct Dragged {
    element: usize,
    shown_by: Vec<usize>,
}

struct Waiting {
    row: u64,
    failed: bool,
    answer: Option<Match>,
}

#[derive(Default)]
struct Thread {
    position: Position,
    /// In the order of the file. An answer can come after those of later rows.
    rows: VecDeque<Waiting>,
    runs: HashMap<usize, Run>,
}

/// The last run of a request.
#[derive(Clone, Copy)]
struct Run {
    row: u64,
    iteration: u64,
    failed: bool,
    /// It had worked before, so there is an old value.
    worked: bool,
}

impl<'a> Checker<'a> {
    pub fn new(script: &'a Script, dependencies: &Dependencies) -> Self {
        let tree = Tree::new(script);
        let mut variables: HashMap<(ElementId, &str), usize> = HashMap::new();
        let mut edges = Vec::new();
        let mut readers: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut followed = HashSet::new();
        let mut affected: HashMap<ElementId, Vec<ElementId>> = HashMap::new();
        let uses: HashMap<ElementId, &Use> =
            script.uses.iter().map(|one| (one.element, one)).collect();
        for (one, link) in dependencies.list.iter().zip(&dependencies.links) {
            let next = variables.len();
            let variable = *variables.entry((one.to, &one.variable)).or_insert(next);
            affected.entry(one.from).or_default().push(one.to);
            // Every dependency is between elements of its script.
            let at = |id| tree.position(id).unwrap_or_default();
            let (from, to, last) = (at(one.from), at(one.to), at(link.last));
            followed.extend([from, to, last]);
            readers.entry(to).or_default().push(edges.len());
            edges.push(Edge {
                from,
                variable,
                last,
                link: *link,
                any_iteration: tree.may_miss(from, to),
                renews: uses.get(&one.to).and_then(|to| renews(to, &one.variable)),
            });
        }
        let kinds = script.elements.iter().map(|element| match element.kind {
            ElementKind::Sampler => Kind::Request,
            ElementKind::Transaction {
                parent_sample: true,
            } => Kind::ParentSample,
            _ => Kind::Other,
        });
        Self {
            script,
            kinds: kinds.collect(),
            tree,
            dependencies: edges,
            readers,
            followed,
            affected,
            drags: HashMap::new(),
            threads: HashMap::new(),
            states: Vec::new(),
            waiting: HashMap::new(),
            checks: (dependencies.list.iter())
                .map(|one| DependencyCheck::new(one.id))
                .collect(),
            skipped: HashMap::new(),
            without_thread: 0,
        }
    }

    /// The next row of the file. Its number is the one the matcher gets.
    pub fn row(&mut self, number: u64, row: &Row) {
        let Some(name) = row.thread else {
            self.without_thread += 1;
            return;
        };
        let thread = if let Some(&thread) = self.threads.get(name) {
            thread
        } else {
            let thread = self.states.len();
            self.states.push(Thread::default());
            self.threads.insert(name.to_owned(), thread);
            thread
        };
        self.states[thread].rows.push_back(Waiting {
            row: number,
            failed: !row.success,
            answer: None,
        });
        self.waiting.insert(number, thread);
    }

    /// The matcher's answer for a row. `each` gets the rows whose place is known by now, those of
    /// one thread in the order of the file.
    pub fn answer(&mut self, number: u64, answer: Match, each: &mut impl FnMut(Placed)) {
        let Some(thread) = self.waiting.remove(&number) else {
            return;
        };
        let rows = &mut self.states[thread].rows;
        if let Ok(at) = rows.binary_search_by_key(&number, |one| one.row) {
            rows[at].answer = Some(answer);
        }
        while let Some(Waiting {
            row,
            failed,
            answer: Some(answer),
        }) = self.states[thread].rows.front()
        {
            let (row, failed, answer) = (*row, *failed, *answer);
            self.states[thread].rows.pop_front();
            if let Match::Matched(id) | Match::Guessed(id) = answer {
                self.place(thread, row, id, failed, each);
            }
        }
    }

    /// `hidden` are the elements that the results leave out, from the matcher's totals. Nobody
    /// knows whether they ran, so they aren't counted as skipped.
    pub fn finish(self, hidden: &[ElementId]) -> Checked {
        let hidden: HashSet<ElementId> = hidden.iter().copied().collect();
        let mut skipped: Vec<((usize, usize), u64)> = self.skipped.into_iter().collect();
        skipped.sort_unstable();
        let elements = &self.script.elements;
        Checked {
            checks: self.checks,
            skipped: skipped
                .into_iter()
                .map(|((element, because_of), times)| Skipped {
                    element: elements[element].id,
                    because_of: elements[because_of].id,
                    times,
                })
                .filter(|one| !hidden.contains(&one.element))
                .collect(),
            without_thread: self.without_thread,
        }
    }

    fn place(
        &mut self,
        thread: usize,
        row: u64,
        id: ElementId,
        failed: bool,
        each: &mut impl FnMut(Placed),
    ) {
        let Some(at) = self.tree.position(id) else {
            return;
        };
        let state = &mut self.states[thread];
        if self.kinds[at] != Kind::Other {
            state.position.step(&self.tree, at);
        }
        // A transaction that ends belongs to the iteration of what was in it.
        let iteration = state.position.iteration.max(1);
        let mut needs = Vec::new();
        if self.kinds[at] == Kind::ParentSample {
            let run = Run {
                row,
                iteration,
                failed,
                worked: false,
            };
            state.runs.insert(at, run);
        }
        if self.kinds[at] == Kind::Request {
            needs = self.compare(thread, at, failed);
            let state = &mut self.states[thread];
            if self.followed.contains(&at) {
                let before = state.runs.get(&at);
                let worked = before.is_some_and(|run| run.worked || !run.failed);
                let run = Run {
                    row,
                    iteration,
                    failed,
                    worked,
                };
                state.runs.insert(at, run);
            }
            if failed && !goes_on(self.script, self.script.elements[self.tree.group(at)].id) {
                state.position.cut();
                self.skip(thread, at);
            }
        }
        each(Placed {
            row,
            element: id,
            iteration,
            needs: &needs,
        });
    }

    /// Counts this run of a reader for each request that it needs.
    fn compare(&mut self, thread: usize, at: usize, failed: bool) -> Vec<Need> {
        let Thread { position, runs, .. } = &self.states[thread];
        let edges = self.readers.get(&at).map_or(&[][..], Vec::as_slice);
        let mut needs = Vec::new();
        for &one in edges {
            let edge = &self.dependencies[one];
            let Some(source) = runs.get(&edge.from) else {
                continue;
            };
            if source.iteration != position.iteration && !edge.any_iteration {
                continue;
            }
            // A script of the reader's own is the last to touch the value, whenever that was.
            let touched = |edge: &Edge| match runs.get(&edge.last) {
                _ if edge.last == at => u64::MAX,
                Some(run) => run.row,
                None => 0,
            };
            let others = || {
                let same = |&&other: &&usize| {
                    other != one && self.dependencies[other].variable == edge.variable
                };
                edges
                    .iter()
                    .filter(same)
                    .map(|&other| &self.dependencies[other])
            };
            let replaced = others().any(|other| {
                touched(other) > touched(edge)
                    && runs
                        .get(&other.last)
                        .is_some_and(|run| !(run.failed && other.link.keeps))
            });
            let worked = |edge: &Edge| {
                runs.get(&edge.from)
                    .is_some_and(|run| run.worked || !run.failed)
            };
            let kept = source.failed && edge.link.keeps && (source.worked || others().any(worked));
            let renewed = edge.renews.is_some_and(|own| {
                runs.get(&at)
                    .is_some_and(|run| run.row > touched(edge) && !(run.failed && own.keeps))
            });
            if replaced || renewed || kept {
                continue;
            }
            let check = &mut self.checks[one];
            if source.failed {
                check.after_failure.count(failed);
            } else {
                check.after_success.count(failed);
            }
            needs.push(Need {
                dependency: check.dependency,
                row: source.row,
                failed: source.failed,
            });
        }
        needs
    }

    /// A failed request ended the iteration, so what needs it and hasn't run never will.
    fn skip(&mut self, thread: usize, at: usize) {
        if !self.drags.contains_key(&at) {
            let drags = self.drags(at);
            self.drags.insert(at, drags);
        }
        let Thread { position, runs, .. } = &self.states[thread];
        let ran = |request: &usize| {
            runs.get(request)
                .is_some_and(|run| run.iteration == position.iteration)
        };
        for one in &self.drags[&at] {
            if !one.shown_by.iter().any(ran) {
                *self.skipped.entry((one.element, at)).or_default() += 1;
            }
        }
    }

    fn drags(&self, at: usize) -> Vec<Dragged> {
        let id = self.script.elements[at].id;
        let all: Vec<usize> = affected(self.script, &self.tree, &self.affected, id)
            .iter()
            .filter_map(|one| self.tree.position(one.element))
            // Nobody knows whether these would have run.
            .filter(|&one| !self.tree.may_miss(one, at) && !self.tree.is_silent(one))
            .collect();
        let shown_by = |element: usize| {
            let inside = all.iter().copied().filter(|&one| {
                let is_shown = self.kinds[one] == Kind::Request || one == element;
                is_shown && self.tree.holds(element, one)
            });
            inside.collect()
        };
        all.iter()
            .map(|&element| Dragged {
                element,
                shown_by: shown_by(element),
            })
            .collect()
    }
}

/// Whether this request replaces the variable after reading it.
fn renews(reader: &Use, variable: &str) -> Option<Renews> {
    let mut own = reader
        .after
        .iter()
        .filter(|set| set.own && set.from.is_empty());
    let set = own.find(|set| set.gives(variable))?;
    Some(Renews {
        keeps: set.keeps && set.variable == variable,
    })
}
