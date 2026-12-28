//! Aggregates, SLA checks and detection. The only crate using DataFusion.

mod error;
mod rows;
mod tables;

pub use error::Error;
pub use rows::{FileRead, RunWriter};
