//! What the analysis finds in a run.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{Amount, Confidence, ElementId, Millis, Ratio, RunId, Skipped, TimeWindow, Timestamp};

/// Whether a row stands for one request or for a whole user action. They never add up, because
/// the row of a user action holds the time of its requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Percentile(u8);

impl Percentile {
    pub const P50: Self = Self(50);
    pub const P90: Self = Self(90);
    pub const P95: Self = Self(95);
    pub const P99: Self = Self(99);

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
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum SampleOf {
    Element(ElementId),
    /// A label that no element of the script has.
    Label(String),
}

/// The samples of one element in a part of a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Figures {
    pub of: SampleOf,
    pub kind: SampleKind,
    /// Never 0.
    pub samples: u64,
    pub failures: u64,
    /// The failures that go back to a request outside this element, or to an outage. Only the
    /// result of a run says it.
    #[serde(default)]
    pub consequences: u64,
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
#[cfg_attr(test, derive(ts_rs::TS))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Phase {
    pub kind: PhaseKind,
    pub window: TimeWindow,
    /// How many there are on a level, and the most at one time in all other phases.
    pub users: u64,
}

/// What the phases of a run go by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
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
    /// Whether the users really stayed on a level. Without one, a steady phase is only the time near
    /// the most users.
    pub is_held: bool,
}

/// Edges are on whole buckets, which everything over time is counted in. In milliseconds.
const STEP: i64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("these edges don't fit the phases of the run")]
pub struct BadEdges;

/// The edges between the phases of a run after a person moved them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct MovedEdges {
    /// All of them in the order of time, also those that stayed. One less than there are phases.
    pub edges: Vec<Timestamp>,
    /// The guess that they were made for, as the result had it.
    pub guess: Vec<Phase>,
}

impl MovedEdges {
    /// The window that each phase of a guess gets. It needs the same kinds of phases as the one they
    /// were made for. The run still starts and ends where it did, and every phase keeps 10 s or
    /// more.
    pub fn on(&self, guess: &[Phase]) -> Result<Vec<TimeWindow>, BadEdges> {
        let kinds = |phases: &[Phase]| -> Vec<PhaseKind> {
            phases.iter().map(|phase| phase.kind).collect()
        };
        let (Some(first), Some(last)) = (guess.first(), guess.last()) else {
            return Err(BadEdges);
        };
        let is_other = kinds(guess) != kinds(&self.guess);
        if is_other || self.edges.is_empty() || self.edges.len() + 1 != guess.len() {
            return Err(BadEdges);
        }
        let edges = self.edges.iter().copied();
        let starts = [first.window.start()].into_iter().chain(edges.clone());
        let ends = edges.chain([last.window.end()]);
        let window = |(start, end): (Timestamp, Timestamp)| {
            // They come from outside, so they can be any numbers.
            let length = end.as_millis().checked_sub(start.as_millis());
            match length {
                Some(length) if length > 0 && length % STEP == 0 => {
                    TimeWindow::new(start, end).map_err(|_| BadEdges)
                }
                _ => Err(BadEdges),
            }
        };
        starts.zip(ends).map(window).collect()
    }
}

/// Where the edges between the phases come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Edges {
    #[default]
    Guessed,
    /// A person moved them.
    Moved,
    /// The guess counts. A person moved them for other files or settings, or for other phases.
    SetAside,
}

/// What the rows of a run are grouped by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum GroupedBy {
    /// The elements of the script.
    Script,
    /// There is no script that can be used.
    Label,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct MeasuredPhase {
    pub phase: Phase,
    pub figures: Vec<Figures>,
}

/// 10 s of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TimePoint {
    /// Their start.
    pub at: Timestamp,
    /// The most at one time. `None` when the results don't say.
    pub users: Option<u64>,
    /// Of the samples that start in them. `None` without any.
    pub p90: Option<Millis>,
}

/// The one element that the chart of a run shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct MainAction {
    pub of: SampleOf,
    /// It can be a request too.
    pub kind: SampleKind,
    /// One after the other, over the whole run.
    pub points: Vec<TimePoint>,
}

/// A run against the limits of its campaign.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Judged {
    pub verdicts: SlaVerdicts,
    pub detected: Detected,
    /// `None` for the baseline itself, and as long as the campaign has none with figures.
    pub against: Option<Compared>,
}

/// An element of the script that a result is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct NamedElement {
    pub id: ElementId,
    /// From the thread group down to its own.
    pub names: Vec<String>,
    /// A user action that is in no other one, or a request in none.
    pub is_transaction: bool,
}

/// 10 s of a [`Scenario`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ScenarioPoint {
    /// Their start.
    pub at: Timestamp,
    /// The most at one time. `None` when the results don't say.
    pub users: Option<u64>,
    /// Of the samples that start in them. `None` without any.
    pub average: Option<Millis>,
    pub samples: u64,
    pub failures: u64,
}

/// Samples over the whole run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Totals {
    /// Never 0.
    pub samples: u64,
    pub failures: u64,
    pub average: Millis,
    pub p90: Millis,
    pub p95: Millis,
    pub p99: Millis,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ScenarioRow {
    pub of: SampleOf,
    pub kind: SampleKind,
    pub totals: Totals,
    /// What was over its limit in the whole run. Empty without confirmed limits.
    pub broke: Vec<Limit>,
}

/// The whole run, or one of its main thread groups.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Scenario {
    /// `None` for the whole run.
    pub name: Option<String>,
    /// How many different user actions it has.
    pub actions: u64,
    /// Of the planned users. `None` for the whole run, and when the script doesn't say.
    pub share: Option<Ratio>,
    /// One for every 10 s, over the whole run. They count the same samples as `all`.
    pub points: Vec<ScenarioPoint>,
    /// All its user actions together, without those inside another one. Without user actions, all
    /// its requests. `None` without samples.
    pub all: Option<Totals>,
    /// Its user actions and requests, in the order of the script.
    pub rows: Vec<ScenarioRow>,
}

/// What the analysis of a run shows. It is stored, so a new field needs a default for older ones.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AnalysisResult {
    pub grouped_by: GroupedBy,
    /// What the phases go by.
    pub source: PhaseSource,
    /// One after the other, over the whole run. Everything else goes by these.
    pub phases: Vec<MeasuredPhase>,
    #[serde(default)]
    pub edges: Edges,
    /// The phases as they were guessed. The same ones, unless a person moved their edges.
    #[serde(default)]
    pub guess: Vec<Phase>,
    /// The time that doesn't count in the figures, the verdicts and what differs from the baseline,
    /// because the board says so. In the order of time, on whole buckets of 10 s, and never in the
    /// ramp-up. What is detected still goes by all of the run.
    #[serde(default)]
    pub left_out: Vec<TimeWindow>,
    /// Of the whole run.
    pub figures: Vec<Figures>,
    /// Failed requests that never reached the server, because the load generator had no ports or
    /// memory left.
    #[serde(default)]
    pub own_failures: u64,
    /// The run breaks its limits, and would keep all of them without those. Without confirmed
    /// limits, they are at least half of its failures.
    #[serde(default)]
    pub own_failures_decide: bool,
    /// `None` without rows.
    pub main: Option<MainAction>,
    /// `None` until a person confirmed the limits.
    pub judged: Option<Judged>,
    /// What has figures or limits, in the order of the script.
    #[serde(default)]
    pub elements: Vec<NamedElement>,
    /// The whole run first, then each main thread group in the order of the script. Empty in older
    /// results, and without rows.
    #[serde(default)]
    pub scenarios: Vec<Scenario>,
    /// What stands out without anyone asking. Mostly empty.
    #[serde(default)]
    pub clues: Vec<Clue>,
    /// The column of the results that the tester added by `sample_variables`, such as a pod.
    /// `None` with too many different values for a place.
    #[serde(default)]
    pub recorded: Option<String>,
    /// Of the requests that took the most time altogether, the longest first. Empty when the
    /// results don't say.
    #[serde(default)]
    pub time_split: Vec<TimeSplit>,
    /// `None` in older results, and when the rows don't say how many threads there were.
    #[serde(default)]
    pub load: Option<RunLoad>,
    /// `None` in older results, and without rows.
    #[serde(default)]
    pub capacity: Option<Capacity>,
}

/// How much load a run showed that the application takes. Only what was measured, on levels where
/// the users stayed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Capacity {
    /// It kept its limits at this load, and not at the next one.
    UpTo {
        kept: HeldLoad,
        broke: Broke,
        /// It kept them again with so many users, more than those at which it broke.
        kept_again: Option<u64>,
    },
    /// It kept its limits at every load that could be judged.
    AtLeast {
        kept: HeldLoad,
        /// No higher load was held. Otherwise, a higher one had too few samples.
        is_highest: bool,
    },
    /// It didn't keep them at the lowest load that could be judged.
    NotAt {
        broke: Broke,
        /// No lower load was held. Otherwise, a lower one had too few samples.
        is_lowest: bool,
        kept_again: Option<u64>,
    },
    /// Nobody said what is allowed. The highest load that was held.
    WithoutLimits {
        highest: HeldLoad,
    },
    Unknown {
        why: WhyUnknown,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct HeldLoad {
    pub users: u64,
    /// Requests per second, in thousandths. `None` when the results only have user actions.
    pub throughput: Option<u64>,
    /// How many limits couldn't be checked there.
    pub unchecked: usize,
}

/// What went wrong first when there was more load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Broke {
    pub users: u64,
    pub how: HowItBroke,
    /// The worst first. Never empty.
    pub of: Vec<SampleOf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum HowItBroke {
    OverLimit,
    /// An incident that lasted until the end of the level.
    UntilTheEnd,
    /// It got slower and slower.
    Drift,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum WhyUnknown {
    NoLevel,
    NoUsers,
    NoScript,
    TooFewSamples,
    LoadGenerator,
}

/// What the load really was, next to what the script planned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct RunLoad {
    /// Load generators, as far as the files and the names of the threads tell them apart.
    pub generators: u32,
    /// Some file already held the users of all its load generators in every row, so they weren't
    /// added up once more.
    pub counted_once: bool,
    /// `None` when the script doesn't say it, such as when loops end the test.
    pub planned: Option<PlannedUsers>,
    /// In any 10 s.
    pub most_users: u64,
    /// Of the time that users were on their way through the script, the part in which they had no
    /// request running. The wait before they start it again doesn't count. `None` when the results
    /// don't show it, such as when they only have user actions.
    pub without_request: Option<Ratio>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PlannedUsers {
    /// At once, on all load generators together.
    pub users: u64,
    /// The default of a property, for which the command line may have given another number.
    pub by_property: bool,
}

/// Something in a run that is worth a look.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Clue {
    pub seen: Seen,
    /// When it was seen, from the beginning to the end. `None` when nobody knows, as in older results.
    #[serde(default)]
    pub window: Option<TimeWindow>,
    pub confidence: Confidence,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Seen {
    /// More users only waited longer.
    HiddenLimit {
        /// Requests per second, in thousandths, with the most users.
        throughput: u64,
        /// It already was as high with so many.
        users: u64,
        most_users: u64,
    },
    /// Most of the slow or failed ones of a request came from the same place.
    Shared {
        by: SharedBy,
        of: SampleOf,
        window: TimeWindow,
        /// They failed. Otherwise they were slow.
        failed: bool,
        /// How many of them came from there, and how many of all.
        among_them: Ratio,
        among_all: Ratio,
    },
    /// Many requests were slow at once, again and again, with the same time between.
    Rhythm {
        /// From the beginning of one time to the next, at least and at most.
        shortest: Millis,
        longest: Millis,
        times: u64,
        first: Timestamp,
    },
    /// A request failed for a short moment again and again, with the same time between.
    FailureRhythm {
        of: SampleOf,
        /// From the beginning of one moment to the next, at least and at most.
        shortest: Millis,
        longest: Millis,
        /// When each began.
        at: Vec<Timestamp>,
        /// In all of these moments, without those that go back to another request.
        failures: u64,
        codes: Vec<FailureCode>,
    },
    /// It got slower and slower without more users.
    Drift {
        /// The request that rose most. Its medians in the first and the last part of `window`.
        of: SampleOf,
        from: Millis,
        to: Millis,
        window: TimeWindow,
        /// How many other requests did too.
        others: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum SharedBy {
    LoadGenerator {
        name: String,
    },
    /// The first results file of the run is 1.
    File {
        number: u32,
    },
    /// A value that the tester saved with each request, such as the pod that answered.
    Recorded {
        column: String,
        value: String,
    },
    /// The names of their threads.
    Users {
        names: Vec<String>,
    },
}

/// Where the average time of a request went. Only those count that worked and say it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TimeSplit {
    pub of: SampleOf,
    pub samples: u64,
    /// The three parts add up to the average.
    pub connecting: Millis,
    /// For the first byte.
    pub waiting: Millis,
    pub receiving: Millis,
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// What they ended with. Empty when the results don't say.
    pub code: String,
    /// The load generator itself made the first one fail, for want of ports or memory.
    #[serde(default)]
    pub is_own: bool,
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
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Limit {
    Average(Millis),
    Percentile(Percentile, Millis),
    ErrorRate(Ratio),
}

/// The limits of a user action or a request. What isn't there isn't checked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Slas {
    /// For every transaction: a user action that is in no other one, or a request in none.
    pub default: Limits,
    /// By the name of a user action or a request.
    pub overrides: BTreeMap<String, Limits>,
}

impl Slas {
    /// Whether nothing at all is limited.
    pub fn is_empty(&self) -> bool {
        let mut all = self.overrides.values().chain([&self.default]);
        all.all(|limits| limits.list().is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Outcome {
    Kept,
    Broken,
    /// Too few samples to say.
    TooFew,
}

/// One limit against a part of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LimitCheck {
    pub samples: u64,
    pub measured: Amount,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SlaVerdict {
    pub element: ElementId,
    pub limit: Limit,
    pub run: LimitCheck,
    /// One for each phase. `None` without samples in it.
    pub phases: Vec<Option<LimitCheck>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SlaVerdicts {
    /// In the order of the script.
    pub verdicts: Vec<SlaVerdict>,
    /// They have limits, but the results have nothing about them.
    pub without_samples: Vec<ElementId>,
    /// Overrides whose name nothing has that runs and writes results.
    pub unknown: Vec<String>,
}

/// What is out of line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Measure {
    /// Without the failures that go back to another one.
    Errors,
    Limit(Limit),
    /// Of the samples that worked.
    Percentile(Percentile),
    /// Requests per second and active thread, of a thread group.
    Throughput,
}

/// The worst comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Signal {
    Errors,
    Sla,
    Latency,
    Throughput,
}

impl Measure {
    pub fn signal(self) -> Signal {
        match self {
            Self::Errors => Signal::Errors,
            Self::Limit(_) => Signal::Sla,
            Self::Percentile(_) => Signal::Latency,
            Self::Throughput => Signal::Throughput,
        }
    }
}

/// A time in which one number of one element is out of line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Sign {
    pub of: SampleOf,
    pub measure: Measure,
    pub window: TimeWindow,
    /// What is normal, or the limit.
    pub normal: Amount,
    pub worst: Amount,
    /// Whether the worst is that of a whole level, and not of a minute in it. Only for limits.
    #[serde(default)]
    pub whole_level: bool,
    /// Whether the limit is broken in nearly all of the test. Then its window is the whole run.
    #[serde(default)]
    pub whole_test: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Course {
    /// Up to 2 minutes.
    Spike,
    Burst,
    /// It lasts until its phase ends.
    Shift,
}

/// What begins while users are added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Ramp {
    /// It ends while they are still added.
    WarmUp,
    /// It is still there with all of them.
    Break {
        /// How many there were when it began. 0 when nobody knows.
        users: u64,
        /// It ends before the step does.
        recovers: bool,
    },
}

/// Which limits an incident breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Breaks {
    /// One of the whole run.
    Run,
    /// One for a while.
    Window,
    Nothing,
}

/// Most failures of a request took as long as each other, so something gave up then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Timeout {
    pub of: SampleOf,
    pub after: Millis,
    /// How many of its failures took about that long. 0 in older results.
    #[serde(default)]
    pub failures: u64,
}

/// Failed requests that ended with the same code. A board keeps them too, so no name here changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct FailureCode {
    /// Empty when the results don't say.
    pub code: String,
    /// The most frequent one with this code. Empty when the results don't say.
    pub message: String,
    pub failures: u64,
    /// They go back to those that failed first.
    pub is_consequence: bool,
}

/// The request in which more than half of the later failures of an incident began. Without those of
/// the load generator itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Began {
    pub request: ElementId,
    /// Its own, in the time of the incident, without those that go back to another request.
    pub failures: u64,
    /// The most frequent one of its own. Empty when the results don't say.
    pub code: String,
    pub message: String,
    /// Requests that failed after it and need it.
    pub later: u64,
}

/// Signs at the same time, with what they led to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Incident {
    /// The worst of its signs.
    pub signal: Signal,
    pub course: Course,
    pub breaks: Breaks,
    pub window: TimeWindow,
    /// When it begins while users are added.
    pub ramp: Option<Ramp>,
    /// Positions in the phases of the run.
    pub phases: Vec<usize>,
    /// By element, in the order of the script.
    pub signs: Vec<Sign>,
    /// For the requests in its signs, in the same order.
    #[serde(default)]
    pub timeouts: Vec<Timeout>,
    /// Of the requests that failed first, and then of those that failed because of it, each with the
    /// most frequent first. Empty when nothing failed.
    #[serde(default)]
    pub codes: Vec<FailureCode>,
    /// Elements with failures that go back to this, and how many.
    pub consequences: BTreeMap<ElementId, u64>,
    /// Nothing when no request is behind most of them.
    #[serde(default)]
    pub began: Option<Began>,
    /// Failed ones if it is about errors, otherwise all in its time. Those of user actions only
    /// count when no request is affected.
    pub samples: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum NoteKind {
    /// Slow at the beginning, and better while users are still added.
    WarmUp,
    /// Slower while there are more users, and never slower than usual with so many.
    RisesWithUsers,
    /// A whole step is slower than the one before, with more users.
    SlowerStep,
}

/// Slowness that is no incident.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Note {
    pub kind: NoteKind,
    pub window: TimeWindow,
    /// How many there were when it began. 0 when nobody knows.
    pub users: u64,
    /// By element, in the order of the script.
    pub signs: Vec<Sign>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Detected {
    /// The most important first.
    pub incidents: Vec<Incident>,
    /// In the order of time.
    pub notes: Vec<Note>,
}

/// One number of one element in a phase that is clearly better or worse than in the baseline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Difference {
    pub of: SampleOf,
    pub kind: SampleKind,
    pub measure: Measure,
    /// The position in the phases of this run.
    pub phase: usize,
    /// What the baseline has.
    pub before: Amount,
    pub now: Amount,
    pub is_better: bool,
    /// How far its median moved within the baseline, in percent. Only when that is more than the
    /// difference.
    #[serde(default)]
    pub moved_alone: Option<u32>,
}

/// A run against the baseline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AgainstBaseline {
    /// The most at one time. 0 when nobody knows.
    pub users: u64,
    pub baseline_users: u64,
    /// How many requests and user actions have enough samples in both runs, of how many.
    pub compared: usize,
    pub elements: usize,
    /// The positions of the phases in which any of them has.
    pub phases: Vec<usize>,
    /// Phase by phase, each in the order of the script.
    pub differences: Vec<Difference>,
    /// One for each phase that is worse. In its signs, normal is what the baseline has.
    pub incidents: Vec<Incident>,
    /// How far the median of a typical request moves within the baseline, in percent. Two whole runs
    /// usually differ by more. `None` when the baseline is too short to say it.
    #[serde(default)]
    pub noise: Option<u32>,
    /// Set when the runs differ as a whole. Then there is no noise to speak of.
    #[serde(default)]
    pub as_a_whole: Option<AsAWhole>,
}

/// How the requests of two runs that differ as a whole moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum AsAWhole {
    /// Nearly all of them.
    Faster,
    /// Nearly all of them.
    Slower,
    /// A typical one moved far, but not all in the same direction.
    Mixed,
}

impl AgainstBaseline {
    /// With other load, being slower says little.
    pub fn is_same_load(&self) -> bool {
        let (fewer, more) = (
            self.users.min(self.baseline_users),
            self.users.max(self.baseline_users),
        );
        fewer == 0 || more * 10 <= fewer * 11
    }
}

/// A run against the baseline of its campaign.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Compared {
    pub baseline: RunId,
    /// When false, a difference can come from the test itself.
    pub same_scripts: bool,
    /// When false, the comparison is only for information.
    pub same_load: bool,
    pub comparison: AgainstBaseline,
}

#[cfg(test)]
mod tests {
    use super::{
        BadEdges, Limits, Millis, MovedEdges, Percentile, Phase, PhaseKind, Ratio, Slas,
        TimeWindow, Timestamp,
    };

    fn phases(kinds: &[PhaseKind], edges: &[i64]) -> Vec<Phase> {
        let windows = edges.windows(2).map(|pair| {
            let at = Timestamp::from_millis;
            TimeWindow::new(at(pair[0]), at(pair[1])).unwrap()
        });
        let phase = |(&kind, window)| Phase {
            kind,
            window,
            users: 5,
        };
        kinds.iter().zip(windows).map(phase).collect()
    }

    #[test]
    fn edges_only_go_where_every_phase_keeps_10_s() {
        use PhaseKind::{Climb, RampDown, RampUp, Steady};
        let guess = phases(
            &[RampUp, Steady, RampDown],
            &[20_000, 50_000, 90_000, 120_000],
        );
        let on = |edges: &[i64], other: &[Phase]| {
            let moved = MovedEdges {
                edges: edges.iter().copied().map(Timestamp::from_millis).collect(),
                guess: guess.clone(),
            };
            let windows = moved.on(other)?;
            let ends = windows.iter().map(|one| one.end().as_millis());
            Ok::<_, BadEdges>(ends.collect::<Vec<_>>())
        };
        assert_eq!(
            on(&[30_000, 40_000], &guess),
            Ok(vec![30_000, 40_000, 120_000])
        );
        assert_eq!(
            on(&[100_000, 110_000], &guess),
            Ok(vec![100_000, 110_000, 120_000])
        );
        for wrong in [
            &[][..],
            &[50_000],
            &[50_000, 60_000, 70_000],
            &[20_000, 90_000],
            &[50_000, 120_000],
            &[50_000, 50_000],
            &[90_000, 50_000],
            &[50_001, 90_000],
            &[50_000, 130_000],
            &[i64::MIN, 90_000],
            &[50_000, i64::MAX],
        ] {
            assert_eq!(on(wrong, &guess), Err(BadEdges), "{wrong:?}");
        }

        // Another guess of the same kinds is fine, as long as the run reaches that far.
        let longer = phases(&[RampUp, Steady, RampDown], &[0, 10_000, 20_000, 200_000]);
        assert_eq!(
            on(&[50_000, 90_000], &longer),
            Ok(vec![50_000, 90_000, 200_000])
        );
        let shorter = phases(
            &[RampUp, Steady, RampDown],
            &[20_000, 30_000, 40_000, 90_000],
        );
        assert_eq!(on(&[50_000, 90_000], &shorter), Err(BadEdges));
        let other = phases(&[RampUp, Steady, Climb], &[20_000, 50_000, 90_000, 120_000]);
        assert_eq!(on(&[50_000, 90_000], &other), Err(BadEdges));
        assert_eq!(on(&[50_000, 90_000], &[]), Err(BadEdges));
    }

    #[test]
    fn limits_read_back_as_written() {
        let limits = Limits {
            average: None,
            percentiles: [(Percentile::P90, Millis(2_000))].into(),
            error_rate: Some(Ratio::new(10_000).unwrap()),
        };
        let slas = Slas {
            default: Limits::default(),
            overrides: [("Pay".to_owned(), limits)].into(),
        };
        let text = serde_json::to_string(&slas).unwrap();
        let expected = concat!(
            r#"{"default":{"average":null,"percentiles":{},"error_rate":null},"#,
            r#""overrides":{"Pay":{"average":null,"percentiles":{"90":2000},"error_rate":10000}}}"#
        );
        assert_eq!(text, expected);
        assert_eq!(serde_json::from_str::<Slas>(&text).unwrap(), slas);
        assert!(serde_json::from_str::<Slas>(&text.replace("90", "101")).is_err());
        assert!(!slas.is_empty());
        assert!(Slas::default().is_empty());
    }
}
