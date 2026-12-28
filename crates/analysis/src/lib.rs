//! Aggregates, SLA checks and detection. The only crate using DataFusion.

mod baseline;
mod cascades;
mod error;
mod figures;
mod incidents;
mod left_out;
mod limits;
mod phases;
mod read;
mod result;
mod rows;
mod run;
mod scenarios;
mod series;
mod slas;
mod stretches;
mod tables;

pub use baseline::Summary;
pub use error::Error;
pub use figures::{DefaultMethod, Method};
pub use result::CALCULATION;
pub use rows::{FileRead, RunWriter};
pub use run::{Resources, Run};
pub use slas::{SlaError, read_slas};
