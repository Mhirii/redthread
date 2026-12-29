//! Reads the results of a run and writes them as Parquet, each row with its element of the script.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, Write};
use std::rc::Rc;

use redthread_core::ElementId;
use redthread_ingest::jmx::clean_label;
use redthread_ingest::jtl::{self, Recorded, Row, Settings, Summary};
use redthread_script::{Checked, Checker, Dependencies, Labels, Match, Matcher, Script};

use crate::Error;
use crate::limits::RECORDED;
use crate::tables::{Held, Needs, Rows, Start, Table};

/// Different texts that are remembered. A label can have a number in it that never comes back.
const KNOWN: usize = 10_000;

/// What one file of results says besides its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRead {
    pub summary: Summary,
    pub labels: Labels,
    pub checked: Checked,
}

/// Writes two Parquet files about one run: `rows` with every row of its results, and `needs` with
/// those that failed or had a value from a failed one. Rows without an element or a thread are in
/// `rows` only, even when they failed.
pub struct RunWriter<'a, W: Write + Send> {
    script: &'a Script,
    dependencies: &'a Dependencies,
    rows: Table<W, Rows>,
    needs: Table<W, Needs>,
    files: u32,
    chosen: Vec<(String, ElementId)>,
}

impl<'a, W: Write + Send> RunWriter<'a, W> {
    pub fn new(
        script: &'a Script,
        dependencies: &'a Dependencies,
        rows: W,
        needs: W,
    ) -> Result<Self, Error> {
        Ok(Self {
            script,
            dependencies,
            rows: Table::new(rows)?,
            needs: Table::new(needs)?,
            files: 0,
            chosen: Vec::new(),
        })
    }

    /// Takes what people said about labels, for the files that are added from now on.
    pub fn choose(&mut self, labels: Vec<(String, ElementId)>) {
        self.chosen = labels;
    }

    /// Adds one file of results. The first one has the number 0. After an error, both Parquet
    /// files are worth nothing.
    pub fn add(
        &mut self,
        results: impl Read + Seek,
        settings: &Settings,
    ) -> Result<FileRead, Error> {
        let mut matcher = Matcher::new(self.script);
        matcher.choose(self.chosen.iter().cloned());
        let mut file = File {
            number: self.files,
            checker: Checker::new(self.script, self.dependencies),
            rows: &mut self.rows,
            needs: &mut self.needs,
            labels: HashMap::new(),
            texts: HashSet::new(),
            injectors: HashMap::new(),
            recorded: HashSet::new(),
            held: HashMap::new(),
            matched: HashMap::new(),
            result: Ok(()),
        };
        let mut number = 0;
        let summary = jtl::read(results, settings, |row| {
            if file.result.is_err() {
                return;
            }
            file.row(number, row, &matcher);
            matcher.row(number, row, &mut |row, answer| file.answer(row, answer));
            number += 1;
        })?;
        let labels = matcher.finish(&mut |row, answer| file.answer(row, answer));
        file.result?;
        self.files += 1;
        Ok(FileRead {
            summary,
            checked: file.checker.finish(&labels.hidden),
            labels,
        })
    }

    /// Gives back what the rows and the needs were written to.
    pub fn finish(self) -> Result<(W, W), Error> {
        Ok((self.rows.finish()?, self.needs.finish()?))
    }
}

/// As JMeter writes it when the request itself had no port.
const NO_PORTS: &str = "Non HTTP response code: java.net.BindException";

/// A page that came, but a part of it could not be asked for: the load generator had no ports left. The
/// code is that of the page, and only the message says it.
fn code<'a>(row: &Row<'a>) -> Option<&'a str> {
    let code = row.code.filter(|code| !code.is_empty())?;
    let has_come = code.starts_with(['2', '3']);
    let says = |text: Option<&str>| text.is_some_and(|text| text.contains("BindException"));
    if !row.success && has_come && (says(row.message) || says(row.failure)) {
        return Some(NO_PORTS);
    }
    Some(code)
}

/// What a failure says about itself. The server's own words say little about an answer that came, so
/// there the assertion comes first.
fn message<'a>(row: &Row<'a>) -> Option<&'a str> {
    let has_come = row.code.is_some_and(|code| code.starts_with(['2', '3']));
    let texts = if has_come {
        [row.failure, row.message]
    } else {
        [row.message, row.failure]
    };
    let mut texts = texts.into_iter().flatten().map(str::trim);
    texts.find(|text| !row.success && !text.is_empty())
}

struct File<'a, 'w, W: Write + Send> {
    number: u32,
    checker: Checker<'a>,
    rows: &'w mut Table<W, Rows>,
    needs: &'w mut Table<W, Needs>,
    /// Labels and messages as the file has them, with what is written.
    labels: HashMap<String, Rc<str>>,
    texts: HashSet<Rc<str>>,
    /// By thread.
    injectors: HashMap<Rc<str>, Option<Rc<str>>>,
    /// Different values that the tester saved. After too many, no more are written: they are no
    /// place that requests can share.
    recorded: HashSet<Rc<str>>,
    /// Rows without an answer from the matcher.
    held: HashMap<u64, Held>,
    /// Rows with an answer that the checker hasn't placed yet.
    matched: HashMap<u64, Start>,
    /// The reader can't be stopped, so the first error waits for its end.
    result: Result<(), Error>,
}

impl<W: Write + Send> File<'_, '_, W> {
    fn row(&mut self, number: u64, row: &Row, matcher: &Matcher) {
        self.checker.row(number, row);
        let thread = row.thread.map(|thread| self.text(thread));
        let injector = thread.as_ref();
        let injector = injector.and_then(|thread| self.injector(thread, matcher));
        let held = Held {
            line: row.line,
            kind: row.kind,
            start: row.start,
            elapsed: row.elapsed,
            pauses: row.idle,
            label: self.label(row.label),
            code: code(row).map(|code| self.text(code)),
            message: message(row).map(|message| self.label(message)),
            success: row.success,
            thread,
            injector,
            all_threads: row.all_threads,
            group_threads: row.group_threads,
            bytes: row.bytes,
            latency: row.latency,
            connect: row.connect,
            recorded: row.recorded.and_then(|one| self.recorded(one)),
        };
        self.held.insert(number, held);
    }

    fn recorded(&mut self, one: Recorded) -> Option<(Rc<str>, Rc<str>)> {
        if self.recorded.len() > RECORDED {
            return None;
        }
        let value = self.text(one.value);
        self.recorded.insert(value.clone());
        Some((self.text(one.column), value))
    }

    fn label(&mut self, label: &str) -> Rc<str> {
        if let Some(known) = self.labels.get(label) {
            return known.clone();
        }
        if self.labels.len() >= KNOWN {
            self.labels.clear();
        }
        let clean: Rc<str> = clean_label(label).into();
        self.labels.insert(label.to_owned(), clean.clone());
        clean
    }

    fn text(&mut self, text: &str) -> Rc<str> {
        if let Some(known) = self.texts.get(text) {
            return known.clone();
        }
        if self.texts.len() >= KNOWN {
            self.texts.clear();
        }
        let text: Rc<str> = text.into();
        self.texts.insert(text.clone());
        text
    }

    fn injector(&mut self, thread: &Rc<str>, matcher: &Matcher) -> Option<Rc<str>> {
        if let Some(known) = self.injectors.get(thread) {
            return known.clone();
        }
        if self.injectors.len() >= KNOWN {
            self.injectors.clear();
        }
        let injector = matcher.injector(thread).map(|one| self.text(one));
        self.injectors.insert(thread.clone(), injector.clone());
        injector
    }

    fn answer(&mut self, number: u64, answer: Match) {
        if self.result.is_ok() {
            self.result = self.write(number, answer);
        }
    }

    fn write(&mut self, number: u64, answer: Match) -> Result<(), Error> {
        let Some(held) = self.held.remove(&number) else {
            return Ok(());
        };
        let file = self.number;
        self.rows
            .add(|rows| rows.add(file, number, &held, answer))?;
        if let (Match::Matched(_) | Match::Guessed(_), Some(thread)) = (answer, held.thread) {
            let start = Start {
                at: held.start,
                success: held.success,
                thread,
                code: held.code,
            };
            self.matched.insert(number, start);
        }
        let mut result = Ok(());
        self.checker.answer(number, answer, &mut |placed| {
            let Some(start) = self.matched.remove(&placed.row) else {
                return;
            };
            let is_hit = !start.success || placed.needs.iter().any(|need| need.failed);
            if is_hit && result.is_ok() {
                let place = (placed.element, placed.iteration);
                result =
                    (self.needs).add(|all| all.add(file, placed.row, &start, place, placed.needs));
            }
        });
        result
    }
}
