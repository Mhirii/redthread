//! What decides whether, how often and in which order the elements of a script run.

use std::collections::HashMap;

use redthread_core::ElementId;
use redthread_ingest::jmx::Element;

use crate::structure::Script;
use crate::variables::Variables;

/// How a controller runs what is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Flow {
    /// Some iterations don't run everything in it.
    may_skip: bool,
    /// Another order than the script's.
    mixes: bool,
    repeats: Repeats,
    /// A Flow Control Action. JMeter never writes a row for it.
    silent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Repeats {
    Never,
    Times(u64),
    /// Only the test knew how often.
    Unknown,
}

pub(crate) fn flow(element: &Element, variables: &Variables<'_>) -> Flow {
    let flow = |may_skip, mixes, repeats| Flow {
        may_skip,
        mixes,
        repeats,
        silent: false,
    };
    let class = element.short_class();
    match class {
        "LoopController" => {
            let written = element.text("LoopController.loops").unwrap_or_default();
            let times = variables.resolve_fixed(written);
            let times = times.and_then(|times| times.trim().parse().ok());
            flow(false, false, times.map_or(Repeats::Unknown, Repeats::Times))
        }
        "RunTime" => flow(false, false, Repeats::Unknown),
        "WhileController" | "ForeachController" => flow(true, false, Repeats::Unknown),
        "RandomOrderController" | "ParallelSampler" => flow(false, true, Repeats::Never),
        "RandomController" | "InterleaveControl" => flow(true, true, Repeats::Never),
        "GenericController"
        | "TransactionController"
        | "ModuleController"
        | "IncludeController"
        | "TestFragmentController"
        | "RecordingController"
        | "CriticalSectionController" => flow(false, false, Repeats::Never),
        // Once Only, If, Switch and Throughput, and those of plugins that we don't know.
        name if name.ends_with("Controller") => flow(true, false, Repeats::Never),
        name => Flow {
            silent: name == "TestAction",
            ..flow(false, false, Repeats::Never)
        },
    }
}

impl Flow {
    pub(crate) fn is_silent(&self) -> bool {
        self.silent
    }
}

/// The elements by their position in the script.
pub(crate) struct Tree {
    positions: HashMap<ElementId, usize>,
    parents: Vec<Option<usize>>,
    /// The last position inside each.
    ends: Vec<usize>,
    flows: Vec<Flow>,
}

impl Tree {
    pub(crate) fn new(script: &Script) -> Self {
        let positions: HashMap<ElementId, usize> = (script.elements.iter())
            .enumerate()
            .map(|(at, element)| (element.id, at))
            .collect();
        let parents: Vec<Option<usize>> = (script.elements.iter())
            .map(|element| element.parent.and_then(|id| positions.get(&id).copied()))
            .collect();
        let mut ends: Vec<usize> = (0..parents.len()).collect();
        // Each one comes after its parent, so its own end is known by then.
        for at in (0..parents.len()).rev() {
            if let Some(parent) = parents[at] {
                ends[parent] = ends[parent].max(ends[at]);
            }
        }
        Self {
            positions,
            parents,
            ends,
            flows: script.flows.clone(),
        }
    }

    pub(crate) fn position(&self, id: ElementId) -> Option<usize> {
        self.positions.get(&id).copied()
    }

    /// Whether `inside` is this element or in it.
    pub(crate) fn holds(&self, at: usize, inside: usize) -> bool {
        (at..=self.ends[at]).contains(&inside)
    }

    pub(crate) fn is_silent(&self, at: usize) -> bool {
        self.flows[at].is_silent()
    }

    /// Its thread group.
    pub(crate) fn group(&self, at: usize) -> usize {
        self.around(at).last().unwrap_or(at)
    }

    /// What is around it, the closest first. The last one is the thread group.
    pub(crate) fn around(&self, at: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(self.parents[at], |&parent| self.parents[parent])
    }

    /// Whether `at` can be left out of an iteration that runs `other`.
    pub(crate) fn may_miss(&self, at: usize, other: usize) -> bool {
        std::iter::once(at)
            .chain(self.around(at))
            .take_while(|&one| !self.holds(one, other))
            .any(|one| self.flows[one].may_skip)
    }

    /// The controllers that hold both and repeat what is in them, the closest first.
    pub(crate) fn loops(&self, at: usize, other: usize) -> impl Iterator<Item = (usize, Repeats)> {
        self.around(at)
            .filter(move |&one| self.holds(one, other))
            .map(|one| (one, self.flows[one].repeats))
            .filter(|(_, repeats)| *repeats != Repeats::Never)
    }

    /// Whether a controller that mixes the order holds both.
    pub(crate) fn mixes(&self, at: usize, other: usize) -> bool {
        self.around(at)
            .any(|one| self.flows[one].mixes && self.holds(one, other))
    }
}
