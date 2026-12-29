//! What CSV and XML share: the kind of a row, which rows are nested, and the count of broken ones.

use std::collections::HashMap;

use jiff::{SignedDuration, Timestamp};

use super::{FIRST_BROKEN, Row, RowKind};
use crate::Error;

pub(super) fn kind(message: Option<&str>, data_type: &str, url: Option<&str>) -> RowKind {
    let message = message.unwrap_or("");
    if message.starts_with("Number of samples in transaction") {
        RowKind::Transaction
    } else if message.is_empty() && data_type.is_empty() && url.is_none() {
        RowKind::Unknown
    } else {
        RowKind::Request
    }
}

/// More threads than any test has, few enough to hold.
const THREADS: usize = 100_000;
/// A longer thread name or label isn't remembered, so that memory stays bounded.
const LONGEST: usize = 1_000;

#[derive(Default)]
struct Request {
    label: String,
    start: Timestamp,
    end: Timestamp,
    /// The numbers of the last sub-result: `[1, 0]` after `<label>-1-0`.
    path: Vec<u32>,
    /// Rows named by their address may still be this one's.
    by_address: bool,
}

impl Request {
    /// Makes `row` the request that sub-results are now looked for.
    fn follow(&mut self, row: &Row, end: Timestamp, whole_seconds: bool) {
        self.label.clear();
        self.label.push_str(row.label);
        self.path.clear();
        self.start = row.start;
        self.end = end;
        self.by_address = !whole_seconds;
    }

    /// Whether `label` is the next sub-result in the order JMeter writes them: `-0` with what is
    /// under it, then `-1`.
    fn next_is(&mut self, label: &str) -> bool {
        let Some(mut rest) = label
            .strip_prefix(&self.label)
            .and_then(|rest| rest.strip_prefix('-'))
        else {
            return false;
        };
        let mut depth = 0;
        while let Some((part, more)) = rest.split_once('-') {
            if self.path.get(depth).copied() != number(part) {
                return false;
            }
            depth += 1;
            rest = more;
        }
        let next = self
            .path
            .get(depth)
            .map_or(0, |last| last.saturating_add(1));
        if depth > self.path.len() || number(rest) != Some(next) {
            return false;
        }
        self.path.truncate(depth);
        self.path.push(next);
        true
    }
}

fn number(text: &str) -> Option<u32> {
    let plain = text == "0" || !text.starts_with('0');
    plain.then(|| whole(text))?.and_then(|n| n.try_into().ok())
}

fn address(row: &Row) -> bool {
    row.label.contains("://") || row.url == Some(row.label)
}

/// The last request of each thread, to recognise the redirects and resources written after it.
#[derive(Default)]
pub(super) struct Nesting {
    last: HashMap<String, Request>,
    whole_seconds: bool,
}

impl Nesting {
    pub(super) fn new(whole_seconds: bool) -> Self {
        Self {
            last: HashMap::new(),
            whole_seconds,
        }
    }

    /// Whether `row` is part of the thread's last request. If not, and it is a request, it
    /// becomes the last one.
    pub(super) fn is_nested(&mut self, row: &Row, end: Timestamp) -> bool {
        let thread = row.thread.unwrap_or("");
        if thread.len() > LONGEST {
            return false;
        }
        // Times cut to the second can put a sub-result just outside its request.
        let slack = SignedDuration::from_secs(i64::from(self.whole_seconds));
        if let Some(last) = self.last.get_mut(thread) {
            // Overlap alone isn't enough: merged injectors share thread names. JMeter names what
            // it nests after the request, or by its address when it doesn't rename.
            if row.start.duration_since(last.start) >= -slack {
                let inside = end.duration_since(last.end) <= slack;
                // JMeter corrects the clock for each result on its own (`nanoTimeOffset` in its
                // `SampleResult`), so a sub-result can seem to end after its request.
                if (inside || row.start < last.end) && last.next_is(row.label) {
                    return true;
                }
                if inside
                    && last.by_address
                    && row.thread.is_some()
                    && row.kind == RowKind::Request
                    && row.start < last.end
                    && address(row)
                    && !last.label.contains("://")
                {
                    return true;
                }
            }
            last.by_address = false;
        }
        if row.kind == RowKind::Request {
            self.remember(thread, row, end);
        }
        false
    }

    fn remember(&mut self, thread: &str, row: &Row, end: Timestamp) {
        if row.label.len() > LONGEST {
            self.last.remove(thread);
            return;
        }
        if let Some(last) = self.last.get_mut(thread) {
            last.follow(row, end, self.whole_seconds);
            return;
        }
        if self.last.len() >= THREADS {
            self.last.clear();
        }
        let mut last = Request::default();
        last.follow(row, end, self.whole_seconds);
        self.last.insert(thread.to_owned(), last);
    }
}

#[inline]
pub(super) fn whole(text: &str) -> Option<u64> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[inline]
pub(super) fn millis(text: &str) -> Option<SignedDuration> {
    Some(SignedDuration::from_millis(
        i64::try_from(whole(text)?).ok()?,
    ))
}

/// Of a column that isn't needed. JMeter works these times out from two clocks, so they can come out
/// a little below 0, and the sample is still good.
#[inline]
pub(super) fn millis_or_none(text: &str) -> Option<SignedDuration> {
    match text.strip_prefix('-') {
        Some(below) => millis(below).map(|_| SignedDuration::ZERO),
        None => millis(text),
    }
}

/// What has been counted so far.
#[derive(Default)]
pub(crate) struct Tally {
    pub(crate) rows: u64,
    pub(crate) nested: u64,
    pub(crate) broken: u64,
    pub(crate) broken_lines: Vec<u64>,
    pub(crate) cut_off: bool,
}

impl Tally {
    pub(crate) fn broken(&mut self, line: u64) {
        self.broken += 1;
        if self.broken_lines.len() < FIRST_BROKEN {
            self.broken_lines.push(line);
        }
    }

    /// The broken line or sample that the file ends in.
    pub(crate) fn cut_off(&mut self, line: u64) {
        self.cut_off = true;
        self.broken(line);
    }

    /// Refuses a file with more than 1% broken.
    pub(crate) fn check(&self, accept: bool) -> Result<(), Error> {
        // A cut off end doesn't count against the file.
        let broken = self.broken - u64::from(self.cut_off);
        let total = self.rows + self.nested + self.broken;
        if !accept && broken.saturating_mul(100) > total {
            return Err(Error::TooManyBroken {
                broken,
                total,
                first: self.broken_lines.first().copied().unwrap_or(1),
            });
        }
        Ok(())
    }
}
