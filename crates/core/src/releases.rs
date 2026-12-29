//! How the same test went from one run to the next.

use serde::{Deserialize, Serialize};

use crate::{CampaignId, Millis, RunId, Timestamp};

/// The tests of a project that ran several times.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Releases {
    /// The one with the newest run first.
    pub tests: Vec<Release>,
    /// How many runs with results aren't in them, because they are being analyzed or couldn't be.
    pub left_out: usize,
}

/// One test, in the runs in which it stayed the same.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Release {
    /// On the level with the most of them, in the newest run.
    pub users: u64,
    /// From the oldest to the newest.
    pub runs: Vec<ReleaseRun>,
    /// Those that changed most first.
    pub lines: Vec<ReleaseLine>,
    pub more_lines: usize,
    /// What gets slower step by step, the largest share first.
    pub slower: Vec<SlowerByStep>,
    pub more_slower: usize,
    /// Then this says it for all of them.
    pub nearly_all: Option<NearlyAllSlower>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ReleaseRun {
    pub id: RunId,
    pub campaign: CampaignId,
    pub campaign_name: String,
    pub number: i32,
    pub name: Option<String>,
    /// When it began.
    pub at: Timestamp,
    /// Another script than in the run before.
    pub has_new_script: bool,
}

/// A user action, or a request when there are none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ReleaseLine {
    /// From the thread group down.
    pub names: Vec<String>,
    /// One for each run. `None` where too few samples worked.
    pub medians: Vec<Option<Millis>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SlowerByStep {
    pub names: Vec<String>,
    /// Of the runs in which it did.
    pub medians: Vec<Millis>,
    pub percent: u64,
    pub since: Timestamp,
    pub has_new_script: bool,
    /// Whether any run says how far it moves on its own.
    pub is_noise_known: bool,
}

/// By a typical one of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct NearlyAllSlower {
    pub percent: u64,
    pub since: Timestamp,
    pub has_new_script: bool,
    pub is_noise_known: bool,
}
