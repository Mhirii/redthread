//! What a correct analysis of each scenario finds. The files in `expected/` are written by
//! hand from the scenario's description, never from the generator's output.

use jiff::Timestamp;
use jiff::tz::Offset;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    pub scenario: String,
    pub description: String,
    pub run: Window,
    pub ramp_up_end: Timestamp,
    /// One after the other, over the whole run.
    #[serde(default)]
    pub phases: Vec<Phase>,
    /// Offset of the local times in `metrics.csv`, which the file itself doesn't state.
    pub metrics_utc_offset: UtcOffset,
    /// Of the limits in `slas.yaml`, those that don't hold for the whole run.
    #[serde(default)]
    pub broken_limits: Vec<BrokenLimit>,
    /// What the run shows on its own.
    pub incidents: Vec<Incident>,
    /// What only shows next to another run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against_baseline: Option<AgainstBaseline>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub kind: PhaseKind,
    pub start: Timestamp,
    pub end: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhaseKind {
    RampUp,
    /// The only level.
    Steady,
    /// One of several levels.
    Step,
    /// From one level to the next.
    Climb,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrokenLimit {
    /// An outermost user action, or a request outside any.
    pub element: String,
    pub metric: Metric,
    /// The phases that break it too.
    pub phases: Vec<PhaseKind>,
}

/// Named as in the YAML of the limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    AvgMs,
    P90Ms,
    ErrorRate,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgainstBaseline {
    /// The scenario to compare with.
    pub scenario: String,
    pub incidents: Vec<Incident>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub start: Timestamp,
    pub end: Timestamp,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Incident {
    #[serde(default)]
    pub kind: IncidentKind,
    /// `None` when several elements show it. They are in `affected`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symptom: Option<Symptom>,
    /// Every element that shows it by itself, not because of another one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected: Vec<Failure>,
    /// Start times of the failing or slow symptom samples, end excluded.
    pub cause_window: Window,
    /// `None` without consequences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consequences_end_by: Option<Timestamp>,
    /// Empty when it isn't only some threads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub affected_threads: Vec<String>,
    pub consequences: Vec<Failure>,
    /// Controllers around the symptom itself, which fail with it.
    pub failed_containers: Vec<Failure>,
    /// Element paths that neither fail nor get slower.
    pub must_stay_healthy: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncidentKind {
    #[default]
    Errors,
    /// Slow enough to break a limit.
    Sla,
    Latency,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Symptom {
    /// Names from the thread group down, joined by ` > `.
    pub element: String,
    /// `${name}` stands for any text.
    pub label: String,
    pub response_code: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Failure {
    pub element: String,
    /// The JTL label of the failed or slow samples; `${name}` stands for any text.
    pub label_pattern: String,
    /// `None` when the JTL leaves the code empty.
    pub response_code: Option<String>,
    pub kind: ElementKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementKind {
    Request,
    TransactionController,
}

/// A fixed offset from UTC, written as `+01:00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcOffset(pub Offset);

impl Serialize for UtcOffset {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let seconds = self.0.seconds();
        let sign = if seconds < 0 { '-' } else { '+' };
        let minutes = seconds.unsigned_abs() / 60;
        let text = format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60);
        serializer.serialize_str(&text)
    }
}

impl<'de> Deserialize<'de> for UtcOffset {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse_offset(&text)
            .map(Self)
            .ok_or_else(|| de::Error::custom(format!("{text} is not an offset like +01:00")))
    }
}

fn parse_offset(text: &str) -> Option<Offset> {
    let (sign, rest) = match text.split_at_checked(1)? {
        ("+", rest) => (1, rest),
        ("-", rest) => (-1, rest),
        _ => return None,
    };
    let (hours, minutes) = rest.split_once(':')?;
    let seconds = hours.parse::<i32>().ok()? * 3600 + minutes.parse::<i32>().ok()? * 60;
    Offset::from_seconds(sign * seconds).ok()
}
