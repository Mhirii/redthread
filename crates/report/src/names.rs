//! What the requests and user actions of one run are called.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::{AnalysisResult, ElementId, SampleKind, SampleOf};

use crate::words::fill;

pub(crate) struct Names<'a> {
    /// The names from the thread group down.
    paths: BTreeMap<ElementId, &'a [String]>,
    order: BTreeMap<ElementId, usize>,
    kinds: BTreeMap<&'a SampleOf, SampleKind>,
    actions: Vec<(&'a SampleOf, &'a [String])>,
}

impl<'a> Names<'a> {
    pub fn of(result: &'a AnalysisResult) -> Self {
        let elements = result.elements.iter();
        let paths: BTreeMap<_, _> = elements.map(|it| (it.id, it.names.as_slice())).collect();
        let rows = result.scenarios.iter().flat_map(|it| &it.rows);
        let rows = rows.map(|it| (&it.of, it.kind));
        let order = result.elements.iter().enumerate();
        let figures = result.figures.iter().map(|it| (&it.of, it.kind));
        let kinds: BTreeMap<_, _> = figures.chain(rows).collect();
        let actions = kinds
            .iter()
            .filter(|(_, kind)| **kind == SampleKind::UserAction);
        let actions = actions.filter_map(|(of, _)| match of {
            SampleOf::Element(id) => Some((*of, *paths.get(id)?)),
            SampleOf::Label(_) => None,
        });
        Self {
            actions: actions.collect(),
            order: order.map(|(at, it)| (it.id, at)).collect(),
            kinds,
            paths,
        }
    }

    /// Its place in the script. Labels have none, and come after it.
    pub fn place(&self, of: &SampleOf) -> usize {
        let SampleOf::Element(id) = of else {
            return usize::MAX;
        };
        self.order.get(id).copied().unwrap_or(usize::MAX)
    }

    /// The names from the thread group down, which stay when the script is edited. The ID doesn't.
    pub fn path(&self, of: &SampleOf) -> Vec<String> {
        match of {
            SampleOf::Label(label) => vec![label.clone()],
            SampleOf::Element(id) => match self.paths.get(id) {
                Some(path) => path.to_vec(),
                None => vec![id.to_string()],
            },
        }
    }

    pub fn has_action(&self, name: &str) -> bool {
        let mut actions = self.actions.iter();
        actions.any(|(_, path)| path.last().is_some_and(|it| it == name))
    }

    pub fn has_actions(&self) -> bool {
        !self.actions.is_empty()
    }

    pub fn is_action(&self, of: &SampleOf) -> bool {
        self.kinds.get(of) == Some(&SampleKind::UserAction)
    }

    /// `None` for an element that the result has no name for. Its ID says nothing to anyone.
    pub fn short(&self, of: &SampleOf) -> Option<String> {
        match of {
            SampleOf::Label(label) => Some(label.clone()),
            SampleOf::Element(id) => self.paths.get(id)?.last().cloned(),
        }
    }

    /// The user actions around it, the closest first.
    pub fn around(&self, of: &SampleOf) -> Vec<&'a SampleOf> {
        let SampleOf::Element(id) = of else {
            return Vec::new();
        };
        let Some(path) = self.paths.get(id) else {
            return Vec::new();
        };
        let around = self.actions.iter();
        let around = around.filter(|(_, it)| it.len() < path.len() && path.starts_with(it));
        let mut around: Vec<_> = around.collect();
        around.sort_by_key(|(_, it)| std::cmp::Reverse(it.len()));
        around.into_iter().map(|(of, _)| *of).collect()
    }

    /// With the user action around it.
    pub fn long(&self, of: &SampleOf, within: &str) -> Option<String> {
        let name = self.short(of)?;
        let action = self.around(of).into_iter().next();
        Some(match action.and_then(|it| self.short(it)) {
            Some(action) => fill(within, &[("action", &action), ("request", &name)]),
            None => name,
        })
    }

    /// With the user action around it only when something else has the same name.
    pub fn clear(&self, of: &SampleOf, within: &str) -> Option<String> {
        let name = self.short(of)?;
        let same = self.paths.values().filter(|it| it.last() == Some(&name));
        if same.count() > 1 {
            self.long(of, within)
        } else {
            Some(name)
        }
    }

    /// Whether one of these names is its own, or that of something inside it.
    pub fn is_about(&self, id: ElementId, named: &BTreeSet<&String>) -> bool {
        let Some(path) = self.paths.get(&id) else {
            return false;
        };
        let mut inside = self.paths.values().filter(|it| it.starts_with(path));
        inside.any(|it| it.last().is_some_and(|name| named.contains(name)))
    }
}
