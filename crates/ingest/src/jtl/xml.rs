//! XML results, read as a stream. One top-level sample is held at a time, with what is nested in
//! it, because its address comes after its sub-samples.

use std::io::{self, BufRead, Read};

use jiff::{SignedDuration, Timestamp};
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use super::nested::{Tally, kind};
use super::time::{Clock, Formats, span};
use super::{Column, Layout, Row, RowKind, Settings, Summary, TimeFormat};
use crate::Error;
use crate::input::Text;

/// Sub-samples under one top-level sample.
const NESTED: usize = 100_000;

/// Watches what the XML reader takes: the size of one event, and the line it is on.
struct Guard<'a> {
    inner: Box<dyn BufRead + 'a>,
    /// Bytes taken since the last event.
    since: usize,
    limit: usize,
    newlines: u64,
    event_line: u64,
    /// Only spaces were taken since the last line break.
    line_start: bool,
    /// The first two bytes of the event.
    head: [u8; 2],
    /// A tag ran into the next line that starts one, so it never closed.
    unclosed: bool,
    /// Bytes to give again, before the rest of `inner`.
    again: Vec<u8>,
    at: usize,
}

impl Guard<'_> {
    fn line(&self) -> u64 {
        self.newlines + 1
    }

    fn too_long(&self) -> Error {
        Error::ValueTooLong {
            line: self.event_line,
            limit: self.limit,
        }
    }

    fn next_event(&mut self) {
        self.since = 0;
        self.head = [0; 2];
        self.unclosed = false;
        self.event_line = self.line();
    }

    /// Skips to the next line that starts a sample. False at the end of the file.
    fn resync(&mut self) -> Result<bool, Error> {
        const STARTS: [&[u8]; 2] = [b"<sample ", b"<httpSample "];
        self.again.clear();
        self.at = 0;
        let mut found: Vec<u8> = Vec::new();
        loop {
            self.next_event();
            let Some(&byte) = self.fill_buf()?.first() else {
                return Ok(false);
            };
            if !found.is_empty() || (self.line_start && byte == b'<') {
                found.push(byte);
                if STARTS.iter().any(|start| start.starts_with(&found)) {
                    self.consume(1);
                    if STARTS.contains(&found.as_slice()) {
                        self.again = found;
                        return Ok(true);
                    }
                    continue;
                }
                found.clear();
            }
            self.consume(1);
        }
    }
}

impl BufRead for Guard<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.since > self.limit {
            return Err(io::Error::other(self.too_long()));
        }
        if self.at < self.again.len() {
            return Ok(&self.again[self.at..]);
        }
        // Line by line, to see how each one starts.
        let in_tag = self.head[0] == b'<' && self.head[1].is_ascii_alphabetic();
        let buffer = self.inner.fill_buf()?;
        if in_tag && self.line_start {
            let first = buffer.iter().find(|&&b| b != b' ' && b != b'\t');
            if first == Some(&b'<') {
                self.unclosed = true;
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        let end = buffer.iter().position(|&b| b == b'\n');
        Ok(&buffer[..end.map_or(buffer.len(), |end| end + 1)])
    }

    fn consume(&mut self, amount: usize) {
        if amount == 0 {
            return;
        }
        let replay = self.at < self.again.len();
        let taken = if replay {
            &self.again[self.at..]
        } else {
            // Already buffered, so this reads nothing and can't fail.
            self.inner.fill_buf().unwrap_or_default()
        };
        let taken = &taken[..amount.min(taken.len())];
        self.newlines += taken.iter().filter(|&&b| b == b'\n').count() as u64;
        for (head, byte) in self.head.iter_mut().skip(self.since).zip(taken) {
            *head = *byte;
        }
        if let Some(&last) = taken.iter().rev().find(|&&b| b != b' ' && b != b'\t') {
            self.line_start = last == b'\n';
        }
        self.since = self.since.saturating_add(amount);
        if replay {
            self.at += amount;
        } else {
            self.inner.consume(amount);
        }
    }
}

impl Read for Guard<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut available = self.fill_buf()?;
        let read = available.read(buffer)?;
        self.consume(read);
        Ok(read)
    }
}

/// A piece of [`Sample::text`].
type Piece = Option<(usize, usize)>;

/// What is kept of one sample. Reused from one to the next.
#[derive(Default)]
struct Sample {
    line: u64,
    /// How many samples it is inside.
    level: usize,
    broken: bool,
    text: String,
    label: Piece,
    thread: Piece,
    code: Piece,
    message: Piece,
    data_type: Piece,
    url: Piece,
    failure: Piece,
    start: Timestamp,
    end: Timestamp,
    elapsed: SignedDuration,
    success: bool,
    bytes: Option<u64>,
    sent_bytes: Option<u64>,
    group_threads: Option<u32>,
    all_threads: Option<u32>,
    latency: Option<SignedDuration>,
    connect: Option<SignedDuration>,
    idle: Option<SignedDuration>,
}

impl Sample {
    fn reset(&mut self, line: u64, level: usize) {
        let mut text = std::mem::take(&mut self.text);
        text.clear();
        *self = Self {
            line,
            level,
            text,
            ..Self::default()
        };
    }

    fn put(&mut self, value: &str) -> Piece {
        let start = self.text.len();
        self.text.push_str(value);
        Some((start, self.text.len()))
    }

    fn get(&self, piece: Piece) -> Option<&str> {
        piece.map(|(start, end)| &self.text[start..end])
    }

    fn row(&self) -> Row<'_> {
        let message = self.get(self.message);
        let url = self
            .get(self.url)
            .filter(|url| !url.is_empty() && *url != "null");
        Row {
            line: self.line,
            kind: kind(message, self.get(self.data_type).unwrap_or(""), url),
            start: self.start,
            elapsed: self.elapsed,
            label: self.get(self.label).unwrap_or(""),
            success: self.success,
            thread: self.get(self.thread).filter(|thread| !thread.is_empty()),
            code: self.get(self.code),
            message,
            failure: Some(self.get(self.failure).unwrap_or("")),
            url,
            bytes: self.bytes,
            sent_bytes: self.sent_bytes,
            group_threads: self.group_threads,
            all_threads: self.all_threads,
            latency: self.latency,
            connect: self.connect,
            idle: self.idle,
        }
    }
}

/// An element we are inside of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Element {
    Root,
    Sample,
    Url,
    Assertion,
    /// `failure` or `error` of an assertion.
    Flag,
    Message,
    Skipped,
}

fn whole(text: &str) -> Option<u64> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn millis(text: &str) -> Option<SignedDuration> {
    Some(SignedDuration::from_millis(
        i64::try_from(whole(text)?).ok()?,
    ))
}

struct State<'a, F> {
    settings: &'a Settings,
    each: F,
    tally: Tally,
    clock: Option<Clock>,
    stack: Vec<Element>,
    /// The top-level sample and those inside it, in file order. Only the first `used` count.
    samples: Vec<Sample>,
    used: usize,
    /// Those not closed yet.
    open: Vec<usize>,
    /// Bytes of text held in `samples`.
    kept: usize,
    value: String,
    failed: bool,
    failure_message: String,
    seen: [bool; 17],
    first: bool,
    root: bool,
}

impl<F: FnMut(&Row)> State<'_, F> {
    fn saw(&mut self, column: Column) {
        self.seen[column as usize] = true;
    }

    fn keep(&mut self, bytes: usize, line: u64) -> Result<(), Error> {
        self.kept = self.kept.saturating_add(bytes);
        let limit = self.settings.limits.value_bytes;
        if self.kept > limit {
            return Err(Error::ValueTooLong { line, limit });
        }
        Ok(())
    }

    fn start(&mut self, tag: &BytesStart, line: u64) -> Result<(), Error> {
        let limit = self.settings.limits.depth;
        if self.stack.len() >= limit {
            return Err(Error::TooDeep { line, limit });
        }
        let name = tag.name().0;
        let element = match (self.stack.last(), name) {
            (None, "testResults") => {
                self.root = true;
                Element::Root
            }
            // JMeter was killed, then added a second run to the same file.
            (Some(Element::Root | Element::Sample), "testResults") => {
                if !self.open.is_empty() {
                    self.give_up(line, false);
                }
                self.stack.clear();
                Element::Root
            }
            (None, _) if !self.root => return Err(Error::NotAJtl { line }),
            (Some(Element::Root | Element::Sample), "sample" | "httpSample") => {
                self.sample(tag, line)?;
                Element::Sample
            }
            (Some(Element::Sample), "java.net.URL") => Element::Url,
            (Some(Element::Sample), "assertionResult") => {
                self.failed = false;
                self.failure_message.clear();
                Element::Assertion
            }
            (Some(Element::Assertion), "failure" | "error") => Element::Flag,
            (Some(Element::Assertion), "failureMessage") => Element::Message,
            _ => Element::Skipped,
        };
        self.value.clear();
        self.stack.push(element);
        Ok(())
    }

    fn sample(&mut self, tag: &BytesStart, line: u64) -> Result<(), Error> {
        let index = self.used;
        if index > NESTED {
            return Err(Error::ValueTooLong {
                line,
                limit: self.settings.limits.value_bytes,
            });
        }
        if index == self.samples.len() {
            self.samples.push(Sample::default());
        }
        self.used += 1;
        let level = self.open.len();
        self.open.push(index);
        let mut sample = std::mem::take(&mut self.samples[index]);
        sample.reset(line, level);
        let read = self.attributes(tag, &mut sample);
        let kept = sample.text.len();
        self.samples[index] = sample;
        self.first = false;
        read?;
        self.keep(kept, line)
    }

    fn attributes(&mut self, tag: &BytesStart, sample: &mut Sample) -> Result<(), Error> {
        let mut time = None;
        let mut elapsed = None;
        let mut success = None;
        for attribute in tag.attributes().with_checks(false) {
            let Ok(attribute) = attribute else {
                sample.broken = true;
                break;
            };
            let Ok(value) = quick_xml::escape::unescape(&attribute.value) else {
                sample.broken = true;
                continue;
            };
            let value = value.as_ref();
            let column = match attribute.key.0 {
                "ts" => Column::Time,
                "t" => Column::Elapsed,
                "s" => Column::Success,
                "lb" => Column::Label,
                "tn" => Column::Thread,
                "rc" => Column::Code,
                "rm" => Column::Message,
                "dt" => Column::DataType,
                "by" => Column::Bytes,
                "sby" => Column::SentBytes,
                "ng" => Column::GroupThreads,
                "na" => Column::AllThreads,
                "lt" => Column::Latency,
                "it" => Column::Idle,
                "ct" => Column::Connect,
                _ => continue,
            };
            self.saw(column);
            let number = |ok: bool, broken: &mut bool| *broken |= !ok && !value.is_empty();
            let threads = || whole(value).and_then(|n| u32::try_from(n).ok());
            match column {
                Column::Time => time = Some(value.to_owned()),
                Column::Elapsed => elapsed = Some(millis(value)),
                Column::Success => {
                    success = Some(if value.eq_ignore_ascii_case("true") {
                        Some(true)
                    } else {
                        value.eq_ignore_ascii_case("false").then_some(false)
                    });
                }
                Column::Label => sample.label = sample.put(value),
                Column::Thread => sample.thread = sample.put(value),
                Column::Code => sample.code = sample.put(value),
                Column::Message => sample.message = sample.put(value),
                Column::DataType => sample.data_type = sample.put(value),
                Column::Bytes => {
                    sample.bytes = whole(value);
                    number(sample.bytes.is_some(), &mut sample.broken);
                }
                Column::SentBytes => {
                    sample.sent_bytes = whole(value);
                    number(sample.sent_bytes.is_some(), &mut sample.broken);
                }
                Column::GroupThreads => {
                    sample.group_threads = threads();
                    number(sample.group_threads.is_some(), &mut sample.broken);
                }
                Column::AllThreads => {
                    sample.all_threads = threads();
                    number(sample.all_threads.is_some(), &mut sample.broken);
                }
                Column::Latency => {
                    sample.latency = millis(value);
                    number(sample.latency.is_some(), &mut sample.broken);
                }
                Column::Idle => {
                    sample.idle = millis(value);
                    number(sample.idle.is_some(), &mut sample.broken);
                }
                Column::Connect => {
                    sample.connect = millis(value);
                    number(sample.connect.is_some(), &mut sample.broken);
                }
                Column::Url | Column::Failure => {}
            }
        }

        if self.first {
            let missing = [
                (time.is_none(), Column::Time),
                (elapsed.is_none(), Column::Elapsed),
                (sample.label.is_none(), Column::Label),
                (success.is_none(), Column::Success),
            ];
            if let Some(&(_, column)) = missing.iter().find(|(missing, _)| *missing) {
                return Err(Error::MissingColumn {
                    line: sample.line,
                    column,
                });
            }
        }

        let moment = match time {
            Some(time) => {
                if self.clock.is_none() {
                    let mut formats = Formats::default();
                    formats.add(&time, sample.line);
                    self.clock = formats
                        .decide(self.settings)?
                        .map(|format| Clock::new(format, self.settings));
                }
                self.clock.as_ref().and_then(|clock| clock.read(&time))
            }
            None => None,
        };
        let (Some(moment), Some(Some(elapsed)), Some(Some(success)), Some(_)) =
            (moment, elapsed, success, sample.label)
        else {
            sample.broken = true;
            return Ok(());
        };
        let Some((start, end)) = span(moment.at, elapsed, sample.idle, self.settings.stamp) else {
            sample.broken = true;
            return Ok(());
        };
        if let Some(clock) = &mut self.clock {
            clock.guessed |= moment.guessed;
        }
        sample.start = start;
        sample.end = end;
        sample.elapsed = elapsed;
        sample.success = success;
        Ok(())
    }

    fn text(&mut self, text: &str, line: u64) -> Result<(), Error> {
        if matches!(
            self.stack.last(),
            Some(Element::Url | Element::Flag | Element::Message)
        ) {
            self.value.push_str(text);
            let limit = self.settings.limits.value_bytes;
            if self.value.len() > limit {
                return Err(Error::ValueTooLong { line, limit });
            }
        }
        Ok(())
    }

    /// The sample whose element we are in.
    fn current(&mut self) -> Option<&mut Sample> {
        self.open.last().map(|&index| &mut self.samples[index])
    }

    fn end(&mut self, name: &str, line: u64) -> Result<(), Error> {
        // After a resync, ends of elements we never saw start must not close the root.
        if self.stack.len() <= 1 && name != "testResults" {
            return Ok(());
        }
        match self.stack.pop() {
            Some(Element::Sample) => {
                self.open.pop();
                if self.open.is_empty() {
                    self.flush();
                }
            }
            Some(Element::Url) => {
                self.saw(Column::Url);
                let value = std::mem::take(&mut self.value);
                if let Some(sample) = self.current() {
                    sample.url = sample.put(&value);
                }
                self.keep(value.len(), line)?;
                self.value = value;
            }
            Some(Element::Flag) => self.failed |= self.value.trim() == "true",
            Some(Element::Message) => std::mem::swap(&mut self.failure_message, &mut self.value),
            Some(Element::Assertion) if self.failed => {
                let message = std::mem::take(&mut self.failure_message);
                let mut added = 0;
                if let Some(sample) = self.current()
                    && sample.failure.is_none()
                {
                    sample.failure = sample.put(&message);
                    added = message.len();
                }
                self.keep(added, line)?;
                self.failure_message = message;
            }
            _ => {}
        }
        Ok(())
    }

    /// Gives the held samples on, parents first.
    fn flush(&mut self) {
        // The level of the request whose sub-samples are being counted.
        let mut inside = None;
        for sample in &self.samples[..self.used] {
            if inside.is_some_and(|level| sample.level <= level) {
                inside = None;
            }
            if sample.broken {
                self.tally.broken(sample.line);
            } else if inside.is_some() {
                self.tally.nested += 1;
            } else {
                let row = sample.row();
                if row.kind == RowKind::Request {
                    inside = Some(sample.level);
                }
                self.tally.rows += 1;
                (self.each)(&row);
            }
        }
        self.used = 0;
        self.kept = 0;
        self.open.clear();
    }

    /// The file can't be read on from here. Counts one broken sample and gives on the rest.
    fn give_up(&mut self, line: u64, at_end: bool) {
        // The innermost open sample is the one that was cut. Those closed inside it are whole.
        let line = match self.open.pop() {
            Some(index) => {
                let line = self.samples[index].line;
                self.samples[index..self.used].rotate_left(1);
                self.used -= 1;
                line
            }
            None => line,
        };
        self.flush();
        if at_end {
            self.tally.cut_off(line);
        } else {
            self.tally.broken(line);
        }
    }
}

fn reader<'a>(guard: Guard<'a>, resumed: bool) -> Reader<Guard<'a>> {
    let mut reader = Reader::from_reader(guard);
    let config = reader.config_mut();
    config.expand_empty_elements = true;
    config.allow_unmatched_ends = resumed;
    reader
}

pub(super) fn read(
    text: Text,
    settings: &Settings,
    each: impl FnMut(&Row),
) -> Result<Summary, Error> {
    let mut xml = reader(
        Guard {
            inner: text.reader,
            since: 0,
            limit: settings.limits.value_bytes,
            newlines: 0,
            event_line: 1,
            line_start: true,
            head: [0; 2],
            unclosed: false,
            again: Vec::new(),
            at: 0,
        },
        false,
    );
    let mut state = State {
        settings,
        each,
        tally: Tally::default(),
        clock: None,
        stack: Vec::new(),
        samples: Vec::new(),
        used: 0,
        open: Vec::new(),
        kept: 0,
        value: String::new(),
        failed: false,
        failure_message: String::new(),
        seen: [false; 17],
        first: true,
        root: false,
    };
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        xml.get_mut().next_event();
        let line = xml.get_ref().line();
        let event = xml.read_event_into(&mut buffer);
        if xml.get_ref().since > settings.limits.value_bytes {
            return Err(xml.get_ref().too_long());
        }
        match event {
            Ok(Event::Start(tag)) => state.start(&tag, line)?,
            Ok(Event::End(tag)) => state.end(tag.name().0, line)?,
            Ok(Event::Text(text)) => state.text(&text.xml10_content(), line)?,
            Ok(Event::CData(text)) => state.text(&text.xml10_content(), line)?,
            Ok(Event::GeneralRef(reference)) => {
                let character = reference.resolve_char_ref().ok().flatten();
                if let Some(character) = character {
                    state.text(character.encode_utf8(&mut [0; 4]), line)?;
                } else if let Some(text) = quick_xml::escape::resolve_predefined_entity(&reference)
                {
                    state.text(text, line)?;
                } else if matches!(
                    state.stack.last(),
                    Some(Element::Url | Element::Flag | Element::Message)
                ) && let Some(sample) = state.current()
                {
                    sample.broken = true;
                }
            }
            Ok(Event::DocType(_)) => return Err(Error::Doctype { line }),
            Ok(Event::Eof) => {
                if !state.open.is_empty() {
                    state.give_up(line, true);
                }
                break;
            }
            Ok(_) => {}
            Err(quick_xml::Error::Io(error)) if !xml.get_ref().unclosed => {
                let ours = error.get_ref().and_then(|e| e.downcast_ref::<Error>());
                return Err(ours.cloned().unwrap_or(Error::Io(error.kind())));
            }
            Err(_) => {
                if !state.root {
                    return Err(Error::NotAJtl { line });
                }
                let mut guard = xml.into_inner();
                guard.next_event();
                let at_end = guard.fill_buf()?.is_empty();
                state.give_up(line, at_end);
                if at_end || !guard.resync()? {
                    break;
                }
                state.stack.clear();
                state.stack.push(Element::Root);
                xml = reader(guard, true);
            }
        }
    }
    if !state.root {
        return Err(Error::NotAJtl { line: 1 });
    }

    let tally = state.tally;
    tally.check(settings.accept_broken)?;
    let seen = state.seen;
    Ok(Summary {
        rows: tally.rows,
        nested: tally.nested,
        broken: tally.broken,
        broken_lines: tally.broken_lines,
        cut_off: tally.cut_off,
        missing: Column::ALL
            .into_iter()
            // XML only has a failure message next to a failure, so its absence says nothing.
            .filter(|&column| column != Column::Failure)
            .filter(|&column| !column.required() && !seen[column as usize])
            .collect(),
        compression: text.compression,
        encoding: text.encoding,
        layout: Layout::Xml,
        time: state
            .clock
            .as_ref()
            .map_or(TimeFormat::Milliseconds, |clock| clock.format),
        zone_guessed: state.clock.is_some_and(|clock| clock.guessed),
    })
}
