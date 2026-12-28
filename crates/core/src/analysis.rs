//! What the analysis finds in a run.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{Amount, ElementId, Millis, Ratio, Skipped, TimeWindow, Timestamp};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseKind {
    /// Before the first level.
    RampUp,
    /// The only level.
    Steady,
    /// One of several levels.
    Step,
    /// Between two levels, up or down, or up from the last one.
    Climb,
    /// After the last level.
    RampDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phase {
    pub kind: PhaseKind,
    pub window: TimeWindow,
    /// How many there are on a level, and the most at one time in all other phases.
    pub users: u64,
}

/// What the phases of a run go by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseSource {
    /// The load in the script.
    Plan,
    /// The active threads, because the test didn't follow its script.
    OffPlan,
    /// The active threads, because the script doesn't say enough.
    Threads,
    /// Neither is known, so the whole run is one phase.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phases {
    /// One after the other, over the whole run.
    pub phases: Vec<Phase>,
    pub source: PhaseSource,
}

/// A time in which nearly everything failed, so nothing says that one request took others along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outage {
    pub window: TimeWindow,
}

/// What failed first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Request(ElementId),
    /// The window of an [`Outage`].
    Outage(TimeWindow),
}

/// Failures that go back to an earlier one in their thread, or to an outage. Those of a user
/// action go back to the first request that failed in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attributed {
    pub cause: Cause,
    /// The start of the 10 s in which it failed.
    pub cause_at: Timestamp,
    pub element: ElementId,
    /// The start of the 10 s in which these failures start.
    pub at: Timestamp,
    /// Never 0.
    pub failures: u64,
    /// The results have too few cases to confirm that one needs the other.
    pub is_guess: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cascades {
    /// In the order of time.
    pub outages: Vec<Outage>,
    pub attributed: Vec<Attributed>,
    /// What never ran because of a failure.
    pub skipped: Vec<Skipped>,
}

/// A limit of an SLA. What is measured may reach it, but not go over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Limit {
    Average(Millis),
    Percentile(Percentile, Millis),
    ErrorRate(Ratio),
}

/// The limits of a user action or a request. What isn't there isn't checked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub average: Option<Millis>,
    pub percentiles: BTreeMap<Percentile, Millis>,
    pub error_rate: Option<Ratio>,
}

impl Limits {
    pub fn list(&self) -> Vec<Limit> {
        let percentiles = self.percentiles.iter();
        let percentiles = percentiles.map(|(&one, &time)| Limit::Percentile(one, time));
        let average = self.average.map(Limit::Average).into_iter();
        let error_rate = self.error_rate.map(Limit::ErrorRate);
        average.chain(percentiles).chain(error_rate).collect()
    }

    /// These limits, and those of `other` for everything that isn't here.
    pub fn or(&self, other: &Self) -> Self {
        let mut percentiles = other.percentiles.clone();
        percentiles.extend(&self.percentiles);
        Self {
            average: self.average.or(other.average),
            percentiles,
            error_rate: self.error_rate.or(other.error_rate),
        }
    }
}

/// What a client agrees on for a test.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slas {
    /// For every transaction: a user action that is in no other one, or a request in none.
    pub default: Limits,
    /// By the name of a user action or a request.
    pub overrides: BTreeMap<String, Limits>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Kept,
    Broken,
    /// Too few samples to say.
    TooFew,
}

/// One limit against a part of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitCheck {
    pub samples: u64,
    pub measured: Amount,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlaVerdict {
    pub element: ElementId,
    pub limit: Limit,
    pub run: LimitCheck,
    /// One for each phase. `None` without samples in it.
    pub phases: Vec<Option<LimitCheck>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlaVerdicts {
    /// In the order of the script.
    pub verdicts: Vec<SlaVerdict>,
    /// They have limits, but the results have nothing about them.
    pub without_samples: Vec<ElementId>,
    /// Overrides whose name nothing has that runs and writes results.
    pub unknown: Vec<String>,
}
