//! Aggregates, SLA checks and detection. The only crate using DataFusion.

mod baseline;
mod cascades;
mod clues;
mod codes;
mod drift;
mod error;
mod figures;
mod hidden_limit;
mod incidents;
mod left_out;
mod limits;
mod load;
mod phases;
mod query;
mod read;
mod result;
mod rhythm;
mod rows;
mod run;
mod scenarios;
mod series;
mod shares;
mod slas;
mod stored;
mod stretches;
mod tables;
mod time_split;

pub use baseline::Summary;
pub use error::Error;
pub use figures::{DefaultMethod, Method};
pub use query::{Answer, Cell, Cut, MAX_BYTES, MAX_ROWS, QueryError, Question, Sentence, answer};
pub use result::CALCULATION;
pub use rows::{FileRead, RunWriter};
pub use run::{Resources, Run};
pub use slas::{SlaError, read_slas};
pub use stored::{Piece, StoredFile, StoredRun};
