//! Which element of the script each result came from.
//!
//! A name that only one element can give is a match. When several can, the rows around it in the
//! same thread decide, and the answer is marked as a guess.

use std::collections::HashMap;
use std::rc::Rc;

use jiff::Timestamp;
use redthread_core::{ElementId, ElementKind, ScriptElement, Stage};
use redthread_ingest::jmx::clean_label;
use redthread_ingest::jtl::{Row, RowKind};

use crate::names::Pattern;
use crate::neighbours::{Held, decide};
use crate::structure::Script;
use crate::work::Work;

/// Rows of one thread that wait for the transaction around them to end, and of all threads.
const HELD: usize = 256;
const HELD_TOTAL: usize = 1_000_000;
/// Threads remembered.
const THREADS: usize = 100_000;
/// Groups in all the different sets of them that thread names can mean.
const SCOPES: usize = 10_000_000;
/// Labels remembered with their elements, counted with the elements.
const KNOWN: usize = 1_000_000;
/// Labels and thread names above this many bytes would fill the memory. No real one gets there.
const LONGEST: usize = 1_000;
/// Elements considered for one label.
const CANDIDATES: usize = 1_000;
/// Different unmatched labels that are listed.
const LISTED: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    Matched(ElementId),
    /// The most likely of several elements.
    Guessed(ElementId),
    Unmatched(Reason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    /// No enabled thread group has the name in the thread's.
    UnknownGroup,
    /// Only an element of another thread group has this name.
    OtherGroup,
    /// Only an element that is switched off has this name.
    Disabled,
    /// A request has the name of a transaction, or the reverse.
    OtherKind,
    /// Nothing in the script has this name. A script may have changed it during the test.
    UnknownName,
    /// The script takes so long to compare with each label that matching was given up.
    TooMuchWork,
}

/// How the rows of a file match a script. `matched + guessed + unmatched` is every row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Labels {
    pub matched: u64,
    pub guessed: u64,
    pub unmatched: u64,
    /// The first 1,000 different ones, sorted by their number of rows. Each is cut at 1,000 bytes.
    pub unmatched_labels: Vec<UnmatchedLabel>,
    /// Unmatched rows whose label isn't listed.
    pub unlisted: u64,
    /// The first 1,000 different ones, sorted by their number of rows. A label can be here with
    /// several elements.
    pub guesses: Vec<GuessedLabel>,
    /// What is under a parent sample and left out of the results, because
    /// `jmeter.save.saveservice.subresults` was false. It may have run, so it isn't missing.
    pub hidden: Vec<ElementId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmatchedLabel {
    pub label: String,
    pub reason: Reason,
    pub rows: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuessedLabel {
    pub label: String,
    pub element: ElementId,
    pub rows: u64,
}

/// A label as it is listed. Its credentials go before anything is counted, or a new token in each
/// row would fill the list.
fn listed(label: &str) -> String {
    clean_label(&label[..label.floor_char_boundary(LONGEST)])
}

/// An enabled element that writes rows. Its position in the list is its place in the script.
pub(crate) struct Node {
    id: ElementId,
    group: u32,
    /// The closest transaction around it.
    pub(crate) transaction: Option<u32>,
    kind: Kind,
    /// Its row comes before those of what is inside it.
    pub(crate) parent_sample: bool,
    /// It is inside one with a parent sample.
    pub(crate) in_parent: bool,
    /// The transactions around it.
    pub(crate) depth: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Request,
    Transaction,
}

struct Group {
    name: Pattern,
    /// The same after the prefix that JMeter gives each remote injector.
    prefixed: Pattern,
    /// JMeter numbers the groups of each stage from 1.
    number: u32,
    requests: Names,
    transactions: Names,
}

impl Group {
    fn names(&self, kind: Kind) -> &Names {
        match kind {
            Kind::Request => &self.requests,
            Kind::Transaction => &self.transactions,
        }
    }
}

/// Elements by name.
#[derive(Default)]
struct Names {
    fixed: HashMap<String, Vec<u32>>,
    /// Bytes of the longest fixed name.
    longest: usize,
    patterns: Vec<(Pattern, u32)>,
}

impl Names {
    fn add(&mut self, name: &str, node: u32) {
        let pattern = Pattern::new(name);
        match pattern.fixed() {
            Some(text) => {
                self.longest = self.longest.max(text.len());
                self.fixed.entry(text.to_owned()).or_default().push(node);
            }
            None => self.patterns.push((pattern, node)),
        }
    }

    /// The elements whose name is always this label.
    fn named(&self, label: &str, work: &Work) -> &[u32] {
        if label.len() > self.longest || !work.spend(20 + label.len() / 3) {
            work.spend(1);
            return &[];
        }
        self.fixed.get(label).map_or(&[], Vec::as_slice)
    }

    fn has(&self, label: &str, work: &Work) -> bool {
        !self.named(label, work).is_empty()
            || self
                .patterns
                .iter()
                .any(|(pattern, _)| pattern.fits(label, work) && !pattern.is_open())
    }
}

/// The elements that can give a label.
pub(crate) struct Found {
    /// Without its credentials.
    label: String,
    pub(crate) kind: Kind,
    /// In the order of the script.
    pub(crate) candidates: Vec<Candidate>,
    /// Their names are only variables, so they can give any label.
    open: bool,
    /// More elements can give it: those of the other kind when the row doesn't say what it is,
    /// or those above the limit.
    more: bool,
    /// None of them is in a transaction.
    outermost: bool,
    /// Some are transactions with a parent sample, or without.
    pub(crate) any_parent: bool,
    pub(crate) any_plain: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) node: u32,
    /// The name of another one fits the label more closely.
    pub(crate) loose: bool,
}

impl Found {
    pub(crate) fn sure(&self) -> Option<u32> {
        match self.candidates[..] {
            [only] if !self.open && !self.more => Some(only.node),
            _ => None,
        }
    }

    /// The likeliest one when nothing around the row can tell.
    fn first(&self) -> u32 {
        let close = self.candidates.iter().find(|one| !one.loose);
        close.unwrap_or(&self.candidates[0]).node
    }

    pub(crate) fn holds(&self, node: u32) -> bool {
        self.candidates
            .binary_search_by_key(&node, |one| one.node)
            .is_ok()
    }
}

type Lookup = Result<Rc<Found>, Reason>;

struct Thread {
    /// Position in `Matcher::scopes`.
    scope: usize,
    /// Rows since the last point where everything before was settled.
    held: Vec<Held>,
    last: Option<u32>,
}

/// Takes the rows of one file in order, and says where each came from. The answer for a row can
/// come after those of later rows, so it carries the row's number.
pub struct Matcher {
    nodes: Vec<Node>,
    groups: Vec<Group>,
    disabled: Names,
    /// The groups that a thread name can mean, each set once. The first one is all of them.
    scopes: Vec<Rc<[u32]>>,
    /// Where each set is, except the first.
    scope_of: HashMap<Rc<[u32]>, usize>,
    scopes_size: usize,
    known: HashMap<(usize, Kind), HashMap<String, Lookup>>,
    known_size: usize,
    work: Work,
    threads: HashMap<String, Thread>,
    held: usize,
    /// Rows of each node.
    rows: Vec<u64>,
    labels: Labels,
    unmatched: HashMap<Reason, HashMap<String, u64>>,
    listed: usize,
    guesses: HashMap<(String, u32), u64>,
    /// By the label, without its credentials.
    chosen: HashMap<String, Rc<Found>>,
}

/// Of `<injector>-<group name> <group number>-<thread number>`, all before the numbers and the first
/// one.
fn name_and_number(thread: &str) -> (&str, Option<u32>) {
    let digits = |text: &str| text.parse::<u32>().ok();
    let split = thread.rsplit_once(' ').and_then(|(name, numbers)| {
        let (group, thread) = numbers.split_once('-')?;
        digits(thread)?;
        Some((name, digits(group)))
    });
    split.unwrap_or((thread, None))
}

impl Matcher {
    pub fn new(script: &Script) -> Self {
        let mut matcher = Self {
            nodes: Vec::new(),
            groups: Vec::new(),
            disabled: Names::default(),
            scopes: Vec::new(),
            scope_of: HashMap::new(),
            scopes_size: 0,
            known: HashMap::new(),
            known_size: 0,
            work: Work::new(),
            threads: HashMap::new(),
            held: 0,
            rows: Vec::new(),
            labels: Labels::default(),
            unmatched: HashMap::new(),
            listed: 0,
            guesses: HashMap::new(),
            chosen: HashMap::new(),
        };
        let stages: HashMap<ElementId, Stage> = script
            .load
            .iter()
            .map(|group| (group.element, group.stage))
            .collect();
        let mut numbers = HashMap::new();
        let mut around: HashMap<ElementId, Around> = HashMap::new();
        for element in &script.elements {
            let outside = element
                .parent
                .and_then(|parent| around.get(&parent).copied())
                .unwrap_or_default();
            let inside = match element.kind {
                ElementKind::ThreadGroup if element.enabled => {
                    let stage = stages.get(&element.id).copied().unwrap_or(Stage::Main);
                    let number = numbers.entry(stage).or_insert(0);
                    *number += 1;
                    matcher.add_group(&element.name, *number)
                }
                ElementKind::ThreadGroup | ElementKind::Controller => outside,
                ElementKind::Transaction { parent_sample } => {
                    matcher.add(element, outside, Kind::Transaction, parent_sample)
                }
                ElementKind::Sampler => matcher.add(element, outside, Kind::Request, false),
            };
            around.insert(element.id, inside);
        }
        matcher.rows = vec![0; matcher.nodes.len()];
        matcher
            .scopes
            .push((0..position(matcher.groups.len())).collect());
        matcher
    }

    /// Takes what a person said about labels that fit no element, or several in its thread group. A label that is
    /// certain stays where it is, and so does one whose element is no longer in the script.
    pub fn choose(&mut self, choices: impl IntoIterator<Item = (String, ElementId)>) {
        let nodes: HashMap<ElementId, u32> = (0..)
            .zip(&self.nodes)
            .map(|(node, one)| (one.id, node))
            .collect();
        for (label, element) in choices {
            let Some(&node) = nodes.get(&element) else {
                continue;
            };
            let one = &self.nodes[node as usize];
            let transaction = one.kind == Kind::Transaction;
            let found = Found {
                label: label.clone(),
                kind: one.kind,
                candidates: vec![Candidate { node, loose: false }],
                open: false,
                more: false,
                outermost: one.transaction.is_none(),
                any_parent: transaction && one.parent_sample,
                any_plain: transaction && !one.parent_sample,
            };
            self.chosen.insert(label, Rc::new(found));
        }
    }

    fn add_group(&mut self, name: &str, number: u32) -> Around {
        self.groups.push(Group {
            name: Pattern::new(name),
            prefixed: Pattern::new(&format!("${{injector}}-{name}")),
            number,
            requests: Names::default(),
            transactions: Names::default(),
        });
        Around {
            group: Some(position(self.groups.len() - 1)),
            transaction: None,
        }
    }

    fn add(
        &mut self,
        element: &ScriptElement,
        around: Around,
        kind: Kind,
        parent_sample: bool,
    ) -> Around {
        let (true, Some(group)) = (element.enabled, around.group) else {
            self.disabled.add(&element.name, 0);
            return around;
        };
        let node = position(self.nodes.len());
        let outside = around.transaction.map(|one| &self.nodes[one as usize]);
        self.nodes.push(Node {
            id: element.id,
            group,
            transaction: around.transaction,
            kind,
            parent_sample,
            in_parent: outside.is_some_and(|one| one.parent_sample || one.in_parent),
            depth: outside.map_or(0, |one| one.depth + 1),
        });
        let group = &mut self.groups[group as usize];
        match kind {
            Kind::Request => {
                group.requests.add(&element.name, node);
                around
            }
            Kind::Transaction => {
                group.transactions.add(&element.name, node);
                Around {
                    transaction: Some(node),
                    ..around
                }
            }
        }
    }

    pub fn row(&mut self, number: u64, row: &Row, each: &mut impl FnMut(u64, Match)) {
        if self.work.is_spent() {
            return self.unmatched(number, row.label, Reason::TooMuchWork, each);
        }
        self.work.add_row();
        if self.known_size >= KNOWN {
            // Rows that wait keep the elements of their label.
            self.settle_all(each);
            self.forget();
        }
        let Some(name) = row.thread.filter(|name| name.len() <= LONGEST) else {
            // Nothing tells which rows are its neighbours, so the first element has to do.
            match self.look_up(0, row, None) {
                Ok(found) => match found.sure() {
                    Some(node) => self.settle(number, node, None, each),
                    None => self.settle(number, found.first(), Some(&found.label), each),
                },
                Err(reason) => self.unmatched(number, row.label, reason, each),
            }
            return;
        };
        if !self.threads.contains_key(name) {
            if self.threads.len() >= THREADS || self.scopes_size > SCOPES {
                self.settle_all(each);
                self.threads.clear();
                self.scopes.truncate(1);
                self.scope_of.clear();
                self.scopes_size = 0;
                self.forget();
            }
            let scope = self.scope(name);
            if self.work.is_spent() {
                return self.unmatched(number, row.label, Reason::TooMuchWork, each);
            }
            let thread = Thread {
                scope,
                held: Vec::new(),
                last: None,
            };
            self.threads.insert(name.to_owned(), thread);
        }
        // Taken out while the rest of the matcher is in use.
        let Some(mut thread) = self.threads.get_mut(name).map(|thread| Thread {
            held: std::mem::take(&mut thread.held),
            ..*thread
        }) else {
            return;
        };
        self.in_thread(&mut thread, number, row, each);
        if let Some(place) = self.threads.get_mut(name) {
            *place = thread;
        }
        if self.held > HELD_TOTAL {
            self.settle_all(each);
        }
    }

    fn forget(&mut self) {
        self.known.clear();
        self.known_size = 0;
    }

    fn in_thread(
        &mut self,
        thread: &mut Thread,
        number: u64,
        row: &Row,
        each: &mut impl FnMut(u64, Match),
    ) {
        let start = row.start;
        let whole = row.elapsed + row.idle.unwrap_or_default();
        let end = start.checked_add(whole).unwrap_or(start);
        let found = match self.look_up(thread.scope, row, thread.held.last().map(|one| (one, end)))
        {
            Ok(found) => found,
            Err(reason) => return self.unmatched(number, row.label, reason, each),
        };
        let sure = found.sure();
        if let Some(node) = sure {
            self.settle(number, node, None, each);
        }
        let outermost = found.outermost;
        let first = found.any_parent && !found.any_plain;
        if outermost && first {
            // What came before is outside it.
            self.settle_thread(thread, each);
        } else if thread.held.is_empty()
            && !first
            && let Some(node) = sure
            // In a transaction, it shows which one ends after it.
            && self.nodes[node as usize].transaction.is_none()
        {
            if found.kind == Kind::Request || thread.last.is_none() {
                thread.last = Some(node);
            }
            return;
        }
        let ends_all = outermost && !first && (sure.is_some() || found.kind == Kind::Transaction);
        thread.held.push(Held {
            row: number,
            start,
            end,
            found,
        });
        self.held += 1;
        if ends_all || thread.held.len() >= HELD {
            self.settle_thread(thread, each);
        }
    }

    /// Settles what is left, and gives the totals.
    pub fn finish(mut self, each: &mut impl FnMut(u64, Match)) -> Labels {
        self.settle_all(each);
        self.labels.hidden = self.hidden();
        let mut listed: Vec<UnmatchedLabel> = Vec::new();
        for (reason, labels) in self.unmatched {
            listed.extend(labels.into_iter().map(|(label, rows)| UnmatchedLabel {
                label,
                reason,
                rows,
            }));
        }
        listed.sort_by(|a, b| {
            (b.rows.cmp(&a.rows))
                .then_with(|| a.label.cmp(&b.label))
                .then(a.reason.cmp(&b.reason))
        });
        self.labels.unmatched_labels = listed;
        self.labels.guesses = std::mem::take(&mut self.guesses)
            .into_iter()
            .map(|((label, node), rows)| GuessedLabel {
                label,
                element: self.nodes[node as usize].id,
                rows,
            })
            .collect();
        self.labels
            .guesses
            .sort_by(|a, b| (b.rows.cmp(&a.rows)).then_with(|| a.label.cmp(&b.label)));
        self.labels
    }

    /// What JMeter puts before the name of a thread when it writes the results of several injectors
    /// into one file.
    pub fn injector<'t>(&self, thread: &'t str) -> Option<&'t str> {
        let (name, _) = name_and_number(thread);
        let is_group = |name: &str| {
            let mut groups = self.groups.iter().map(|group| &group.name);
            groups.any(|group| !group.is_open() && group.fits(name, &self.work))
        };
        if name.len() > LONGEST || is_group(name) {
            return None;
        }
        let mut ends = name.rmatch_indices('-').map(|(at, _)| at);
        ends.find(|at| is_group(&name[at + 1..]))
            .map(|at| &name[..at])
    }

    /// The groups that a thread name can mean.
    fn scope(&mut self, thread: &str) -> usize {
        let (name, number) = name_and_number(thread);
        let named = |by: fn(&Group) -> &Pattern, open: bool| -> Vec<u32> {
            let fits = |&group: &u32| {
                let group = &self.groups[group as usize];
                by(group).fits(name, &self.work) && group.name.is_open() == open
            };
            self.scopes[0].iter().copied().filter(fits).collect()
        };
        let mut groups = named(|group| &group.name, false);
        if groups.is_empty() {
            groups = named(|group| &group.prefixed, false);
        }
        if groups.is_empty() {
            groups = named(|group| &group.name, true);
        }
        let numbered = |&group: &u32| Some(self.groups[group as usize].number) == number;
        if groups.len() > 1 && groups.iter().any(numbered) {
            groups.retain(numbered);
        }
        self.work.spend(4 * groups.len());
        // Only takes the room it needs, unlike the list it was made from.
        let groups: Rc<[u32]> = groups.into();
        if let Some(&known) = self.scope_of.get(&groups) {
            return known;
        }
        let scope = self.scopes.len();
        self.scopes_size += groups.len();
        self.scopes.push(Rc::clone(&groups));
        self.scope_of.insert(groups, scope);
        scope
    }

    /// `before` is the row before in the same thread, and the end of this one.
    fn look_up(&mut self, scope: usize, row: &Row, before: Option<(&Held, Timestamp)>) -> Lookup {
        let found = self.look_in_script(scope, row, before);
        if self.chosen.is_empty() || found.as_ref().is_ok_and(|found| found.sure().is_some()) {
            return found;
        }
        let Some(chosen) = self.chosen.get(&listed(row.label)) else {
            return found;
        };
        // What fits something in another thread group didn't come from the chosen element.
        let group = self.nodes[chosen.first() as usize].group;
        if found.is_ok() && !self.scopes[scope].contains(&group) {
            return found;
        }
        Ok(Rc::clone(chosen))
    }

    fn look_in_script(
        &mut self,
        scope: usize,
        row: &Row,
        before: Option<(&Held, Timestamp)>,
    ) -> Lookup {
        let kind = match row.kind {
            RowKind::Request => Kind::Request,
            RowKind::Transaction => Kind::Transaction,
            RowKind::Unknown => {
                let request = self.of_kind(scope, Kind::Request, row.label);
                let transaction = self.of_kind(scope, Kind::Transaction, row.label);
                if self.work.is_spent() {
                    return Err(Reason::TooMuchWork);
                }
                let (Ok(a), Ok(b)) = (&request, &transaction) else {
                    return request.or(transaction);
                };
                let around =
                    before.is_some_and(|(one, end)| row.start <= one.start && one.end <= end);
                if a.open != b.open {
                    return if a.open { transaction } else { request };
                }
                let found = if around { b } else { a };
                return Ok(match found.sure() {
                    None => Rc::clone(found),
                    Some(_) => Rc::new(Found {
                        label: found.label.clone(),
                        candidates: found.candidates.clone(),
                        more: true,
                        ..**found
                    }),
                });
            }
        };
        self.of_kind(scope, kind, row.label)
    }

    fn of_kind(&mut self, scope: usize, kind: Kind, label: &str) -> Lookup {
        let known = self.known.entry((scope, kind)).or_default();
        if let Some(found) = known.get(label) {
            return found.clone();
        }
        let found = self.search(scope, kind, label);
        // The label itself takes about as much room as ten elements.
        self.known_size += 10 + found.as_ref().map_or(0, |found| found.candidates.len());
        if label.len() <= LONGEST {
            let known = self.known.entry((scope, kind)).or_default();
            known.insert(label.to_owned(), found.clone());
        }
        found
    }

    fn search(&self, scope: usize, kind: Kind, label: &str) -> Lookup {
        let found = self.search_all(scope, kind, label);
        if self.work.is_spent() {
            // It stopped halfway.
            return Err(Reason::TooMuchWork);
        }
        found
    }

    fn search_all(&self, scope: usize, kind: Kind, label: &str) -> Lookup {
        let groups = || (self.scopes[scope].iter()).map(|&group| &self.groups[group as usize]);
        // With each node, how much of the label its name fixes. `None` is all of it.
        let mut fits: Vec<(u32, Option<usize>)> = Vec::new();
        let mut open = Vec::new();
        for group in groups() {
            let names = group.names(kind);
            let fixed = names.named(label, &self.work);
            if !self.work.spend(fixed.len()) {
                break;
            }
            fits.extend(fixed.iter().map(|&node| (node, None)));
            for (pattern, node) in &names.patterns {
                if pattern.fits(label, &self.work) {
                    let to = if pattern.is_open() {
                        &mut open
                    } else {
                        &mut fits
                    };
                    to.push((*node, Some(pattern.weight())));
                }
            }
        }
        let only_open = fits.is_empty();
        if only_open {
            fits = open;
        }
        if fits.is_empty() {
            let other = match kind {
                Kind::Request => Kind::Transaction,
                Kind::Transaction => Kind::Request,
            };
            let in_group = |group: &Group| {
                group.requests.has(label, &self.work) || group.transactions.has(label, &self.work)
            };
            return Err(if self.scopes[scope].is_empty() {
                Reason::UnknownGroup
            } else if groups().any(|group| group.names(other).has(label, &self.work)) {
                Reason::OtherKind
            } else if self.groups.iter().any(in_group) {
                Reason::OtherGroup
            } else if self.disabled.has(label, &self.work) {
                Reason::Disabled
            } else {
                Reason::UnknownName
            });
        }
        // To sort them, and go through them a few times.
        self.work.spend(20 * fits.len());
        fits.sort_unstable();
        let closest = fits.iter().filter_map(|(_, weight)| *weight).max();
        let loose = |weight: Option<usize>| weight.is_some() && weight < closest;
        let more = fits.len() > CANDIDATES;
        if more {
            fits.retain(|&(_, weight)| !loose(weight));
            fits.truncate(CANDIDATES);
        }
        // Kept for as long as the label is, so without the room that `collect` would leave.
        let mut candidates = Vec::with_capacity(fits.len());
        candidates.extend(fits.iter().map(|&(node, weight)| Candidate {
            node,
            loose: loose(weight),
        }));
        let node = |one: &Candidate| &self.nodes[one.node as usize];
        let any = |parent: bool| {
            let is = |one: &Candidate| node(one).parent_sample == parent;
            kind == Kind::Transaction && candidates.iter().any(is)
        };
        Ok(Rc::new(Found {
            label: listed(label),
            kind,
            outermost: (candidates.iter()).all(|one| node(one).transaction.is_none()),
            any_parent: any(true),
            any_plain: any(false),
            candidates,
            open: only_open,
            more,
        }))
    }

    /// With its label when it is a guess.
    fn settle(
        &mut self,
        row: u64,
        node: u32,
        guess: Option<&str>,
        each: &mut impl FnMut(u64, Match),
    ) {
        self.rows[node as usize] += 1;
        let id = self.nodes[node as usize].id;
        let Some(label) = guess else {
            self.labels.matched += 1;
            return each(row, Match::Matched(id));
        };
        self.labels.guessed += 1;
        let key = (label.to_owned(), node);
        if let Some(rows) = self.guesses.get_mut(&key) {
            *rows += 1;
        } else if self.guesses.len() < LISTED {
            self.guesses.insert(key, 1);
        }
        each(row, Match::Guessed(id));
    }

    fn unmatched(
        &mut self,
        row: u64,
        label: &str,
        reason: Reason,
        each: &mut impl FnMut(u64, Match),
    ) {
        self.labels.unmatched += 1;
        each(row, Match::Unmatched(reason));
        let label = listed(label);
        let labels = self.unmatched.entry(reason).or_default();
        if let Some(rows) = labels.get_mut(&label) {
            *rows += 1;
        } else if self.listed < LISTED {
            self.listed += 1;
            labels.insert(label, 1);
        } else {
            self.labels.unlisted += 1;
        }
    }

    fn settle_thread(&mut self, thread: &mut Thread, each: &mut impl FnMut(u64, Match)) {
        let held = std::mem::take(&mut thread.held);
        self.held -= held.len();
        let chosen = decide(&self.nodes, &held, thread.last, &self.work);
        for (one, &node) in held.iter().zip(&chosen) {
            if one.found.sure().is_none() {
                self.settle(one.row, node, Some(&one.found.label), each);
            }
        }
        // A transaction that has just ended is above the requests it held.
        let ended = |&(one, node): &(&Held, &u32)| {
            one.found.kind == Kind::Transaction && !self.nodes[*node as usize].parent_sample
        };
        let after = held.iter().zip(&chosen).rev().find(|one| !ended(one));
        thread.last = after.map(|(_, &node)| node).or(thread.last);
    }

    fn settle_all(&mut self, each: &mut impl FnMut(u64, Match)) {
        let mut threads = std::mem::take(&mut self.threads);
        for thread in threads.values_mut() {
            self.settle_thread(thread, each);
        }
        self.threads = threads;
    }

    /// Elements without a single row, under a parent sample that has some and none of whose
    /// requests do. A transaction in it can still have rows: JMeter writes those of the ones
    /// without a parent sample.
    fn hidden(&self) -> Vec<ElementId> {
        let around = |node: &Node| {
            std::iter::successors(node.transaction, |&transaction| {
                self.nodes[transaction as usize].transaction
            })
        };
        // Rows of the requests inside each transaction.
        let mut inside = vec![0; self.nodes.len()];
        for (node, rows) in self.nodes.iter().zip(&self.rows) {
            if node.kind == Kind::Request && *rows > 0 {
                for transaction in around(node) {
                    inside[transaction as usize] += rows;
                }
            }
        }
        let without = |transaction: u32| {
            let at = transaction as usize;
            self.nodes[at].parent_sample && self.rows[at] > 0 && inside[at] == 0
        };
        self.nodes
            .iter()
            .zip(&self.rows)
            .filter(|(node, rows)| **rows == 0 && around(node).any(without))
            .map(|(node, _)| node.id)
            .collect()
    }
}

/// The thread group and the transaction around an element.
#[derive(Clone, Copy, Default)]
struct Around {
    group: Option<u32>,
    transaction: Option<u32>,
}

fn position(index: usize) -> u32 {
    // A script holds a million elements at most.
    u32::try_from(index).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use redthread_ingest::{Limits, jmx, jtl};

    use super::*;

    /// A row may cost this much, however many there are.
    const ALLOWED: u64 = 20_000;

    fn group(name: &str, elements: &str) -> String {
        format!("<ThreadGroup testname=\"{name}\"/><hashTree>{elements}</hashTree>")
    }

    fn request(name: &str) -> String {
        format!("<HTTPSamplerProxy testname=\"{name}\"/><hashTree/>")
    }

    fn matcher(groups: &str) -> Matcher {
        let plan = format!(
            "<jmeterTestPlan><hashTree><TestPlan/><hashTree>{groups}</hashTree></hashTree></jmeterTestPlan>"
        );
        let plan = jmx::read(Cursor::new(plan), &Limits::JMX).expect("the script is sound");
        Matcher::new(&Script::new(&plan, &[]).expect("the script is sound"))
    }

    /// Reads rows given as `label,threadName`, and calls back after each.
    fn read(
        matcher: &mut Matcher,
        rows: impl IntoIterator<Item = String>,
        mut after: impl FnMut(&Matcher),
    ) -> Vec<Match> {
        let mut results = "timeStamp,elapsed,label,threadName,success\n".to_owned();
        for row in rows {
            results.push_str(&format!("1770000000000,5,{row},true\n"));
        }
        let mut answers = Vec::new();
        let mut number = 0;
        jtl::read(Cursor::new(results), &jtl::Settings::default(), |row| {
            matcher.row(number, row, &mut |_, answer| answers.push(answer));
            number += 1;
            after(matcher);
        })
        .expect("the results are sound");
        answers
    }

    /// What each of these rows costs.
    fn cost_of_all(groups: &str, rows: Vec<String>) -> u64 {
        let mut matcher = matcher(groups);
        let before = matcher.work.left();
        let number = rows.len() as u64;
        read(&mut matcher, rows, |_| ());
        (before + number * ALLOWED - matcher.work.left()) / number
    }

    fn cost(groups: &str, row: &str) -> u64 {
        cost_of_all(groups, vec![row.to_owned()])
    }

    #[test]
    fn labels_without_a_thread_are_forgotten_too() {
        let mut matcher = matcher(&group("G", &request("a${x}").repeat(1_000)));
        let mut most = 0;
        let rows = (0..1_500).map(|number| format!("a{number},"));
        read(&mut matcher, rows, |matcher| {
            most = most.max(matcher.known_size);
        });
        assert!((KNOWN..KNOWN + 2_000).contains(&most), "{most}");
        assert_eq!(matcher.finish(&mut |_, _| ()).guessed, 1_500);
    }

    #[test]
    fn sets_of_groups_are_counted_and_forgotten() {
        let groups = ["A", "B", "${x}C${y}", "${x}C${y}"].map(|name| group(name, &request("r")));
        let mut matcher = matcher(&groups.concat());
        read(
            &mut matcher,
            ["r,A 1-1", "r,1C2 9-1", "r,3C4 9-1"].map(str::to_owned),
            |_| (),
        );
        // The last two mean the same set.
        assert_eq!((matcher.scopes.len(), matcher.scopes_size), (3, 1 + 2));

        matcher.scopes_size = SCOPES + 1;
        read(&mut matcher, ["r,B 2-1".to_owned()], |_| ());
        assert_eq!((matcher.scopes.len(), matcher.scopes_size), (2, 1));
        assert_eq!((matcher.scope_of.len(), matcher.threads.len()), (1, 1));
        let labels = matcher.finish(&mut |_, _| ());
        assert_eq!((labels.matched, labels.guessed), (2, 2));
    }

    #[test]
    fn matching_is_given_up_when_it_never_ends() {
        let mut matcher = matcher(&group("G", &request("a${x}b").repeat(3_000)));
        matcher.work.leave(1);
        let rows = ["a1b,G 1-1", "a1b,G 1-1"].map(str::to_owned);
        let answers = read(&mut matcher, rows, |_| ());
        // Half a search could give the wrong element, so there is no answer for the first either.
        assert_eq!(answers, [Match::Unmatched(Reason::TooMuchWork); 2]);
        assert_eq!(matcher.finish(&mut |_, _| ()).unmatched, 2);
    }

    #[test]
    fn slow_rows_cost_more_than_they_are_allowed() {
        let slow = |groups: &str, row: &str| {
            let cost = cost(groups, row);
            assert!(cost > ALLOWED, "{cost} for {:.20}", row);
        };
        // Many groups to look in, and many whose name can be the thread's.
        slow(&group("G", &request("plain")).repeat(1_000), "other,");
        slow(&group("a${x}b", "").repeat(3_000), "other,a1c 1-1");
        // Names that are only variables, where nothing runs.
        let open = group("G", &request("${x}").repeat(5_000));
        let off = open.replacen("<ThreadGroup ", "<ThreadGroup enabled=\"false\" ", 1);
        slow(&(off + &group("H", &request("r"))), "other,");
        // Many elements with one name.
        slow(&group("G", &request("r").repeat(2_000)), "r,");
        // Many references in each name.
        let name = "${a}x".repeat(200);
        slow(
            &group("G", &request(&name).repeat(20)),
            &format!("{},", "x".repeat(200)),
        );
        // A long label to search in.
        let label = format!("a{}c,", "-".repeat(10_000));
        slow(&group("G", &request("a${x}b${y}c").repeat(20)), &label);
    }

    #[test]
    fn comparing_transactions_costs_more_than_is_allowed() {
        let transaction = |name: &str, inside: &str| {
            format!("<TransactionController testname=\"{name}\"/><hashTree>{inside}</hashTree>")
        };
        let nested = (0..19).fold(request("r").repeat(100), |inside, level| {
            transaction(&format!("level {level}"), &inside)
        });
        let others = transaction("T", "").repeat(100);
        let rows = [vec!["r,G 1-1"; 255], vec!["T,G 1-1"]].concat();
        let rows = rows.into_iter().map(str::to_owned).collect();
        let cost = cost_of_all(&group("G", &(nested + &others)), rows);
        assert!(cost > ALLOWED, "{cost}");
    }

    #[test]
    fn a_label_of_its_own_for_each_row_is_fine() {
        // With a variable near the start, every name has to be searched for in the label.
        let requests: String = (0..300)
            .map(|number| request(&format!("GET /${{tenant}}/area{number}/orders/${{id}}")))
            .collect();
        let mut matcher = matcher(&group("G", &requests));
        let before = matcher.work.left();
        let rows = (0..100).map(|number| format!("GET /shop/area7/orders/{number},G 1-1"));
        read(&mut matcher, rows, |_| ());
        // No more than each row adds, so it never runs out.
        assert!(matcher.work.left() >= before);
    }

    #[test]
    fn usual_rows_cost_less_than_they_are_allowed() {
        let requests: String = (0..200)
            .map(|number| {
                request(&format!(
                    "GET /shop/{number}/product/${{id}}/size/${{size}}"
                ))
            })
            .collect();
        let row = "GET /shop/7/product/1234567/size/42,G 1-1";
        let cost = cost(&group("G", &requests), row);
        assert!(cost < ALLOWED / 4, "{cost}");
        // Long names that can't fit are not even read.
        let long = "-".repeat(10_000) + "${x}";
        let cost = self::cost(&group("G", &request(&long).repeat(200)), "a,G 1-1");
        assert!(cost < ALLOWED / 4, "{cost}");
    }
}
