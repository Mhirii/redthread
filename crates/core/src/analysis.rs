//! What the analysis finds in a run.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{ElementId, Millis, Ratio};

/// Whether a row stands for one request or for a whole user action. They never add up, because
/// the row of a user action holds the time of its requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SampleKind {
    UserAction,
    Request,
    /// Neither the results nor the script say.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a percentile is from 1 to 100")]
pub struct NotAPercentile;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8")]
pub struct Percentile(u8);

impl Percentile {
    pub const P90: Self = Self(90);
    pub const P95: Self = Self(95);

    pub fn new(percent: u8) -> Result<Self, NotAPercentile> {
        if (1..=100).contains(&percent) {
            Ok(Self(percent))
        } else {
            Err(NotAPercentile)
        }
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Percentile {
    type Error = NotAPercentile;

    fn try_from(percent: u8) -> Result<Self, NotAPercentile> {
        Self::new(percent)
    }
}

/// Where samples come from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SampleOf {
    Element(ElementId),
    /// A label that no element of the script has.
    Label(String),
}

/// The samples of one element in a part of a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Figures {
    pub of: SampleOf,
    pub kind: SampleKind,
    /// Never 0.
    pub samples: u64,
    pub failures: u64,
    /// All response times added up.
    pub total: Millis,
    /// How long the test ran in this part.
    pub length: Millis,
    pub percentiles: BTreeMap<Percentile, Millis>,
}

impl Figures {
    pub fn average(&self) -> Duration {
        let nanos = u128::from(self.total.0) * 1_000_000 / u128::from(self.samples.max(1));
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }

    pub fn error_rate(&self) -> Ratio {
        let millionths = u128::from(self.failures) * 1_000_000 / u128::from(self.samples.max(1));
        let millionths = u32::try_from(millionths).unwrap_or(u32::MAX);
        // More failures than samples can't be.
        Ratio::new(millionths).unwrap_or_default()
    }

    /// Samples per second, in thousandths.
    pub fn throughput(&self) -> u64 {
        let thousandths = u128::from(self.samples) * 1_000_000 / u128::from(self.length.0.max(1));
        u64::try_from(thousandths).unwrap_or(u64::MAX)
    }
}
