//! Script model: nesting, label matching, dependencies and gaps.

mod answers;
mod assertions;
mod check;
mod code;
mod dependencies;
mod error;
mod files;
mod flow;
mod iterations;
mod load;
mod matching;
mod names;
mod neighbours;
mod structure;
mod text;
mod uses;
mod variables;
mod work;

pub use answers::{Answer, Answers};
pub use check::{Checked, Checker, Need, Placed};
pub use dependencies::{Affected, Dependencies, Effect, WithoutSource};
pub use error::Error;
pub use files::{main_script, unpacked};
pub use matching::{GuessedLabel, Labels, Match, Matcher, Reason, UnmatchedLabel};
pub use structure::{Problem, ProblemKind, Script};
pub use uses::{Given, Gives, Read, Set, Use};
