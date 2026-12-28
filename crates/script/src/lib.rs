//! Script model: nesting, label matching, dependencies and gaps.

mod assertions;
mod error;
mod load;
mod matching;
mod names;
mod neighbours;
mod structure;
mod variables;
mod work;

pub use error::Error;
pub use matching::{Labels, Match, Matcher, Reason, UnmatchedLabel};
pub use structure::{Problem, ProblemKind, Script};
