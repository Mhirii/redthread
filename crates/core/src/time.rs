//! Times of our own: this crate can't depend on a date library, so `service` converts.

use serde::{Deserialize, Serialize};

/// Milliseconds since 1970, UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Timestamp(i64);

impl Timestamp {
    pub fn from_millis(millis: i64) -> Self {
        Self(millis)
    }

    pub fn as_millis(self) -> i64 {
        self.0
    }
}

/// A length of time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Millis(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the end is before the start")]
pub struct EndBeforeStart;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "UncheckedWindow")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TimeWindow {
    start: Timestamp,
    end: Timestamp,
}

impl TimeWindow {
    pub fn new(start: Timestamp, end: Timestamp) -> Result<Self, EndBeforeStart> {
        if end < start {
            return Err(EndBeforeStart);
        }
        Ok(Self { start, end })
    }

    pub fn start(self) -> Timestamp {
        self.start
    }

    pub fn end(self) -> Timestamp {
        self.end
    }
}

#[derive(Deserialize)]
struct UncheckedWindow {
    start: Timestamp,
    end: Timestamp,
}

impl TryFrom<UncheckedWindow> for TimeWindow {
    type Error = EndBeforeStart;

    fn try_from(window: UncheckedWindow) -> Result<Self, EndBeforeStart> {
        Self::new(window.start, window.end)
    }
}

#[cfg(test)]
mod tests {
    use super::{TimeWindow, Timestamp};

    #[test]
    fn a_window_never_runs_backwards() {
        let at = Timestamp::from_millis;
        assert!(TimeWindow::new(at(2), at(1)).is_err());
        assert!(TimeWindow::new(at(1), at(1)).is_ok());

        let text = r#"{"start":1,"end":2}"#;
        let window: TimeWindow = serde_json::from_str(text).unwrap();
        assert_eq!(window, TimeWindow::new(at(1), at(2)).unwrap());
        assert_eq!(serde_json::to_string(&window).unwrap(), text);
        assert!(serde_json::from_str::<TimeWindow>(r#"{"start":2,"end":1}"#).is_err());
    }
}
