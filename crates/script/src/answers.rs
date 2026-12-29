//! What someone said about scripts whose code doesn't show what they do with variables.

use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    /// The variables that it reads.
    pub reads: Vec<String>,
    /// The variables that it sets each time it runs.
    pub sets: Vec<String>,
}

/// By the hash that a gap has.
pub type Answers = HashMap<String, Answer>;
