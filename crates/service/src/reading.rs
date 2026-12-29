//! Reads an uploaded file: from S3 to a temporary file without a name, then through the parser,
//! off the async threads.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use jiff::SignedDuration;
use jiff::tz::TimeZone;
use opentelemetry::{KeyValue, global};
use redthread_core::{
    DateOrder, FileId, FileKind, JmxReport, JtlReport, Layout, LoadProblem, LoadProblemKind,
    LogMessage, LogReport, MetricsReport, MissingColumn, Packing, ReadOutcome, ReadSettings,
    Refusal, RowTime, TimeFormat, Timestamp,
};
use redthread_ingest::{Compression, Encoding, Error, Limits, jmx, jtl, log, metrics};
use redthread_storage::{MatchingFile, ObjectError, ReadingId, ReadingRow, StorageError};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use tracing::Instrument;

use crate::operator::WorkerJobs;

/// A file that was started this often without an end is given up.
pub(crate) const MOST_STARTS: i32 = 5;
/// How long a file waits after a try that failed on our side, such as when S3 is down.
const WAITS: [SignedDuration; MOST_STARTS as usize - 1] = [
    SignedDuration::from_secs(10),
    SignedDuration::from_mins(1),
    SignedDuration::from_mins(5),
    SignedDuration::from_mins(30),
];
/// How much of a file is in memory while it comes from S3.
pub(crate) const PIECE: u64 = 8 * 1024 * 1024;
/// How often the front end can see progress.
const PROGRESS: Duration = Duration::from_millis(500);
/// How often the number of waiting files is reported.
const REPORT: Duration = Duration::from_secs(15);

/// Everything about reading that the operator can set.
#[derive(Clone, Debug)]
pub struct Reading {
    /// Holds one file per job while it is read, and the rows of the run that is analyzed.
    pub folder: PathBuf,
    pub jtl: Limits,
    pub jmx: Limits,
}

/// Shared with the thread that reads. Says how far it is, and tells it to stop.
#[derive(Clone, Debug, Default)]
pub(crate) struct Signals {
    read: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    /// The temporary file itself couldn't be read, which isn't the fault of its content.
    broken: Arc<AtomicBool>,
}

impl Signals {
    pub(crate) fn broken(&self) -> bool {
        self.broken.load(Ordering::Relaxed)
    }

    pub(crate) fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Also stops the thread when the job itself is dropped.
struct StopWhenDropped(Signals);

impl Drop for StopWhenDropped {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }
}

pub(crate) struct Watched {
    file: File,
    signals: Signals,
}

impl Watched {
    pub(crate) fn new(file: File, signals: &Signals) -> Self {
        Self {
            file,
            signals: signals.clone(),
        }
    }
}

impl Read for Watched {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.signals.stopped() {
            return Err(io::Error::other("stopped"));
        }
        match self.file.read(buffer) {
            Ok(read) => {
                self.signals.read.fetch_add(read as u64, Ordering::Relaxed);
                Ok(read)
            }
            Err(error) => {
                if error.kind() != io::ErrorKind::Interrupted {
                    self.signals.broken.store(true, Ordering::Relaxed);
                }
                Err(error)
            }
        }
    }
}

impl Seek for Watched {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

/// What went wrong on our side. The text ends up in the log, so it names no file.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Trouble {
    #[error("{0}")]
    Objects(#[from] ObjectError),
    #[error("the temporary file: {0}")]
    Disk(io::ErrorKind),
    #[error("the reader panicked")]
    Panicked,
    /// It was read before, so it isn't the file.
    #[error("a file that was read before can't be read any more")]
    ReadBefore,
    /// What a query says can hold a label, so this is only its kind.
    #[error("{0}")]
    Analysis(&'static str),
}

impl From<io::Error> for Trouble {
    fn from(error: io::Error) -> Self {
        Self::Disk(error.kind())
    }
}

impl From<tokio::task::JoinError> for Trouble {
    fn from(_: tokio::task::JoinError) -> Self {
        Self::Panicked
    }
}

struct Done {
    hash: Vec<u8>,
    outcome: ReadOutcome,
}

pub(crate) enum End<T> {
    Done(Result<T, Trouble>),
    /// This worker is stopping.
    Stopped,
    /// The file is to be read with other settings, by another job.
    Outdated,
}

impl WorkerJobs {
    pub(crate) async fn read(&self, id: ReadingId) -> Result<(), StorageError> {
        let Some(row) = self.store.begin_reading(id, MOST_STARTS).await? else {
            return Ok(());
        };
        if row.starts > MOST_STARTS {
            count_file(row.kind, "failed");
            tracing::error!(file = %id.file, "gave up a file that never came to an end");
            return Ok(());
        }
        tracing::info!(file = %id.file, start = row.starts, "reading started");
        let began = Instant::now();
        let signals = Signals::default();
        let work = self.fetch_and_parse(&row, &signals);
        let wanted = || {
            let read = signals.read.load(Ordering::Relaxed);
            self.store.note_progress(id, read)
        };
        let end = self.until_stopped(work, wanted, &signals).await?;
        let trouble = match end {
            End::Outdated => return Ok(()),
            End::Stopped => {
                tracing::info!(file = %id.file, "reading handed back");
                return self.store.hand_back_reading(id).await;
            }
            End::Done(Ok(done)) => return self.store_result(&row, done, began).await,
            End::Done(Err(trouble)) => trouble,
        };
        let wait = wait_after(row.starts);
        if let Some(wait) = wait {
            count_file(row.kind, "tried again");
            tracing::warn!(file = %id.file, error = %trouble, seconds = wait.as_secs(), "a file is read again later");
        } else {
            count_file(row.kind, "failed");
            tracing::error!(file = %id.file, error = %trouble, "gave up reading a file");
        }
        self.store.fail_reading(id, wait).await
    }

    /// Works until this worker stops, or nobody wants the result any more.
    pub(crate) async fn until_stopped<T, W: Future<Output = Result<bool, StorageError>>>(
        &self,
        work: impl Future<Output = Result<T, Trouble>>,
        wanted: impl Fn() -> W,
        signals: &Signals,
    ) -> Result<End<T>, StorageError> {
        let _guard = StopWhenDropped(signals.clone());
        let mut stop = self.stop.clone();
        tokio::pin!(work);
        let mut progress = tokio::time::interval(PROGRESS);
        loop {
            tokio::select! {
                done = &mut work => return Ok(End::Done(done)),
                () = stopped(&mut stop) => return Ok(End::Stopped),
                _ = progress.tick() => {
                    if !wanted().await? {
                        return Ok(End::Outdated);
                    }
                }
            }
        }
    }

    async fn fetch_and_parse(&self, row: &ReadingRow, signals: &Signals) -> Result<Done, Trouble> {
        let fetching = self
            .fetch(row.id.file, &row.object_key, row.size)
            .instrument(tracing::info_span!("fetch file"));
        let (file, hash) = fetching.await?;
        let kind = row.kind;
        let settings = row.settings.clone();
        let limits = match kind {
            // Nobody asks to read a picture.
            FileKind::Jtl | FileKind::Log | FileKind::Picture => self.reading.jtl,
            FileKind::Jmx => self.reading.jmx,
            FileKind::Metrics => Limits::METRICS,
        };
        let watched = Watched::new(file, signals);
        let span = tracing::info_span!("read file");
        let read = tokio::task::spawn_blocking(move || {
            span.in_scope(|| parse(watched, kind, &settings, limits))
        })
        .await?;
        if signals.broken() {
            return Err(Trouble::Disk(io::ErrorKind::Other));
        }
        let outcome = match read {
            Ok(outcome) => outcome,
            Err(error) => ReadOutcome::Refused(refusal(error)?),
        };
        Ok(Done { hash, outcome })
    }

    /// Copies the file from S3, and returns it at its start with its hash.
    pub(crate) async fn fetch(
        &self,
        id: FileId,
        key: &str,
        size: u64,
    ) -> Result<(File, Vec<u8>), Trouble> {
        let folder = self.reading.folder.clone();
        // It has no name, so it is gone with the process, however that ends.
        let mut file = tokio::task::spawn_blocking(move || tempfile::tempfile_in(folder)).await??;
        let mut hasher = Sha256::new();
        let mut key = key.to_owned();
        let mut at = 0;
        while at < size {
            let range = at..size.min(at + PIECE);
            let length = range.end - range.start;
            let data = match self.objects.read(&key, range.clone()).await {
                // Its object may just have been replaced by one with the same content.
                Err(ObjectError::Refused) => {
                    let now = self.store.file(id).await.ok().flatten();
                    key = now.map_or(key, |now| now.object_key);
                    self.objects.read(&key, range).await?
                }
                data => data?,
            };
            if data.len() as u64 != length {
                return Err(ObjectError::Refused.into());
            }
            at += length;
            (file, hasher) = tokio::task::spawn_blocking(move || {
                hasher.update(&data);
                file.write_all(&data)?;
                Ok::<_, io::Error>((file, hasher))
            })
            .await??;
        }
        file.seek(SeekFrom::Start(0))?;
        Ok((file, hasher.finalize().to_vec()))
    }

    /// Reads a file that was read before in another way.
    pub(crate) async fn open<T: Send + 'static>(
        &self,
        file: &MatchingFile,
        signals: &Signals,
        read: impl FnOnce(Watched) -> Result<T, Error> + Send + 'static,
    ) -> Result<T, Trouble> {
        let fetching = self.fetch(file.id, &file.object_key, file.size);
        let (copy, _) = fetching
            .instrument(tracing::info_span!("fetch file"))
            .await?;
        let watched = Watched::new(copy, signals);
        let span = tracing::info_span!("match file");
        let read = tokio::task::spawn_blocking(move || span.in_scope(|| read(watched))).await?;
        read.map_err(|_| Trouble::ReadBefore)
    }

    async fn store_result(
        &self,
        row: &ReadingRow,
        done: Done,
        began: Instant,
    ) -> Result<(), StorageError> {
        let storing = self
            .store
            .finish_reading(row.id, &done.hash, done.outcome)
            .instrument(tracing::info_span!("store result"));
        let Some(finished) = storing.await? else {
            return Ok(());
        };
        let file = row.id.file;
        let took = began.elapsed().as_secs_f64();
        let meter = global::meter("redthread");
        let kind = KeyValue::new("kind", row.kind.as_str());
        meter
            .u64_counter("redthread.read.bytes")
            .with_unit("By")
            .build()
            .add(row.size, std::slice::from_ref(&kind));
        match &finished.outcome {
            ReadOutcome::Refused(refusal) => {
                count_file(row.kind, "refused");
                tracing::info!(%file, reason = refusal.code(), "file refused");
            }
            ReadOutcome::Jmx(_) | ReadOutcome::Log(_) | ReadOutcome::Metrics(_) => {
                count_file(row.kind, "read");
                tracing::info!(%file, "file read");
            }
            ReadOutcome::Jtl(report) => {
                count_file(row.kind, "read");
                let lines = report.rows + report.nested + report.broken;
                #[expect(clippy::cast_precision_loss, reason = "a metric")]
                let speed = lines as f64 / took.max(0.001);
                meter
                    .f64_histogram("redthread.read.lines_per_second")
                    .build()
                    .record(speed, &[]);
                tracing::info!(%file, lines, "file read");
            }
        }
        if let Some(unused) = finished.unused_object
            && let Err(error) = self.objects.delete(&unused).await
        {
            tracing::warn!(%file, %error, "a second copy of a file is left in S3");
        }
        Ok(())
    }

    /// Reports how many files wait, for as long as it is polled.
    pub async fn report_waiting(&self) -> ! {
        let gauge = global::meter("redthread")
            .i64_gauge("redthread.files.waiting")
            .build();
        loop {
            // Without Postgres there is nothing to say.
            if let Ok(waiting) = self.store.files_waiting().await {
                gauge.record(waiting, &[]);
            }
            tokio::time::sleep(REPORT).await;
        }
    }
}

/// `None` when it was started often enough.
pub(crate) fn wait_after(starts: i32) -> Option<SignedDuration> {
    let before = usize::try_from(starts).unwrap_or(0).saturating_sub(1);
    WAITS.get(before).copied()
}

async fn stopped(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

fn count_file(kind: FileKind, outcome: &'static str) {
    global::meter("redthread")
        .u64_counter("redthread.files.read")
        .build()
        .add(
            1,
            &[
                KeyValue::new("kind", kind.as_str()),
                KeyValue::new("outcome", outcome),
            ],
        );
}

/// The settings are checked when they are saved, so an unknown timezone only happens after the
/// server's own list changed. It then counts as not given.
fn parse(
    input: Watched,
    kind: FileKind,
    settings: &ReadSettings,
    limits: Limits,
) -> Result<ReadOutcome, Error> {
    if kind == FileKind::Jmx {
        let script = jmx::read(input, &limits)?;
        return Ok(ReadOutcome::Jmx(JmxReport {
            elements: script.elements.iter().map(count_elements).sum(),
        }));
    }
    if kind == FileKind::Log {
        let summary = log::read(input, &log_settings(settings, limits))?;
        return Ok(ReadOutcome::Log(log_report(summary)));
    }
    let settings = jtl_settings(settings, limits);
    if kind == FileKind::Metrics {
        let summary = metrics::read(input, &settings, |_, _| {})?;
        let time = |at: jiff::Timestamp| Timestamp::from_millis(at.as_millisecond());
        return Ok(ReadOutcome::Metrics(MetricsReport {
            columns: summary.columns.into_iter().map(|(_, name)| name).collect(),
            rows: summary.rows,
            broken: summary.broken,
            without_zone: summary.without_zone,
            first: summary.first.map(time),
            last: summary.last.map(time),
        }));
    }
    let mut first = None;
    let mut last = None;
    let summary = jtl::read(input, &settings, |row| {
        let start = row.start.as_millisecond();
        // The pauses of a transaction aren't in its time, but it does end after them.
        let whole = row.elapsed.saturating_add(row.idle.unwrap_or_default());
        let end = start.saturating_add(i64::try_from(whole.as_millis()).unwrap_or(0));
        first = Some(first.map_or(start, |first: i64| first.min(start)));
        last = Some(last.map_or(end, |last: i64| last.max(end)));
    })?;
    Ok(ReadOutcome::Jtl(report(summary, first, last)))
}

fn zone(settings: &ReadSettings) -> Option<TimeZone> {
    let name = settings.timezone.as_deref()?;
    TimeZone::get(name).ok()
}

pub(crate) fn log_settings(settings: &ReadSettings, limits: Limits) -> log::Settings {
    log::Settings {
        zone: zone(settings),
        limits,
    }
}

fn log_report(summary: log::Summary) -> LogReport {
    let time = |at: jiff::Timestamp| Timestamp::from_millis(at.as_millisecond());
    let problem = |found: log::Problem| LoadProblem {
        kind: match found.kind {
            log::ProblemKind::OutOfMemory => LoadProblemKind::OutOfMemory,
            log::ProblemKind::OutOfPorts => LoadProblemKind::OutOfPorts,
            log::ProblemKind::LostRemote => LoadProblemKind::LostRemote,
        },
        count: found.seen.count,
        first: time(found.seen.first),
        last: time(found.seen.last),
        line: found.seen.line,
    };
    let message = |group: log::Group| LogMessage {
        is_error: group.level == log::Level::Error,
        text: group.text,
        count: group.seen.count,
        first: time(group.seen.first),
        last: time(group.seen.last),
        line: group.seen.line,
    };
    LogReport {
        entries: summary.entries,
        problems: summary.problems.into_iter().map(problem).collect(),
        messages: summary.groups.into_iter().map(message).collect(),
        others: summary.others,
        zone_guessed: summary.zone_guessed,
        first: time(summary.first),
        last: time(summary.last),
    }
}

pub(crate) fn jtl_settings(settings: &ReadSettings, limits: Limits) -> jtl::Settings {
    jtl::Settings {
        zone: zone(settings),
        date_order: settings.date_order.map(|order| match order {
            DateOrder::YearFirst => jtl::DateOrder::YearFirst,
            DateOrder::DayFirst => jtl::DateOrder::DayFirst,
            DateOrder::MonthFirst => jtl::DateOrder::MonthFirst,
        }),
        stamp: match settings.row_time {
            RowTime::Start => jtl::Stamp::Start,
            RowTime::End => jtl::Stamp::End,
        },
        accept_broken: settings.accept_broken,
        limits,
    }
}

fn count_elements(element: &jmx::Element) -> u64 {
    1 + element.children.iter().map(count_elements).sum::<u64>()
}

fn report(summary: jtl::Summary, first: Option<i64>, last: Option<i64>) -> JtlReport {
    JtlReport {
        rows: summary.rows,
        nested: summary.nested,
        broken: summary.broken,
        broken_lines: summary.broken_lines,
        cut_off: summary.cut_off,
        missing: summary
            .missing
            .into_iter()
            .map(|column| MissingColumn {
                column: column.name().to_owned(),
                setting: column.setting().to_owned(),
            })
            .collect(),
        layout: match summary.layout {
            jtl::Layout::Csv { delimiter, header } => Layout::Csv { delimiter, header },
            jtl::Layout::Xml => Layout::Xml,
        },
        packing: match summary.compression {
            Compression::None => Packing::None,
            Compression::Gzip => Packing::Gzip,
            Compression::Zip => Packing::Zip,
        },
        encoding: match summary.encoding {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16 => "UTF-16",
            Encoding::Declared(name) => name,
        }
        .to_owned(),
        time: match summary.time {
            jtl::TimeFormat::Milliseconds => TimeFormat::Milliseconds,
            jtl::TimeFormat::Text(jtl::DateOrder::YearFirst) => TimeFormat::YearFirst,
            jtl::TimeFormat::Text(jtl::DateOrder::DayFirst) => TimeFormat::DayFirst,
            jtl::TimeFormat::Text(jtl::DateOrder::MonthFirst) => TimeFormat::MonthFirst,
        },
        zone_guessed: summary.zone_guessed,
        first: first.map(Timestamp::from_millis),
        last: last.map(Timestamp::from_millis),
    }
}

/// An error of the parser is about the file, except when it couldn't read our own copy.
fn refusal(error: Error) -> Result<Refusal, Trouble> {
    Ok(match error {
        Error::Io(kind) => return Err(Trouble::Disk(kind)),
        Error::Empty => Refusal::Empty,
        Error::NotText => Refusal::NotText,
        Error::DamagedArchive => Refusal::DamagedArchive,
        Error::ArchiveFiles(files) => Refusal::ArchiveFiles {
            files: files as u64,
        },
        Error::ArchiveKind => Refusal::ArchiveKind,
        Error::TooLarge { limit } => Refusal::TooLarge { limit },
        Error::Doctype { line } => Refusal::Doctype { line },
        Error::TooDeep { line, limit } => Refusal::TooDeep {
            line,
            limit: limit as u64,
        },
        Error::TooManyElements { limit } => Refusal::TooManyElements {
            limit: limit as u64,
        },
        Error::ValueTooLong { line, limit } => Refusal::ValueTooLong {
            line,
            limit: limit as u64,
        },
        Error::BrokenXml { line } => Refusal::BrokenXml { line },
        Error::NotAJmx { line } => Refusal::NotAJmx { line },
        Error::NotAJtl { line } => Refusal::NotAJtl { line },
        Error::NotALog => Refusal::NotALog,
        Error::MissingColumn { line, column } => Refusal::MissingColumn {
            line,
            column: column.name().to_owned(),
            setting: column.setting().to_owned(),
        },
        Error::UnknownTime { line } => Refusal::UnknownTime { line },
        Error::AmbiguousDate { line } => Refusal::AmbiguousDate { line },
        Error::Averages { line } => Refusal::Averages { line },
        Error::NoTimes => Refusal::NoTimes,
        Error::NoNumbers => Refusal::NoNumbers,
        Error::TooManySeries { limit } => Refusal::TooManySeries {
            limit: limit as u64,
        },
        Error::JmeterResults => Refusal::JmeterResults,
        Error::TooManyBroken {
            broken,
            total,
            first,
        } => Refusal::TooManyBroken {
            broken,
            total,
            first,
        },
    })
}
