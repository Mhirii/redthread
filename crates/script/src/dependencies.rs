//! Which request needs a value from which other one.
//!
//! For each variable a request reads, this walks back through its thread group to the requests
//! that set it.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use redthread_core::{Dependency, DependencyId, ElementId, ElementKind, OnError, Provenance};
use sha2::{Digest, Sha256};

use crate::flow::Tree;
use crate::structure::Script;
use crate::uses::{Set, Use};

/// A script made for it could give billions.
const MOST_DEPENDENCIES: usize = 100_000;
/// Values looked at while walking back, for all reads together.
const MOST_STEPS: u64 = 50_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Dependencies {
    /// In the order of the requests that read.
    pub list: Vec<Dependency>,
    /// What each one's value goes through, in the same order.
    pub(crate) links: Vec<Link>,
    /// Read, and nothing before it sets it.
    pub without_source: Vec<WithoutSource>,
    /// Variables read after there were too many dependencies to go on.
    pub left_out: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithoutSource {
    pub element: ElementId,
    pub variable: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Link {
    /// The last request with a row that touches the value: the source itself, or one whose script
    /// passes it on.
    pub last: ElementId,
    /// When the source fails, the reader can still get an old value.
    pub keeps: bool,
}

/// Something that needs a request, directly or through others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Affected {
    pub element: ElementId,
    pub effect: Effect,
}

/// What happens to it when the request fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Fails,
    /// The thread group doesn't go on after an error.
    NeverRuns,
}

/// One place where a variable gets a value.
struct Setter<'a> {
    /// Its place among everything that happens in the script.
    at: usize,
    element: usize,
    set: &'a Set,
}

/// A value to follow back from here.
struct Wanted<'a> {
    name: &'a str,
    element: usize,
    at: usize,
    guessed: bool,
    keeps: bool,
    last: Option<usize>,
}

struct Source {
    element: usize,
    guessed: bool,
    link: Link,
}

struct Walk<'a> {
    script: &'a Script,
    tree: Tree,
    /// By thread group and name.
    setters: HashMap<(usize, &'a str), Vec<Setter<'a>>>,
    steps: u64,
}

impl Dependencies {
    pub fn new(script: &Script) -> Self {
        let mut found = Self::default();
        let mut walk = Walk {
            script,
            tree: Tree::new(script),
            setters: HashMap::new(),
            steps: 0,
        };
        let mut reads: Vec<(usize, usize, &Use)> = Vec::new();
        let mut at = 0;
        for one in &script.uses {
            let Some(element) = walk.tree.position(one.element) else {
                continue;
            };
            let group = walk.tree.group(element);
            for set in &one.before {
                at += 1;
                walk.add(group, Setter { at, element, set });
            }
            at += 1;
            reads.push((element, at, one));
            for set in &one.after {
                at += 1;
                walk.add(group, Setter { at, element, set });
            }
        }
        let given: HashSet<(Option<ElementId>, &str)> = (script.given.iter())
            .map(|given| (given.group, given.variable.as_str()))
            .collect();
        for (element, at, one) in reads {
            let group = script.elements[walk.tree.group(element)].id;
            for read in &one.reads {
                let name = read.variable.as_str();
                if found.list.len() >= MOST_DEPENDENCIES || walk.steps >= MOST_STEPS {
                    found.left_out += 1;
                    continue;
                }
                let wanted = Wanted {
                    name,
                    element,
                    at,
                    guessed: read.guessed,
                    keeps: false,
                    last: None,
                };
                let (sources, known) = walk.sources(wanted);
                let is_given =
                    || given.contains(&(None, name)) || given.contains(&(Some(group), name));
                if !known && read.certain && !is_given() {
                    found.without_source.push(WithoutSource {
                        element: one.element,
                        variable: name.to_owned(),
                    });
                }
                for source in sources {
                    let from = script.elements[source.element].id;
                    found.links.push(source.link);
                    found.list.push(Dependency {
                        id: id(from, one.element, name),
                        from,
                        to: one.element,
                        variable: name.to_owned(),
                        provenance: if source.guessed {
                            Provenance::Pattern
                        } else {
                            Provenance::Static
                        },
                    });
                }
            }
        }
        found
    }

    /// Every request and user action that needs this request, in the order of the script. The
    /// user actions that hold it fail with it and aren't in the list.
    pub fn affected_by(&self, script: &Script, request: ElementId) -> Vec<Affected> {
        let mut readers: HashMap<ElementId, Vec<ElementId>> = HashMap::new();
        for one in &self.list {
            readers.entry(one.from).or_default().push(one.to);
        }
        affected(script, &Tree::new(script), &readers, request)
    }
}

pub(crate) fn affected(
    script: &Script,
    tree: &Tree,
    readers: &HashMap<ElementId, Vec<ElementId>>,
    request: ElementId,
) -> Vec<Affected> {
    let Some(from) = tree.position(request) else {
        return Vec::new();
    };
    let mut found = BTreeSet::new();
    let mut open = VecDeque::from([request]);
    while let Some(one) = open.pop_front() {
        for &reader in readers.get(&one).map_or(&[][..], Vec::as_slice) {
            if let Some(at) = tree.position(reader)
                && at != from
                && found.insert(at)
            {
                open.push_back(reader);
            }
        }
    }
    let requests: Vec<usize> = found.iter().copied().collect();
    for at in requests {
        for around in tree.around(at) {
            let kind = script.elements[around].kind;
            if matches!(kind, ElementKind::Transaction { .. }) && !tree.holds(around, from) {
                found.insert(around);
            }
        }
    }
    let effect = if goes_on(script, script.elements[tree.group(from)].id) {
        Effect::Fails
    } else {
        Effect::NeverRuns
    };
    let affected = |at: usize| Affected {
        element: script.elements[at].id,
        effect,
    };
    found.into_iter().map(affected).collect()
}

/// Whether the threads of this group go on after an error.
pub(crate) fn goes_on(script: &Script, group: ElementId) -> bool {
    let own = script.load.iter().find(|load| load.element == group);
    own.is_none_or(|load| load.on_error == OnError::Continue)
}

/// The same script gives the same IDs each time it is read.
fn id(from: ElementId, to: ElementId, variable: &str) -> DependencyId {
    let mut sha = Sha256::new();
    sha.update(from.0.to_be_bytes());
    sha.update(to.0.to_be_bytes());
    sha.update(variable);
    let mut id = [0; 16];
    id.copy_from_slice(&sha.finalize()[..16]);
    DependencyId(u128::from_be_bytes(id))
}

impl<'a> Walk<'a> {
    fn add(&mut self, group: usize, setter: Setter<'a>) {
        let name = setter.set.variable.as_str();
        self.setters.entry((group, name)).or_default().push(setter);
    }

    /// The requests that this value can come from, and whether anything sets it at all.
    fn sources(&mut self, wanted: Wanted<'a>) -> (Vec<Source>, bool) {
        let reader = wanted.element;
        let mut found: Vec<Source> = Vec::new();
        let mut seen = HashSet::new();
        let mut known = false;
        let mut open = vec![wanted];
        while let Some(wanted) = open.pop() {
            for (element, at, set) in self.before(&wanted) {
                known |= wanted.last.is_none();
                if !seen.insert((at, wanted.guessed)) {
                    continue;
                }
                let guessed = wanted.guessed || set.guessed;
                // Only the variable itself keeps its old value. The names that come with it go.
                let keeps = wanted.keeps || (set.keeps && set.variable == wanted.name);
                let last = wanted.last.unwrap_or(element);
                // One that loops reads its own value from the time before.
                if set.own && element != reader {
                    let is_request = self.script.elements[last].kind == ElementKind::Sampler;
                    let has_row = is_request && !self.tree.is_silent(last);
                    let last = if has_row { last } else { element };
                    let source = Source {
                        element,
                        guessed,
                        link: Link {
                            last: self.script.elements[last].id,
                            keeps,
                        },
                    };
                    match found.iter_mut().find(|one| one.element == element) {
                        Some(one) => {
                            one.guessed &= guessed;
                            one.link.keeps &= keeps;
                        }
                        None => found.push(source),
                    }
                }
                for name in set.from.iter() {
                    open.push(Wanted {
                        name,
                        element,
                        at,
                        guessed,
                        keeps,
                        last: Some(last),
                    });
                }
            }
        }
        found.sort_by_key(|source| source.element);
        (found, known)
    }

    /// The places that can have given the value it has here: the nearest that surely replaces it,
    /// and those that only may since.
    fn before(&mut self, wanted: &Wanted<'a>) -> Vec<(usize, usize, &'a Set)> {
        let group = self.tree.group(wanted.element);
        // `ids_g1` can come with `ids`.
        let name = wanted.name;
        let bases = name.match_indices('_').map(|(at, _)| &name[..at]);
        let mut setters: Vec<(usize, usize, &Set)> = std::iter::once(name)
            .chain(bases)
            .filter_map(|base| self.setters.get(&(group, base)))
            .flatten()
            .filter(|setter| setter.set.gives(name))
            .map(|setter| (setter.at, setter.element, setter.set))
            .collect();
        self.steps += 1 + setters.len() as u64;
        setters.sort_unstable_by_key(|(at, ..)| std::cmp::Reverse(*at));
        let replaces = |element: usize, set: &Set| {
            !(set.keeps && set.variable == name) && !self.tree.may_miss(element, wanted.element)
        };
        let mut found = Vec::new();
        let mut settled = None;
        for &(at, element, set) in setters.iter().filter(|(at, ..)| *at < wanted.at) {
            found.push((element, at, set));
            if replaces(element, set) {
                settled = Some(element);
                break;
            }
        }
        // A loop brings back what comes later in it, unless it is always set again before.
        for (around, _) in self.tree.loops(wanted.element, wanted.element) {
            if settled.is_some_and(|element| self.tree.holds(around, element)) {
                break;
            }
            let later = setters
                .iter()
                .filter(|(at, element, _)| *at > wanted.at && self.tree.holds(around, *element));
            for &(at, element, set) in later {
                found.push((element, at, set));
                if replaces(element, set) {
                    break;
                }
            }
        }
        found
    }
}
