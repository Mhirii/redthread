//! What CSV and XML share: the kind of a row, which rows are nested, and the count of broken ones.

use std::collections::HashMap;

use jiff::Timestamp;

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

#[derive(Default)]
struct Request {
    label: String,
    start: Timestamp,
    end: Timestamp,
}

/// The last request of each thread, to recognise the redirects and resources written after it.
#[derive(Default)]
pub(super) struct Nesting {
    last: HashMap<String, Request>,
}

impl Nesting {
    /// Whether `row` is part of the thread's last request. If not, and it is a request, it
    /// becomes the last one.
    pub(super) fn is_nested(&mut self, row: &Row, end: Timestamp) -> bool {
        let thread = row.thread.unwrap_or("");
        if let Some(last) = self.last.get_mut(thread) {
            // Overlap alone isn't enough: merged injectors share thread names. JMeter names what
            // it nests after the request, or by its address when it doesn't rename.
            let by_address = row.thread.is_some()
                && row.kind == RowKind::Request
                && row.start < last.end
                && (row.label.contains("://") || row.url == Some(row.label));
            let inside = row.start >= last.start
                && end <= last.end
                && (by_address || numbered(row.label, &last.label));
            if inside {
                return true;
            }
            if row.kind == RowKind::Request {
                last.label.clear();
                last.label.push_str(row.label);
                last.start = row.start;
                last.end = end;
            }
        } else if row.kind == RowKind::Request {
            if self.last.len() >= THREADS {
                self.last.clear();
            }
            let request = Request {
                label: row.label.to_owned(),
                start: row.start,
                end,
            };
            self.last.insert(thread.to_owned(), request);
        }
        false
    }
}

/// `label` is `parent` followed by one or more `-<digits>`.
fn numbered(label: &str, parent: &str) -> bool {
    label
        .strip_prefix(parent)
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|rest| {
            rest.split('-')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// What has been counted so far.
#[derive(Default)]
pub(super) struct Tally {
    pub(super) rows: u64,
    pub(super) nested: u64,
    pub(super) broken: u64,
    pub(super) broken_lines: Vec<u64>,
    pub(super) cut_off: bool,
}

impl Tally {
    pub(super) fn broken(&mut self, line: u64) {
        self.broken += 1;
        if self.broken_lines.len() < FIRST_BROKEN {
            self.broken_lines.push(line);
        }
    }

    /// The broken line or sample that the file ends in.
    pub(super) fn cut_off(&mut self, line: u64) {
        self.cut_off = true;
        self.broken(line);
    }

    /// Refuses a file with more than 1% broken.
    pub(super) fn check(&self, accept: bool) -> Result<(), Error> {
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
