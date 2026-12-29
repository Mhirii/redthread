//! Files with one row for each value, which say in columns of text whose value it is.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::Shape;
use crate::Error;

/// More curves than anyone looks at.
const MOST: usize = 50;

/// Whose values a file holds.
pub(super) struct Series {
    /// Where the texts are that say it.
    texts: Vec<usize>,
    /// The place of each series, by its texts.
    pub places: BTreeMap<Vec<String>, usize>,
}

/// Looks through a whole file for them.
pub(super) struct Search {
    texts: Vec<usize>,
    /// The first texts at each time.
    at: HashMap<String, Vec<String>>,
    found: BTreeMap<Vec<String>, usize>,
    /// The same time came with other texts.
    is_series: bool,
}

impl Search {
    /// Nothing when no text comes twice in the first rows.
    pub(super) fn new(rows: &[Vec<String>], shape: &Shape) -> Option<Self> {
        let is_text = |place: &usize| {
            *place != shape.time && shape.curves.iter().all(|(curve, _)| curve != place)
        };
        let texts: Vec<usize> = (0..shape.width).filter(is_text).collect();
        let comes_twice = |place: &usize| {
            let mut seen = HashSet::new();
            let mut all = rows.iter().map(|row| &row[*place]);
            all.any(|text| !text.is_empty() && !seen.insert(text))
        };
        texts.iter().any(comes_twice).then(|| Self {
            texts,
            at: HashMap::new(),
            found: BTreeMap::new(),
            is_series: false,
        })
    }

    pub(super) fn add<'a>(&mut self, time: &str, field: impl Fn(usize) -> &'a str) {
        let own = texts_of(&self.texts, field);
        match self.at.get(time) {
            Some(first) => self.is_series |= *first != own,
            None => {
                self.at.insert(time.to_owned(), own.clone());
            }
        }
        self.found.entry(own).or_default();
    }

    pub(super) fn end(mut self) -> Result<Option<Series>, Error> {
        if !self.is_series {
            return Ok(None);
        }
        if self.found.len() > MOST {
            return Err(Error::TooManySeries { limit: MOST });
        }
        for (place, found) in self.found.values_mut().enumerate() {
            *found = place;
        }
        Ok(Some(Series {
            texts: self.texts,
            places: self.found,
        }))
    }
}

fn texts_of<'a>(texts: &[usize], field: impl Fn(usize) -> &'a str) -> Vec<String> {
    texts
        .iter()
        .map(|&place| field(place).trim().to_owned())
        .collect()
}

impl Series {
    /// The one that a row belongs to.
    pub(super) fn place<'a>(&self, field: impl Fn(usize) -> &'a str) -> Option<usize> {
        self.places.get(&texts_of(&self.texts, field)).copied()
    }

    /// Each by the texts that aren't the same in all of them, in the order of their places.
    pub(super) fn names(&self) -> Vec<String> {
        let differs = |at: &usize| {
            let mut texts = self.places.keys().map(|texts| &texts[*at]);
            let first = texts.next();
            texts.any(|text| Some(text) != first)
        };
        let shown: Vec<usize> = (0..self.texts.len()).filter(differs).collect();
        let name = |texts: &Vec<String>| {
            let shown = shown.iter().map(|&at| texts[at].as_str());
            let shown: Vec<&str> = shown.filter(|text| !text.is_empty()).collect();
            shown.join(" / ")
        };
        self.places.keys().map(name).collect()
    }
}
