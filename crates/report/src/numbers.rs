//! Numbers and times as people read them.

use jiff::Timestamp as Instant;
use jiff::tz::TimeZone;
use redthread_core::{Amount, Limit, Measure, Millis, Ratio, TimeWindow, Timestamp};

use crate::words::{AmountWords, LimitWords, MetricWords, fill};

const MINUTE: i64 = 60_000;

/// With a comma between thousands.
pub(crate) fn count(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// `value` divided by 10 to the power of `scale`, rounded, with at most `places` decimals.
fn decimal(value: u64, scale: u32, places: u32) -> String {
    let unit = 10_u64.pow(scale - places);
    let rounded = value.saturating_add(unit / 2) / unit;
    let one = 10_u64.pow(places);
    let (whole, rest) = (rounded / one, rounded % one);
    if places == 0 {
        return count(whole);
    }
    format!("{}.{rest:0width$}", count(whole), width = places as usize)
}

fn trimmed(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

fn written(amount: Amount, places: u32, words: &AmountWords) -> String {
    match amount {
        Amount::Time { millis } if millis.0 < 1_000 => {
            fill(&words.millis, &[("count", &count(millis.0))])
        }
        Amount::Time { millis } => {
            let seconds = decimal(millis.0, 3, places.min(3));
            fill(&words.seconds, &[("count", trimmed(&seconds))])
        }
        Amount::Share { ratio } => {
            let percent = decimal(ratio.millionths().into(), 4, places.min(4));
            fill(&words.percent, &[("count", trimmed(&percent))])
        }
        Amount::PerSecond { thousandths } => trimmed(&decimal(thousandths, 3, 3)).to_owned(),
    }
}

pub(crate) fn amount(amount: Amount, words: &AmountWords) -> String {
    written(amount, 2, words)
}

/// A value next to the one it is compared with. Two that differ never look the same.
pub(crate) fn beside(value: Amount, other: Amount, words: &AmountWords) -> (String, String) {
    let pair = |places| (written(value, places, words), written(other, places, words));
    let short = pair(2);
    if short.0 == short.1 && value != other {
        pair(4)
    } else {
        short
    }
}

/// For a table, where the head names the unit.
pub(crate) fn seconds(time: Millis) -> String {
    decimal(time.0, 3, 2)
}

/// For a table, where the head names the unit.
pub(crate) fn percent(ratio: Ratio) -> String {
    decimal(ratio.millionths().into(), 4, 1)
}

/// From 10 on, a part of a request says nothing. In thousandths.
pub(crate) fn per_second(thousandths: u64) -> String {
    let places = u32::from(thousandths < 10_000);
    trimmed(&decimal(thousandths, 3, places)).to_owned()
}

pub(crate) fn metric(measure: Measure, words: &MetricWords) -> String {
    match measure {
        Measure::Errors | Measure::Limit(Limit::ErrorRate(_)) => words.errors.clone(),
        Measure::Limit(Limit::Average(_)) => words.average.clone(),
        Measure::Limit(Limit::Percentile(one, _)) | Measure::Percentile(one) => fill(
            &words.percentile,
            &[("percent", &one.percent().to_string())],
        ),
        Measure::Throughput => words.throughput.clone(),
    }
}

pub(crate) fn allowed(limit: Limit) -> Amount {
    match limit {
        Limit::Average(millis) | Limit::Percentile(_, millis) => Amount::Time { millis },
        Limit::ErrorRate(ratio) => Amount::Share { ratio },
    }
}

pub(crate) fn limit(limit: Limit, words: &LimitWords, amounts: &AmountWords) -> String {
    let most = amount(allowed(limit), amounts);
    let percent = match limit {
        Limit::Percentile(one, _) => one.percent().to_string(),
        _ => String::new(),
    };
    let line = match limit {
        Limit::Average(_) => &words.average,
        Limit::Percentile(..) => &words.percentile,
        Limit::ErrorRate(_) => &words.errors,
    };
    fill(line, &[("limit", &most), ("percent", &percent)])
}

/// Days and times of day in the time zone of the report.
#[derive(Clone, Debug)]
pub(crate) struct Clock<'a>(pub &'a TimeZone);

impl Clock<'_> {
    fn at(&self, time: Timestamp, format: &str) -> String {
        // Only for a time that no calendar has.
        let instant = Instant::from_millisecond(time.as_millis()).unwrap_or_default();
        let there = instant.to_zoned_datetime(self.0.clone());
        there.strftime(format).to_string()
    }

    pub fn day(&self, time: Timestamp) -> String {
        self.at(time, "%-d %B %Y")
    }

    pub fn minute(&self, time: Timestamp) -> String {
        self.at(time, "%H:%M")
    }

    /// Start and end, with seconds only when they matter.
    pub fn hours(&self, window: TimeWindow) -> (String, String) {
        let ends = [window.start(), window.end()];
        let is_whole = ends.iter().all(|it| it.as_millis() % MINUTE == 0);
        let format = if is_whole { "%H:%M" } else { "%H:%M:%S" };
        (self.at(ends[0], format), self.at(ends[1], format))
    }

    /// Of a whole run, where a few seconds say nothing.
    pub fn minutes(&self, window: TimeWindow) -> (String, String) {
        (
            self.at(window.start(), "%H:%M"),
            self.at(window.end(), "%H:%M"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> AmountWords {
        let [millis, seconds, percent] = ["{count} ms", "{count} s", "{count}%"].map(str::to_owned);
        AmountWords {
            millis,
            seconds,
            percent,
        }
    }

    fn time(millis: u64) -> Amount {
        Amount::Time {
            millis: Millis(millis),
        }
    }

    #[test]
    fn numbers_are_short_and_never_hide_a_difference() {
        let share = |millionths| Amount::Share {
            ratio: Ratio::new(millionths).unwrap(),
        };
        for (value, text) in [
            (time(850), "850 ms"),
            (time(2_000), "2 s"),
            (time(4_216), "4.22 s"),
            (time(1_234_500), "1,234.5 s"),
            (share(10_000), "1%"),
            (share(123_456), "12.35%"),
            (share(0), "0%"),
            (share(1_000_000), "100%"),
        ] {
            assert_eq!(amount(value, &words()), text);
        }
        let (value, limit) = beside(time(2_004), time(2_000), &words());
        assert_eq!((value.as_str(), limit.as_str()), ("2.004 s", "2 s"));
        let (value, limit) = beside(share(10_001), share(10_000), &words());
        assert_eq!((value.as_str(), limit.as_str()), ("1.0001%", "1%"));
        assert_eq!(seconds(Millis(1_999)), "2.00");
        assert_eq!(percent(Ratio::new(4_449).unwrap()), "0.4");
        assert_eq!(
            [count(999), count(1_000), count(1_234_567)].join(" "),
            "999 1,000 1,234,567"
        );
    }
}
