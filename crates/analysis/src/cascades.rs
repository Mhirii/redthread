//! Which failures go back to an earlier one, and when nearly everything failed at once.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::ops::Range;
use std::path::Path;

use datafusion::arrow::array::{AsArray, ListArray};
use datafusion::arrow::datatypes::{TimestampMillisecondType, UInt32Type, UInt64Type};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::cast::as_list_array;
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use redthread_core::{
    Attributed, Cascades, Cause, DependencyCheck, DependencyId, ElementId, ElementKind, JtlCheck,
    Outage, Skipped, TimeWindow, Timestamp,
};
use redthread_script::{Dependencies, Script};

use crate::codes::is_own;
use crate::read::{integers, texts, times};
use crate::run::{BUCKET, down_to_bucket};
use crate::{Error, FileRead, Run};

/// What an outage is looked for in, from every bucket on. In milliseconds.
const WINDOW: i64 = 30_000;
/// Requests that fail together at least.
const FEWEST_REQUESTS: usize = 3;
/// Samples of a request in a window, below which it says nothing.
const FEWEST_SAMPLES: u64 = 3;
/// One in so many samples of a request fails.
const ONE_IN: u64 = 5;

impl Run {
    /// By the rules for cascades in `docs/script-model.md`. `needs` and `files` are what the
    /// [`RunWriter`](crate::RunWriter) of this run gave.
    pub async fn cascades(
        &self,
        script: &Script,
        dependencies: &Dependencies,
        needs: &Path,
        files: &[FileRead],
    ) -> Result<Cascades, Error> {
        let trust = trust(dependencies, files);
        let mut own = self.requests().await?;
        each_need(needs, |need| {
            // What had no chance says nothing about the server.
            if need.counted(&trust).next().is_some() {
                let bucket = own.get_mut(&down_to_bucket(need.start));
                if let Some(all) = bucket.and_then(|requests| requests.get_mut(&need.element)) {
                    all.samples -= 1;
                    all.failures -= u64::from(!need.success);
                }
            }
        })?;
        let outages = outages(&own);
        let mut found = Finder::new(script, &trust, &outages);
        each_need(needs, |need| found.row(&need))?;
        Ok(Cascades {
            attributed: found.finish(),
            outages,
            skipped: skipped(files),
        })
    }

    /// The samples of each request in each bucket.
    async fn requests(&self) -> Result<Requests, Error> {
        let mut requests = Requests::new();
        let table = self.context.sql(REQUESTS).await?;
        for batch in table.collect().await? {
            let (at, elements) = (times(&batch, 0)?, texts(&batch, 1)?);
            let (samples, failures) = (integers(&batch, 2)?, integers(&batch, 3)?);
            for row in 0..batch.num_rows() {
                let bucket = requests.entry(at.value(row)).or_default();
                let one = bucket.entry(element(elements.value(row), "counts")?);
                let one = one.or_default();
                one.samples += samples.value(row).unsigned_abs();
                one.failures += failures.value(row).unsigned_abs();
            }
        }
        Ok(requests)
    }
}

const REQUESTS: &str = "
    SELECT bucket, element, sum(samples), sum(failures)
    FROM counts
    WHERE kind = 'request' AND element IS NOT NULL
    GROUP BY bucket, element";

type Requests = BTreeMap<i64, HashMap<ElementId, Outcome>>;

#[derive(Default)]
struct Outcome {
    samples: u64,
    failures: u64,
}

fn element(text: &str, file: &'static str) -> Result<ElementId, Error> {
    text.parse().map_err(|_| Error::NotOurs(file))
}

/// The dependencies that count, and whether each is a guess.
fn trust(dependencies: &Dependencies, files: &[FileRead]) -> HashMap<DependencyId, bool> {
    let mut checks: HashMap<DependencyId, DependencyCheck> = HashMap::new();
    for check in files.iter().flat_map(|file| &file.checked.checks) {
        checks
            .entry(check.dependency)
            .and_modify(|all| all.add(check))
            .or_insert(*check);
    }
    let trusted = dependencies.list.iter().filter_map(|one| {
        let check = checks.get(&one.id)?;
        let counts = check.result() != JtlCheck::Contradicted && !check.fails_anyway();
        counts.then(|| (one.id, check.result() == JtlCheck::NotTested))
    });
    trusted.collect()
}

fn outages(own: &Requests) -> Vec<Outage> {
    let (Some((&first, _)), Some((&last, _))) = (own.first_key_value(), own.last_key_value())
    else {
        return Vec::new();
    };
    let mut found: Vec<(i64, i64)> = Vec::new();
    let mut is_out = false;
    let last = first.max(last + BUCKET - WINDOW);
    for start in (first..=last).step_by(BUCKET as usize) {
        let end = start + WINDOW;
        let (all, failing) = failing(own, start..end, FEWEST_SAMPLES);
        let begins = failing >= FEWEST_REQUESTS && failing * 2 >= all;
        // When an error starts the next loop, only the first requests are left.
        let goes_on = is_out && failing * 2 > all;
        if begins || goes_on {
            match found.last_mut() {
                Some(before) if is_out || before.1 >= start => before.1 = end,
                _ => found.push((start, end)),
            }
            is_out = true;
        } else if all > 0 {
            is_out = false;
        }
        // While every thread waits for an answer, nothing starts, and that says nothing.
    }
    let windows = found.into_iter().filter_map(|(start, end)| {
        // Without the seconds in which all was well.
        let is_bad = |&at: &i64| {
            let (all, failing) = failing(own, at..at + BUCKET, 1);
            failing > 0 && failing * 2 >= all
        };
        let mut bad = (start..end).step_by(BUCKET as usize).filter(is_bad);
        let first = bad.next().unwrap_or(start);
        let end = bad.last().unwrap_or(first) + BUCKET;
        let at = Timestamp::from_millis;
        TimeWindow::new(at(first), at(end)).ok()
    });
    windows.map(|window| Outage { window }).collect()
}

/// The requests with enough samples in this time, and how many of them fail too often.
fn failing(own: &Requests, time: Range<i64>, fewest: u64) -> (usize, usize) {
    let mut requests: HashMap<ElementId, Outcome> = HashMap::new();
    for (&element, one) in own.range(time).flat_map(|(_, bucket)| bucket) {
        let all = requests.entry(element).or_default();
        all.samples += one.samples;
        all.failures += one.failures;
    }
    requests.retain(|_, one| one.samples >= fewest);
    let failing = requests.values();
    let failing = failing.filter(|one| one.failures * ONE_IN >= one.samples);
    (requests.len(), failing.count())
}

fn skipped(files: &[FileRead]) -> Vec<Skipped> {
    let mut all: Vec<Skipped> = Vec::new();
    for one in files.iter().flat_map(|file| &file.checked.skipped) {
        let same = |other: &&mut Skipped| {
            (other.element, other.because_of) == (one.element, one.because_of)
        };
        match all.iter_mut().find(same) {
            Some(known) => known.times += one.times,
            None => all.push(*one),
        }
    }
    all
}

/// One line of `needs`.
struct Line<'a> {
    file: u32,
    row: u64,
    start: i64,
    success: bool,
    thread: &'a str,
    iteration: u64,
    element: ElementId,
    /// The rows that failed, with the dependencies on them.
    failed: Vec<(u64, DependencyId)>,
    code: &'a str,
}

impl Line<'_> {
    /// The failed rows it needed, and whether that is a guess.
    fn counted(&self, trust: &HashMap<DependencyId, bool>) -> impl Iterator<Item = (u64, bool)> {
        let counted = |(row, dependency)| Some((row, *trust.get(&dependency)?));
        self.failed.iter().copied().filter_map(counted)
    }
}

/// In the order they were written, which is the order of the file within each thread.
fn each_need(needs: &Path, mut each: impl FnMut(Line)) -> Result<(), Error> {
    let unreadable = |error| Error::Unreadable("needs", error);
    let file = File::open(needs).map_err(|error| unreadable(error.into()))?;
    let batches = ParquetRecordBatchReaderBuilder::try_new(file).map_err(unreadable)?;
    for batch in batches.build().map_err(unreadable)? {
        lines(&batch.map_err(|error| unreadable(error.into()))?, &mut each)?;
    }
    Ok(())
}

fn lines(batch: &RecordBatch, each: &mut impl FnMut(Line)) -> Result<(), Error> {
    let files = batch.column(0).as_primitive::<UInt32Type>();
    let rows = batch.column(1).as_primitive::<UInt64Type>();
    let starts = batch.column(2).as_primitive::<TimestampMillisecondType>();
    let successes = batch.column(3).as_boolean();
    let threads = batch.column(4).as_string::<i32>();
    let iterations = batch.column(5).as_primitive::<UInt64Type>();
    let elements = batch.column(6).as_string::<i32>();
    let failed_rows: &ListArray = as_list_array(batch.column(7))?;
    let dependencies = as_list_array(batch.column(8))?;
    let codes = batch.column(9).as_string::<i32>();
    for at in 0..batch.num_rows() {
        let (failed, through) = (failed_rows.value(at), dependencies.value(at));
        let failed = failed.as_primitive::<UInt64Type>().values().iter();
        let through = through.as_string::<i32>().iter().flatten();
        let failed = failed.zip(through).map(|(&row, dependency)| {
            let dependency = dependency.parse().map_err(|_| Error::NotOurs("needs"));
            Ok((row, dependency?))
        });
        each(Line {
            file: files.value(at),
            row: rows.value(at),
            start: starts.value(at),
            success: successes.value(at),
            thread: threads.value(at),
            iteration: iterations.value(at),
            element: element(elements.value(at), "needs")?,
            failed: failed.collect::<Result<_, Error>>()?,
            // Without one it is an empty text.
            code: codes.value(at),
        });
    }
    Ok(())
}

/// The failure that others go back to.
#[derive(Clone, Copy)]
struct First {
    cause: Cause,
    row: u64,
    at: i64,
    is_guess: bool,
    /// The load generator made it fail.
    is_own: bool,
}

/// The last failures of one thread.
#[derive(Default)]
struct Thread {
    requests: HashMap<ElementId, (u64, First)>,
    /// The first failure in each user action whose row comes later, with its iteration.
    inside: HashMap<ElementId, (u64, First)>,
    /// The user actions whose row came first, with their iteration, start and code.
    waiting: HashMap<ElementId, (u64, i64, String)>,
}

type Key = (Cause, i64, ElementId, i64, bool, bool, String);

struct Finder<'a> {
    trust: &'a HashMap<DependencyId, bool>,
    outages: &'a [Outage],
    /// The user actions around each request, and whether their row comes first.
    around: HashMap<ElementId, Vec<(ElementId, bool)>>,
    kinds: HashMap<ElementId, ElementKind>,
    threads: HashMap<(u32, String), Thread>,
    found: BTreeMap<Key, u64>,
}

impl<'a> Finder<'a> {
    fn new(script: &Script, trust: &'a HashMap<DependencyId, bool>, outages: &'a [Outage]) -> Self {
        let mut around: HashMap<ElementId, Vec<(ElementId, bool)>> = HashMap::new();
        // What is around an element comes before it.
        for one in &script.elements {
            let mut all = Vec::new();
            if let Some(parent) = one.parent {
                all.extend(around.get(&parent).into_iter().flatten().copied());
            }
            if let ElementKind::Transaction { parent_sample } = one.kind {
                all.push((one.id, parent_sample));
            }
            around.insert(one.id, all);
        }
        Self {
            trust,
            outages,
            around,
            kinds: script
                .elements
                .iter()
                .map(|one| (one.id, one.kind))
                .collect(),
            threads: HashMap::new(),
            found: BTreeMap::new(),
        }
    }

    fn row(&mut self, need: &Line) {
        if need.success {
            return;
        }
        let thread = (self.threads)
            .entry((need.file, need.thread.to_owned()))
            .or_default();
        if let Some(ElementKind::Transaction { parent_sample }) = self.kinds.get(&need.element) {
            if *parent_sample {
                let waits = (need.iteration, need.start, need.code.to_owned());
                thread.waiting.insert(need.element, waits);
            } else if let Some((iteration, first)) = thread.inside.remove(&need.element)
                && iteration == need.iteration
            {
                count(&mut self.found, first, need.element, need.start, need.code);
            }
            return;
        }
        let outage = (self.outages.iter()).find(|one| holds(one.window, need.start));
        let first = if let Some(outage) = outage {
            First {
                cause: Cause::Outage(outage.window),
                row: need.row,
                at: need.start,
                is_guess: false,
                is_own: false,
            }
        } else {
            let goes_back = need.counted(self.trust).filter_map(|(row, is_guess)| {
                let mut requests = thread.requests.values();
                let (_, first) = requests.find(|(known, _)| *known == row)?;
                Some(First {
                    is_guess: first.is_guess || is_guess,
                    ..*first
                })
            });
            let goes_back = goes_back.min_by_key(|first| (first.row, first.is_guess));
            if let Some(first) = goes_back {
                count(&mut self.found, first, need.element, need.start, need.code);
            }
            goes_back.unwrap_or(First {
                cause: Cause::Request(need.element),
                row: need.row,
                at: need.start,
                is_guess: false,
                is_own: is_own(need.code),
            })
        };
        thread.requests.insert(need.element, (need.row, first));
        for &(action, comes_first) in self.around.get(&need.element).into_iter().flatten() {
            if comes_first {
                if let Some((iteration, start, code)) = thread.waiting.remove(&action)
                    && iteration == need.iteration
                {
                    count(&mut self.found, first, action, start, &code);
                }
            } else {
                let known = thread.inside.get(&action);
                if known.is_none_or(|(iteration, _)| *iteration != need.iteration) {
                    thread.inside.insert(action, (need.iteration, first));
                }
            }
        }
    }

    fn finish(self) -> Vec<Attributed> {
        let attributed = |(key, failures): (Key, u64)| {
            let (cause, cause_at, element, at, is_guess, is_own, code) = key;
            Attributed {
                cause,
                cause_at: Timestamp::from_millis(cause_at),
                element,
                at: Timestamp::from_millis(at),
                failures,
                is_guess,
                code,
                is_own,
            }
        };
        self.found.into_iter().map(attributed).collect()
    }
}

fn holds(window: TimeWindow, millis: i64) -> bool {
    let at = Timestamp::from_millis(millis);
    window.start() <= at && at < window.end()
}

fn count(found: &mut BTreeMap<Key, u64>, first: First, element: ElementId, start: i64, code: &str) {
    let (cause_at, at) = (down_to_bucket(first.at), down_to_bucket(start));
    let key = (
        first.cause,
        cause_at,
        element,
        at,
        first.is_guess,
        first.is_own,
        code.to_owned(),
    );
    *found.entry(key).or_default() += 1;
}
