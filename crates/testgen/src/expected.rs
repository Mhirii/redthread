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
    /// Offset of the local times in `metrics.csv`, which the file itself doesn't state.
    pub metrics_utc_offset: UtcOffset,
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
    pub symptom: Symptom,
    /// Start times of the failing symptom samples, end excluded.
    pub cause_window: Window,
    pub consequences_end_by: Timestamp,
    pub affected_threads: Vec<String>,
    pub consequences: Vec<Failure>,
    /// Controllers around the symptom itself, which fail with it.
    pub failed_containers: Vec<Failure>,
    /// Element paths that have no failed sample.
    pub must_stay_healthy: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Symptom {
    /// Names from the thread group down, joined by ` > `.
    pub element: String,
    pub label: String,
    pub response_code: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Failure {
    pub element: String,
    /// The JTL label of the failed samples; `${name}` stands for any text.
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
