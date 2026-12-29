//! XML results, read as a stream. One top-level sample is held at a time, with what is nested in
//! it, because its address comes after its sub-samples.

use std::borrow::Cow;
use std::io::{self, BufRead, Read};

use jiff::{SignedDuration, Timestamp};
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use super::nested::{Tally, kind, millis, millis_or_none, whole};
use super::time::{Clock, Formats, span};
use super::{Column, Layout, Row, RowKind, Settings, Summary, TimeFormat};
use crate::Error;
use crate::input::Text;

/// Sub-samples under one top-level sample.
const NESTED: usize = 100_000;
/// What is kept from one sample to the next, to save allocations.
const SLOTS: usize = 1_000;
const BUFFER: usize = 64 * 1024;

/// Watches what the XML reader takes: the size of one event, and the line it is on.
struct Guard<'a> {
    inner: Box<dyn BufRead + 'a>,
    /// Bytes taken since the last event.
    since: usize,
    limit: usize,
    newlines: u64,
    event_line: u64,
    /// The first two bytes of the event.
    head: [u8; 2],
    /// Another `<` came inside a tag, so it never closed.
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

    /// Skips to the next tag that starts a sample. False at the end of the file.
    fn resync(&mut self) -> Result<bool, Error> {
        const STARTS: [&[u8]; 2] = [b"<sample ", b"<httpSample "];
        // Dropping what was to be given again makes sure we move on.
        self.again.clear();
        self.at = 0;
        self.next_event();
        // The beginning of a start tag, which may be split between two buffers.
        let mut found: Vec<u8> = Vec::new();
        loop {
            let buffer = self.inner.fill_buf()?;
            if buffer.is_empty() {
                return Ok(false);
            }
            let mut at = 0;
            let mut matched = false;
            while !matched && at < buffer.len() {
                if found.is_empty() {
                    let Some(open) = buffer[at..].iter().position(|&b| b == b'<') else {
                        at = buffer.len();
                        break;
                    };
                    found.push(b'<');
                    at += open + 1;
                    continue;
                }
                found.push(buffer[at]);
                if STARTS.iter().any(|start| start.starts_with(&found)) {
                    at += 1;
                    matched = STARTS.contains(&found.as_slice());
                } else {
                    // Look at this byte again: it may be the next `<`.
                    found.clear();
                }
            }
            self.newlines += newlines(&buffer[..at]);
            self.inner.consume(at);
            if matched {
                self.again = found;
                return Ok(true);
            }
        }
    }
}

fn newlines(bytes: &[u8]) -> u64 {
    bytes.iter().filter(|&&b| b == b'\n').count() as u64
}

impl BufRead for Guard<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.since > self.limit {
            return Err(io::Error::other(self.too_long()));
        }
        let buffer = if self.at < self.again.len() {
            &self.again[self.at..]
        } else {
            self.inner.fill_buf()?
        };
        // XML allows no `<` inside a tag, so give a tag, end tags too, only up to the next one.
        let (first, second) = match self.since {
            0 => (buffer.first(), buffer.get(1)),
            1 => (Some(&self.head[0]), buffer.first()),
            _ => (Some(&self.head[0]), Some(&self.head[1])),
        };
        // Whatever else follows the `<` is a damaged one. Comments and CDATA can hold any text.
        let tag = second.is_some_and(|&b| b != b'!' && b != b'?');
        if first != Some(&b'<') || !tag {
            return Ok(buffer);
        }
        // The tag's own `<`, when it is still there.
        let from = usize::from(self.since == 0);
        match buffer.iter().skip(from).position(|&b| b == b'<') {
            Some(0) if from == 0 => {
                self.unclosed = true;
                Err(io::ErrorKind::InvalidData.into())
            }
            Some(next) => Ok(&buffer[..from + next]),
            None => Ok(buffer),
        }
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
        self.newlines += newlines(taken);
        for (head, byte) in self.head.iter_mut().skip(self.since).zip(taken) {
            *head = *byte;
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
            recorded: None,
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

/// The character of a reference such as `#x41`. One that XML 1.0 forbids becomes U+FFFD.
fn character(reference: &str) -> Option<char> {
    let number = reference.strip_prefix('#')?;
    let (digits, radix) = match number.strip_prefix('x') {
        Some(hex) => (hex, 16),
        None => (number, 10),
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let allowed = u32::from_str_radix(digits, radix)
        .ok()
        .and_then(char::from_u32)
        .filter(|&c| matches!(c, '\t' | '\n' | '\r' | ' '..='\u{fffd}' | '\u{10000}'..));
    Some(allowed.unwrap_or('\u{fffd}'))
}

/// An attribute value with its references replaced. `None` for one we don't know.
fn unescape(raw: &str) -> Option<Cow<'_, str>> {
    let Some(first) = raw.find('&') else {
        return Some(Cow::Borrowed(raw));
    };
    let mut text = raw[..first].to_owned();
    let mut rest = &raw[first..];
    while let Some(after) = rest.strip_prefix('&') {
        let (reference, after) = after.split_once(';')?;
        match character(reference) {
            Some(character) => text.push(character),
            None => text.push_str(resolve_predefined_entity(reference)?),
        }
        let next = after.find('&').unwrap_or(after.len());
        text.push_str(&after[..next]);
        rest = &after[next..];
    }
    Some(Cow::Owned(text))
}

/// Gives back the memory of a buffer that grew large.
fn trim(text: &mut String) {
    if text.capacity() > BUFFER {
        *text = String::new();
    }
}

/// The request that reading broke off in. Samples after it that happen inside it, on its thread,
/// are its sub-results.
struct Within {
    thread: Option<String>,
    start: Timestamp,
    end: Timestamp,
}

impl Within {
    fn of(sample: &Sample) -> Option<Self> {
        if sample.broken {
            return None;
        }
        let row = sample.row();
        (row.kind == RowKind::Request).then(|| Self {
            thread: row.thread.map(str::to_owned),
            start: sample.start,
            end: sample.end,
        })
    }

    fn same_thread(&self, sample: &Sample) -> bool {
        self.thread.as_deref() == sample.row().thread
    }

    fn holds(&self, sample: &Sample) -> bool {
        sample.start >= self.start && sample.start < self.end && sample.end <= self.end
    }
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
    any_sample: bool,
    within: Option<Within>,
    /// The line of the first element under the root that is no sample.
    other: Option<u64>,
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

    /// True when the tag shows that what is around it was cut. The XML reader still waits for the
    /// ends of what was cut, so it has to be replaced.
    fn start(&mut self, tag: &BytesStart, line: u64) -> Result<bool, Error> {
        let limit = self.settings.limits.depth;
        if self.stack.len() >= limit {
            return Err(Error::TooDeep { line, limit });
        }
        let name = tag.name().0;
        // Response bodies are escaped, so such a tag inside a sample's child is never content.
        let cut = matches!(name, "sample" | "httpSample" | "testResults")
            && !self.open.is_empty()
            && !matches!(self.stack.last(), Some(Element::Root | Element::Sample));
        if cut {
            self.give_up(line, false);
            self.stack.truncate(1);
        }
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
                self.stack.push(Element::Root);
                self.value.clear();
                return Ok(true);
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
            (Some(Element::Root), _) => {
                self.other.get_or_insert(line);
                Element::Skipped
            }
            (_, "sample" | "httpSample") => {
                // Inside something we don't know, so what it stands for is unknown too.
                self.tally.broken(line);
                Element::Skipped
            }
            _ => Element::Skipped,
        };
        self.value.clear();
        self.stack.push(element);
        Ok(cut)
    }

    fn sample(&mut self, tag: &BytesStart, line: u64) -> Result<(), Error> {
        self.any_sample = true;
        let index = self.used;
        if index > NESTED {
            return Err(Error::TooManyElements { limit: NESTED });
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
        read?;
        self.keep(kept, line)
    }

    fn attributes(&mut self, tag: &BytesStart, sample: &mut Sample) -> Result<(), Error> {
        let mut time = None;
        let mut elapsed = None;
        let mut success = None;
        // An attribute that can't be read isn't one the file doesn't have.
        let mut garbled = false;
        let mut given = 0;
        for attribute in tag.attributes().with_checks(false) {
            let Ok(attribute) = attribute else {
                garbled = true;
                break;
            };
            let Some(value) = unescape(&attribute.value) else {
                garbled = true;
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
                "sc" => {
                    match whole(value) {
                        Some(0 | 1) => {}
                        Some(_) => return Err(Error::Averages { line: sample.line }),
                        None => sample.broken |= !value.is_empty(),
                    }
                    continue;
                }
                _ => continue,
            };
            self.saw(column);
            // Two samples whose middle is lost look like one that has everything twice.
            let bit = 1_u32 << column as u32;
            garbled |= given & bit != 0;
            given |= bit;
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
                    sample.latency = millis_or_none(value);
                    number(sample.latency.is_some(), &mut sample.broken);
                }
                Column::Idle => {
                    sample.idle = millis_or_none(value);
                    number(sample.idle.is_some(), &mut sample.broken);
                }
                Column::Connect => {
                    sample.connect = millis_or_none(value);
                    number(sample.connect.is_some(), &mut sample.broken);
                }
                Column::Url | Column::Failure => {}
            }
        }

        if garbled {
            sample.broken = true;
        } else if self.first {
            self.first = false;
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
        // The root stays, so that samples after its end are read too. After a resync there are
        // also ends of elements we never saw start.
        if self.stack.len() <= 1 {
            // The end of a sample that reading broke off in: what follows is outside it.
            if matches!(name, "sample" | "httpSample") {
                self.within = None;
            }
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
            let mut sub_result = false;
            if let Some(within) = &self.within
                && sample.level == 0
                && !sample.broken
                && within.same_thread(sample)
            {
                sub_result = within.holds(sample);
                if sub_result {
                    inside = Some(0);
                } else {
                    // Its thread has moved on.
                    self.within = None;
                }
            }
            if sample.broken {
                self.tally.broken(sample.line);
                if inside.is_none() && sample.row().kind == RowKind::Request {
                    inside = Some(sample.level);
                }
            } else if sub_result || inside.is_some() {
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
        for sample in &mut self.samples[..self.used] {
            trim(&mut sample.text);
        }
        self.samples.truncate(SLOTS);
        self.samples.shrink_to(SLOTS);
        trim(&mut self.value);
        trim(&mut self.failure_message);
        self.used = 0;
        self.kept = 0;
        self.open.clear();
    }

    /// The file can't be read on from here. Counts one broken sample and gives on the rest.
    fn give_up(&mut self, line: u64, at_end: bool) {
        // The outermost request that is open: samples that follow may still be its sub-results.
        let request = self
            .open
            .iter()
            .find_map(|&index| Within::of(&self.samples[index]));
        let outermost = self
            .open
            .iter()
            .copied()
            .find(|&index| self.samples[index].row().kind == RowKind::Request);
        // The innermost open sample is the one that was cut. Those closed inside it are whole.
        let line = match self.open.pop() {
            Some(index) => {
                let line = self.samples[index].line;
                self.samples[index..self.used].rotate_left(1);
                self.used -= 1;
                if outermost == Some(index) {
                    // With their request gone, its sub-results must not pass for requests.
                    for sample in &self.samples[index..self.used] {
                        if sample.broken {
                            self.tally.broken(sample.line);
                        } else {
                            self.tally.nested += 1;
                        }
                    }
                    self.used = index;
                }
                line
            }
            None => line,
        };
        self.flush();
        if request.is_some() {
            self.within = request;
        }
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
        any_sample: false,
        within: None,
        other: None,
    };
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        buffer.shrink_to(BUFFER);
        xml.get_mut().next_event();
        let line = xml.get_ref().line();
        let event = xml.read_event_into(&mut buffer);
        if xml.get_ref().since > settings.limits.value_bytes {
            return Err(xml.get_ref().too_long());
        }
        match event {
            Ok(Event::Start(tag)) => {
                if state.start(&tag, line)? {
                    xml = reader(xml.into_inner(), true);
                }
            }
            Ok(Event::Empty(tag)) => {
                let cut = state.start(&tag, line)?;
                state.end(tag.name().0, line)?;
                if cut {
                    xml = reader(xml.into_inner(), true);
                }
            }
            Ok(Event::End(tag)) => state.end(tag.name().0, line)?,
            Ok(Event::Text(text)) => state.text(&text.xml10_content(), line)?,
            Ok(Event::CData(text)) => state.text(&text.xml10_content(), line)?,
            Ok(Event::GeneralRef(reference)) => {
                if let Some(character) = character(&reference) {
                    state.text(character.encode_utf8(&mut [0; 4]), line)?;
                } else if let Some(text) = resolve_predefined_entity(&reference) {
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

    // Very old files hold `<sampleResult>`, which we don't read.
    if let Some(line) = state.other.filter(|_| !state.any_sample) {
        return Err(Error::NotAJtl { line });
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
