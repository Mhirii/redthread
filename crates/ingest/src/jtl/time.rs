//! The formats JMeter and its users give to `timeStamp`.

use jiff::civil::DateTime;
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Timestamp};

use super::Settings;
use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateOrder {
    YearFirst,
    DayFirst,
    MonthFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeFormat {
    /// Milliseconds since 1970, JMeter's default.
    Milliseconds,
    Text(DateOrder),
}

/// 2000-01-01 and 2101-01-01. A number outside is most likely seconds or nanoseconds.
const MILLIS: std::ops::Range<i64> = 946_684_800_000..4_133_980_800_000;

/// A written date and time, before anyone knows which number is the day.
struct Parts {
    /// The three date numbers and how many digits each has.
    date: [(u16, u8); 3],
    hour: i8,
    minute: i8,
    second: i8,
    nanos: i32,
    fraction: bool,
    /// Seconds east of UTC.
    offset: Option<i32>,
}

enum Value {
    Millis(Option<i64>),
    Text(Parts),
}

fn value(text: &str) -> Option<Value> {
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        let millis = text.parse().ok().filter(|millis| MILLIS.contains(millis));
        return Some(Value::Millis(millis));
    }
    parts(text).map(Value::Text)
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn number(&mut self, min: u8, max: u8) -> Option<(u32, u8)> {
        let mut value = 0;
        let mut digits = 0;
        while digits < max {
            match self.bytes.get(self.at) {
                Some(b) if b.is_ascii_digit() => value = value * 10 + u32::from(b - b'0'),
                _ => break,
            }
            self.at += 1;
            digits += 1;
        }
        (digits >= min).then_some((value, digits))
    }

    fn take(&mut self, any: &[u8]) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        any.contains(&byte).then(|| {
            self.at += 1;
            byte
        })
    }
}

fn parts(text: &str) -> Option<Parts> {
    let mut cursor = Cursor {
        bytes: text.as_bytes(),
        at: 0,
    };
    let mut date = [(0, 0); 3];
    for (index, slot) in date.iter_mut().enumerate() {
        if index > 0 {
            cursor.take(b"/-.")?;
        }
        let (value, digits) = cursor.number(1, 4)?;
        *slot = (u16::try_from(value).ok()?, digits);
    }
    cursor.take(b" T")?;
    let hour = cursor.number(1, 2)?.0;
    cursor.take(b":")?;
    let minute = cursor.number(2, 2)?.0;
    let mut second = 0;
    let mut nanos = 0;
    let mut fraction = false;
    if cursor.take(b":").is_some() {
        second = cursor.number(2, 2)?.0;
        if cursor.take(b".,").is_some() {
            let (value, digits) = cursor.number(1, 9)?;
            nanos = value * 10_u32.pow(u32::from(9 - digits));
            fraction = true;
        }
    }
    let offset = match cursor.take(b"Z+-") {
        None => None,
        Some(b'Z') => Some(0),
        Some(sign) => {
            let hours = cursor.number(2, 2)?.0;
            cursor.take(b":");
            let minutes = cursor.number(2, 2)?.0;
            let seconds = i32::try_from(hours * 3600 + minutes * 60).ok()?;
            Some(if sign == b'-' { -seconds } else { seconds })
        }
    };
    (cursor.at == cursor.bytes.len()).then_some(Parts {
        date,
        hour: i8::try_from(hour).ok()?,
        minute: i8::try_from(minute).ok()?,
        second: i8::try_from(second).ok()?,
        nanos: i32::try_from(nanos).ok()?,
        fraction,
        offset,
    })
}

/// Whether this looks like a time at all.
pub(crate) fn is_time(text: &str) -> bool {
    match value(text) {
        Some(Value::Millis(millis)) => millis.is_some(),
        Some(Value::Text(_)) => true,
        None => false,
    }
}

/// What the sampled times say about the format.
#[derive(Default)]
pub(crate) struct Formats {
    millis: u64,
    text: u64,
    year_first: u64,
    day_first: bool,
    month_first: bool,
    first_text_line: u64,
    fraction: bool,
}

impl Formats {
    pub(crate) fn add(&mut self, text: &str, line: u64) {
        match value(text) {
            Some(Value::Millis(Some(_))) => self.millis += 1,
            Some(Value::Text(parts)) => {
                if self.text == 0 {
                    self.first_text_line = line;
                }
                self.text += 1;
                self.fraction |= parts.fraction;
                let [(first, digits), (second, _), _] = parts.date;
                if digits == 4 {
                    self.year_first += 1;
                } else {
                    // With two digits everywhere, the first number may as well be the year.
                    let short = parts.date.iter().all(|&(_, digits)| digits == 2);
                    self.day_first |= first > 12 && !short;
                    self.month_first |= second > 12;
                }
            }
            _ => {}
        }
    }

    /// Whether the times are text without a fraction of a second.
    pub(super) fn whole_seconds(&self) -> bool {
        self.text > self.millis && !self.fraction
    }

    /// `None` when no sampled value was a time.
    pub(crate) fn decide(&self, settings: &Settings) -> Result<Option<TimeFormat>, Error> {
        if self.millis >= self.text {
            return Ok((self.millis > 0).then_some(TimeFormat::Milliseconds));
        }
        let order = if self.year_first * 2 > self.text {
            DateOrder::YearFirst
        } else if self.day_first {
            DateOrder::DayFirst
        } else if self.month_first {
            DateOrder::MonthFirst
        } else {
            settings.date_order.ok_or(Error::AmbiguousDate {
                line: self.first_text_line,
            })?
        };
        Ok(Some(TimeFormat::Text(order)))
    }
}

/// Reads times of one format.
pub(crate) struct Clock {
    pub(super) format: TimeFormat,
    zone: TimeZone,
    zone_given: bool,
    /// A time without an offset was read as UTC.
    pub(crate) guessed: bool,
}

/// A time, and whether reading it took a guess at the zone.
#[derive(Clone, Copy)]
pub(crate) struct Moment {
    pub(crate) at: Timestamp,
    pub(crate) guessed: bool,
    /// It is written without an offset, whether a zone was given or not.
    pub(crate) without_zone: bool,
}

impl Clock {
    pub(crate) fn new(format: TimeFormat, settings: &Settings) -> Self {
        Self {
            format,
            zone: settings.zone.clone().unwrap_or(TimeZone::UTC),
            zone_given: settings.zone.is_some(),
            guessed: false,
        }
    }

    /// `None` when the text isn't a time of this format.
    pub(crate) fn read(&self, text: &str) -> Option<Moment> {
        let order = match self.format {
            TimeFormat::Milliseconds => {
                let Value::Millis(Some(millis)) = value(text)? else {
                    return None;
                };
                return Some(Moment {
                    at: Timestamp::from_millisecond(millis).ok()?,
                    guessed: false,
                    without_zone: false,
                });
            }
            TimeFormat::Text(order) => order,
        };
        let parts = parts(text)?;
        let [a, b, c] = parts.date;
        let (year, month, day) = match order {
            DateOrder::YearFirst => (a, b, c),
            DateOrder::DayFirst => (c, b, a),
            DateOrder::MonthFirst => (c, a, b),
        };
        let year = match year {
            (year, 4) => year,
            (year, 2) => 2000 + year,
            _ => return None,
        };
        if month.1 > 2 || day.1 > 2 {
            return None;
        }
        let time = DateTime::new(
            i16::try_from(year).ok()?,
            i8::try_from(month.0).ok()?,
            i8::try_from(day.0).ok()?,
            parts.hour,
            parts.minute,
            parts.second,
            parts.nanos,
        )
        .ok()?;
        let at = match parts.offset {
            Some(seconds) => Offset::from_seconds(seconds).ok()?.to_timestamp(time),
            None => self.zone.to_timestamp(time),
        }
        .ok()?;
        Some(Moment {
            at,
            guessed: parts.offset.is_none() && !self.zone_given,
            without_zone: parts.offset.is_none(),
        })
    }
}

/// When a sample started and ended. `None` when the numbers leave the calendar.
pub(super) fn span(
    stamp: Timestamp,
    elapsed: SignedDuration,
    idle: Option<SignedDuration>,
    holds: super::Stamp,
) -> Option<(Timestamp, Timestamp)> {
    let whole = elapsed.checked_add(idle.unwrap_or(SignedDuration::ZERO))?;
    match holds {
        super::Stamp::Start => Some((stamp, stamp.checked_add(whole).ok()?)),
        super::Stamp::End => Some((stamp.checked_sub(whole).ok()?, stamp)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(order: DateOrder, text: &str) -> Option<String> {
        let clock = Clock::new(TimeFormat::Text(order), &Settings::default());
        Some(clock.read(text)?.at.to_string())
    }

    #[test]
    fn written_times() {
        use DateOrder::*;
        let expected = Some("2026-03-04T05:06:07.5Z".to_owned());
        assert_eq!(read(YearFirst, "2026/03/04 05:06:07.5"), expected);
        assert_eq!(read(DayFirst, "04-03-26 5:06:07,500"), expected);
        assert_eq!(read(MonthFirst, "3.4.2026T06:06:07.500+01:00"), expected);
        assert_eq!(read(YearFirst, "2026-03-04T03:36:07.5-0130"), expected);
        assert_eq!(read(YearFirst, "2026-02-30 00:00"), None);
        assert_eq!(read(DayFirst, "2026-03-04 00:00"), None);
        assert_eq!(read(YearFirst, "2026-03-04 00:00 x"), None);
    }
}
