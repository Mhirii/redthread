//! CSV results, read line by line.
//!
//! The splitter is our own, so that a quote that never closes costs one line and not the rest of
//! the file.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{BufRead, Read};

use encoding_rs::WINDOWS_1252;
use jiff::Timestamp;

use super::columns::{Columns, detect};
use super::nested::{Nesting, Tally, kind, millis, millis_or_none, whole};
use super::time::{Clock, span};
use super::{Column, Layout, Recorded, Row, Settings, Summary};
use crate::Error;
use crate::input::Text;

/// How many lines detection looks at.
const SAMPLE_LINES: u64 = 200;
const SAMPLE_BYTES: usize = 256 * 1024;
/// How far a quoted field may spread, and how far we still look once a file keeps failing.
const RECORD_LINES: usize = 10_000;
const RECORD_LINES_AFTER_FAILURES: usize = 100;
const RECORD_BYTES_AFTER_FAILURES: usize = 64 * 1024;
const FAILURES: u32 = 100;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Ending {
    /// The file stops here.
    #[default]
    None,
    Lf,
    CrLf,
}

impl Ending {
    pub(super) fn text(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// One physical line, without its ending.
#[derive(Default)]
pub(crate) struct Line {
    pub(crate) number: u64,
    pub(crate) bytes: Vec<u8>,
    pub(crate) ending: Ending,
}

/// Lines of the file, with those to be read again in front.
pub(crate) struct Source<'a> {
    reader: Box<dyn BufRead + 'a>,
    again: VecDeque<Line>,
    number: u64,
    limit: usize,
}

impl<'a> Source<'a> {
    pub(crate) fn new(reader: Box<dyn BufRead + 'a>, limit: usize) -> Self {
        Self {
            reader,
            again: VecDeque::new(),
            number: 0,
            limit,
        }
    }

    /// Fills `line` with the next one. False at the end of the file.
    pub(crate) fn next(&mut self, line: &mut Line) -> Result<bool, Error> {
        if let Some(again) = self.again.pop_front() {
            *line = again;
            return Ok(true);
        }
        line.bytes.clear();
        // Room for the longest allowed line and its ending, so a longer one shows.
        let most = (self.limit as u64).saturating_add(2);
        let read = Read::take(&mut self.reader, most).read_until(b'\n', &mut line.bytes)?;
        if read == 0 {
            return Ok(false);
        }
        self.number += 1;
        line.number = self.number;
        line.ending = Ending::None;
        if line.bytes.last() == Some(&b'\n') {
            line.bytes.pop();
            line.ending = Ending::Lf;
            if line.bytes.last() == Some(&b'\r') {
                line.bytes.pop();
                line.ending = Ending::CrLf;
            }
        }
        if line.bytes.len() > self.limit {
            return Err(Error::ValueTooLong {
                line: self.number,
                limit: self.limit,
            });
        }
        Ok(true)
    }

    pub(crate) fn put_back(&mut self, lines: Vec<Line>) {
        for line in lines.into_iter().rev() {
            self.again.push_front(line);
        }
    }
}

/// The line as text. A line that isn't UTF-8 is Windows-1252.
pub(crate) fn decode<'a>(bytes: &'a [u8], scratch: &'a mut String) -> &'a str {
    match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => {
            let (decoded, _) = WINDOWS_1252.decode_without_bom_handling(bytes);
            *scratch = Cow::into_owned(decoded);
            scratch
        }
    }
}

/// The fields of one row, without their quotes.
#[derive(Default)]
pub(crate) struct Fields {
    text: String,
    ends: Vec<usize>,
}

impl Fields {
    pub(crate) fn len(&self) -> usize {
        self.ends.len()
    }

    pub(crate) fn get(&self, index: usize) -> &str {
        let start = if index == 0 { 0 } else { self.ends[index - 1] };
        &self.text[start..self.ends[index]]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Split {
    Done,
    /// Something follows a closing quote.
    Malformed,
    /// A quoted field doesn't close on this line.
    Open,
}

fn find(text: &str, from: usize, byte: u8) -> Option<usize> {
    let rest = text.as_bytes().get(from..)?;
    rest.iter().position(|&b| b == byte).map(|at| from + at)
}

pub(crate) fn split(line: &str, delimiter: u8, out: &mut Fields) -> Split {
    out.text.clear();
    out.ends.clear();
    let bytes = line.as_bytes();
    let mut at = 0;
    let mut result = Split::Done;
    loop {
        if bytes.get(at) == Some(&b'"') {
            at += 1;
            loop {
                let Some(quote) = find(line, at, b'"') else {
                    out.text.push_str(&line[at..]);
                    out.ends.push(out.text.len());
                    return Split::Open;
                };
                out.text.push_str(&line[at..quote]);
                if bytes.get(quote + 1) != Some(&b'"') {
                    at = quote + 1;
                    break;
                }
                out.text.push('"');
                at = quote + 2;
            }
            if bytes.get(at).is_some_and(|&b| b != delimiter) {
                result = Split::Malformed;
            }
        }
        let end = find(line, at, delimiter);
        out.text.push_str(&line[at..end.unwrap_or(line.len())]);
        out.ends.push(out.text.len());
        match end {
            Some(end) => at = end + 1,
            None => return result,
        }
    }
}

/// Whether a quoted field that was open before this line is still open after it.
pub(super) fn still_open(line: &str, delimiter: u8) -> bool {
    let bytes = line.as_bytes();
    let mut at = 0;
    let mut quoted = true;
    loop {
        if quoted {
            let Some(quote) = find(line, at, b'"') else {
                return true;
            };
            if bytes.get(quote + 1) == Some(&b'"') {
                at = quote + 2;
                continue;
            }
            at = quote + 1;
            quoted = false;
        }
        let Some(end) = find(line, at, delimiter) else {
            return false;
        };
        at = end + 1;
        if bytes.get(at) == Some(&b'"') {
            at += 1;
            quoted = true;
        }
    }
}

/// A field of a column that may be missing or empty. `None` when it holds something else.
fn optional<T>(text: Option<&str>, parse: impl Fn(&str) -> Option<T>) -> Option<Option<T>> {
    match text {
        None | Some("") => Some(None),
        Some(text) => parse(text).map(Some),
    }
}

struct Parsed<'a> {
    row: Row<'a>,
    end: Timestamp,
    zone_guessed: bool,
}

/// `None` when the row is broken.
fn parse<'a>(
    fields: &'a Fields,
    line: u64,
    columns: &'a Columns,
    clock: &Clock,
    settings: &Settings,
) -> Option<Parsed<'a>> {
    if fields.len() != columns.width {
        return None;
    }
    let get = |column| columns.position(column).map(|at| fields.get(at));
    let stamp = clock.read(get(Column::Time)?)?;
    let elapsed = millis(get(Column::Elapsed)?)?;
    let success = get(Column::Success)?;
    let success = if success.eq_ignore_ascii_case("true") {
        true
    } else if success.eq_ignore_ascii_case("false") {
        false
    } else {
        return None;
    };
    let threads = |text: &str| u32::try_from(whole(text)?).ok();
    let idle = optional(get(Column::Idle), millis_or_none)?;
    let (start, end) = span(stamp.at, elapsed, idle, settings.stamp)?;
    let message = get(Column::Message);
    let url = get(Column::Url).filter(|url| !url.is_empty() && *url != "null");
    let recorded = columns.recorded.as_ref().map(|(at, column)| Recorded {
        column,
        value: fields.get(*at).trim(),
    });
    let row = Row {
        line,
        kind: kind(message, get(Column::DataType).unwrap_or(""), url),
        start,
        elapsed,
        label: get(Column::Label)?,
        success,
        thread: get(Column::Thread).filter(|thread| !thread.is_empty()),
        code: get(Column::Code),
        message,
        failure: get(Column::Failure),
        url,
        bytes: optional(get(Column::Bytes), whole)?,
        sent_bytes: optional(get(Column::SentBytes), whole)?,
        group_threads: optional(get(Column::GroupThreads), threads)?,
        all_threads: optional(get(Column::AllThreads), threads)?,
        latency: optional(get(Column::Latency), millis_or_none)?,
        connect: optional(get(Column::Connect), millis_or_none)?,
        idle,
        recorded: recorded.filter(|one| !matches!(one.value, "" | "null")),
    };
    Some(Parsed {
        row,
        end,
        zone_guessed: stamp.guessed,
    })
}

struct Reader<'a, F> {
    source: Source<'a>,
    columns: Columns,
    clock: Clock,
    settings: &'a Settings,
    each: F,
    tally: Tally,
    nesting: Nesting,
    fields: Fields,
    scratch: String,
    /// Quoted fields that never made a row.
    failures: u32,
}

impl<F: FnMut(&Row)> Reader<'_, F> {
    /// Gives the row in `self.fields` on. False when it is broken.
    fn give(&mut self, line: u64) -> Result<bool, Error> {
        let Some(parsed) = parse(
            &self.fields,
            line,
            &self.columns,
            &self.clock,
            self.settings,
        ) else {
            return Ok(false);
        };
        if let Some(at) = self.columns.sample_count {
            match optional(Some(self.fields.get(at)), whole) {
                Some(Some(2..)) => return Err(Error::Averages { line }),
                Some(_) => {}
                None => return Ok(false),
            }
        }
        self.clock.guessed |= parsed.zone_guessed;
        if self.nesting.is_nested(&parsed.row, parsed.end) {
            self.tally.nested += 1;
        } else {
            self.tally.rows += 1;
            (self.each)(&parsed.row);
        }
        Ok(true)
    }

    fn broken(&mut self, line: &Line) {
        if line.ending == Ending::None {
            self.tally.cut_off(line.number);
        } else {
            self.tally.broken(line.number);
        }
    }

    fn line(&mut self, line: &Line) -> Result<(), Error> {
        let text = decode(&line.bytes, &mut self.scratch);
        match split(text, self.columns.delimiter, &mut self.fields) {
            Split::Done => {
                if !self.give(line.number)? {
                    self.broken(line);
                }
            }
            Split::Malformed => self.broken(line),
            Split::Open => {
                let text = text.to_owned();
                self.spread(line, text)?;
            }
        }
        Ok(())
    }

    /// Whether a line is a complete row by itself.
    fn is_row(&mut self, text: &str) -> bool {
        split(text, self.columns.delimiter, &mut self.fields) == Split::Done
            && parse(&self.fields, 0, &self.columns, &self.clock, self.settings).is_some()
    }

    /// Whether the line just split into `self.fields` looks like the start of a row, whole or
    /// not: it has the time where one belongs, or enough delimiters.
    fn starts_row(&self, text: &str) -> bool {
        let delimiters = text.bytes().filter(|&b| b == self.columns.delimiter);
        delimiters.count() + 1 >= self.columns.width
            || self.columns.position(Column::Time).is_some_and(|at| {
                at < self.fields.len() && self.clock.read(self.fields.get(at)).is_some()
            })
    }

    /// A quoted field that goes on over the next lines. When it makes no row, only the first
    /// line is broken and the others are read again.
    fn spread(&mut self, first: &Line, mut joined: String) -> Result<(), Error> {
        let (most, most_bytes) = if self.failures < FAILURES {
            (RECORD_LINES, self.source.limit)
        } else {
            let bytes = self.source.limit.min(RECORD_BYTES_AFTER_FAILURES);
            (RECORD_LINES_AFTER_FAILURES, bytes)
        };
        let mut taken = Vec::new();
        let mut ending = first.ending;
        let mut scratch = String::new();
        // No line taken so far looks like a row of its own.
        let mut one_record = true;
        while taken.len() < most && joined.len() <= most_bytes {
            let mut next = Line::default();
            if !self.source.next(&mut next)? {
                if !one_record {
                    break;
                }
                // The file ends inside the quotes: one record, cut off.
                self.tally.cut_off(first.number);
                return Ok(());
            }
            let text = decode(&next.bytes, &mut scratch);
            if self.is_row(text) {
                taken.push(next);
                break;
            }
            one_record &= !self.starts_row(text);
            joined.push_str(ending.text());
            joined.push_str(text);
            ending = next.ending;
            let open = still_open(text, self.columns.delimiter);
            taken.push(next);
            if joined.len() > most_bytes {
                break;
            }
            if !open {
                if split(&joined, self.columns.delimiter, &mut self.fields) == Split::Done
                    && self.give(first.number)?
                {
                    return Ok(());
                }
                break;
            }
        }
        self.failures = self.failures.saturating_add(1);
        self.broken(first);
        self.source.put_back(taken);
        Ok(())
    }
}

pub(super) fn read(
    text: Text,
    settings: &Settings,
    each: impl FnMut(&Row),
) -> Result<Summary, Error> {
    let mut source = Source::new(text.reader, settings.limits.value_bytes);
    let mut sample = Vec::new();
    let mut bytes = 0;
    while source.number < SAMPLE_LINES && bytes < SAMPLE_BYTES {
        let mut line = Line::default();
        if !source.next(&mut line)? {
            break;
        }
        bytes += line.bytes.len();
        sample.push(line);
    }
    let (columns, format) = detect(&sample, settings)?;
    let nesting = Nesting::new(columns.whole_seconds);
    source.again = sample.into();

    let mut reader = Reader {
        source,
        clock: Clock::new(format, settings),
        columns,
        settings,
        each,
        tally: Tally::default(),
        nesting,
        fields: Fields::default(),
        scratch: String::new(),
        failures: 0,
    };
    let mut header = reader.columns.header;
    let mut line = Line::default();
    while reader.source.next(&mut line)? {
        if line.bytes.is_empty() {
            continue;
        }
        if header {
            header = false;
            continue;
        }
        reader.line(&line)?;
    }

    let tally = reader.tally;
    tally.check(settings.accept_broken)?;
    Ok(Summary {
        rows: tally.rows,
        nested: tally.nested,
        broken: tally.broken,
        broken_lines: tally.broken_lines,
        cut_off: tally.cut_off,
        missing: reader.columns.missing(),
        compression: text.compression,
        encoding: text.encoding,
        layout: Layout::Csv {
            delimiter: char::from(reader.columns.delimiter),
            header: reader.columns.header,
        },
        time: format,
        zone_guessed: reader.clock.guessed,
    })
}
