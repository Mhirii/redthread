//! Writes the report of a campaign from its board and its results. Pure: no I/O, and nothing goes
//! in that its reader may not see.

mod capacity;
mod facts;
mod findings;
mod markdown;
mod names;
mod numbers;
mod paragraphs;
mod results;
mod runs;
mod sight;
mod slides;
mod stats;
mod stored;
mod summary;
mod verdict;
mod words;

use std::collections::BTreeSet;

use redthread_core::{NodeId, RunId};

pub use facts::{
    Facts, ReportRun, RunFacts, RunLines, Unexplained, WithoutCause, what_matters, without_cause,
    write,
};
pub use markdown::markdown;
pub use paragraphs::{paragraph_ids, updates};
pub use sight::Sight;
pub use slides::{Picture, screenshots, slides};
pub use stats::{Stat, stats};
pub use stored::{Said, Wording, as_stored, new_runs};
pub use words::Words;

/// A report as it was written, before it is a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub title: String,
    pub about: String,
    pub sections: Vec<Section>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    Summary,
    HowWeTested,
    Results,
    Findings,
    Recommendations,
}

/// What a section is about.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Summary,
    HowWeTested,
    /// Without a scenario, the whole run.
    Results {
        run: RunId,
        scenario: Option<String>,
    },
    Finding {
        cause: NodeId,
    },
    Recommendation {
        node: NodeId,
    },
}

impl Place {
    pub fn part(&self) -> Part {
        match self {
            Self::Summary => Part::Summary,
            Self::HowWeTested => Part::HowWeTested,
            Self::Results { .. } => Part::Results,
            Self::Finding { .. } => Part::Findings,
            Self::Recommendation { .. } => Part::Recommendations,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub place: Place,
    /// Empty when that of its part says it all.
    pub heading: String,
    pub sentences: Vec<Sentence>,
    pub tables: Vec<Table>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sentence {
    /// Plain text. Empty for one that only a person can write.
    pub text: String,
    /// The cards behind it. None for what comes straight from the measurements.
    pub rests_on: BTreeSet<NodeId>,
    pub about: About,
}

/// What tells a sentence from the others of its section: its card, or its kind with the request,
/// signal or time it is about. Its paragraph is found by this, so it holds nothing that changes
/// with the numbers, the wording or the sentences around it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct About(Vec<String>);

impl About {
    fn kind(kind: &str) -> Self {
        Self(vec![kind.to_owned()])
    }

    fn run(id: RunId) -> Self {
        Self::kind("run").with(id)
    }

    fn card(id: NodeId) -> Self {
        Self::kind("card").with(id)
    }

    fn with(mut self, what: impl ToString) -> Self {
        self.0.push(what.to_string());
        self
    }
}

impl Sentence {
    fn measured(about: About, text: String) -> Self {
        Self {
            text,
            rests_on: BTreeSet::new(),
            about,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub is_number: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    /// It breaks a limit.
    pub is_over: bool,
}

impl Cell {
    fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_over: false,
        }
    }
}
