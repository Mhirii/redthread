//! What a piece of evidence shows, read from the run that it is about.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use redthread_analysis::{MAX_ROWS, QueryError, Sentence};
use redthread_core::{
    CampaignId, DrawingKind, EvidenceContent, FileId, FileKind, FileState, Lines, NodeId, NodeKind,
    ReadingState, RunId, Source, TimeWindow, Timestamp, Viewer, visible_to,
};
use redthread_ingest::Limits;
use redthread_ingest::jtl::{self, Column, Layout, Row};
use redthread_ingest::log;
use redthread_storage::{Bytes, FileRow, ObjectError, Objects};
use tokio::runtime::Handle;
use tokio::time::{Instant, timeout_at};
use tracing::{Instrument, Span, info_span};

use crate::drawings::{Drawing, Evidence, LogLine, Value, drawing_of, time_text};
use crate::questions::QUERY_TIME;
use crate::reading::{PIECE, jtl_settings, log_settings};
use crate::{AuthContext, Result, Service, ServiceError};

/// What a line of a log says when the evidence names no columns.
const WORDS: [Column; 4] = [
    Column::Label,
    Column::Code,
    Column::Message,
    Column::Failure,
];

impl Service {
    /// For a client, and for whoever doesn't see the card, there is nothing.
    pub async fn read_evidence(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        card: NodeId,
    ) -> Result<Evidence> {
        let found = self.store.campaign(campaign).await?;
        let project = found.ok_or(ServiceError::NotFound)?.project;
        self.hide_unless_editor(context, project).await?;
        let board = self.store.board(campaign).await?;
        let board = visible_to(&board, Viewer::Team(context.user()));
        let node = board
            .nodes()
            .get(&card)
            .cloned()
            .ok_or(ServiceError::NotFound)?;
        let NodeKind::Evidence {
            run, time, content, ..
        } = node.content.kind
        else {
            return Err(ServiceError::NotFound);
        };
        let (kind, source) = match content {
            EvidenceContent::Text { text } => return Ok(Evidence::Text { text }),
            EvidenceContent::File { file } => return self.picture(campaign, file).await,
            EvidenceContent::Drawing { kind, source } => (kind, source),
        };
        let Some(run) = run else {
            return Ok(Evidence::Missing);
        };
        let its_run = self.store.run(run).await?;
        if its_run.is_none_or(|run| run.campaign != campaign) {
            return Ok(Evidence::Missing);
        }
        match source {
            Source::Query { sql } => {
                let answer = self
                    .ask_run(run, &sql, time.map(|time| time.window))
                    .await?;
                let answer = answer.ok_or(ServiceError::NotAnalyzed)?;
                if answer.rows.is_empty() {
                    return Ok(Evidence::Missing);
                }
                let drawing = drawing_of(kind, answer).map_err(ServiceError::NoDrawing)?;
                Ok(Evidence::Drawing { drawing })
            }
            Source::File {
                file,
                columns,
                window,
                ..
            } if kind == DrawingKind::Curve => {
                let reading = self.read_curve(run, file, &columns, window);
                Ok(
                    match reading
                        .instrument(info_span!("read curve", %run, %file))
                        .await?
                    {
                        Some(drawing) => Evidence::Drawing { drawing },
                        None => Evidence::Missing,
                    },
                )
            }
            Source::File {
                file,
                lines,
                columns,
                window,
                highlight,
            } => {
                let found = self.readable(run, file).await?;
                let is_log = found.as_ref().is_some_and(|it| it.kind == FileKind::Log);
                let columns = if is_log {
                    check_log(kind, &lines, &columns)?;
                    Vec::new()
                } else {
                    columns_of(kind, &columns)?
                };
                let Some(found) = found else {
                    return Ok(Evidence::Missing);
                };
                let wanted = Wanted {
                    kind,
                    columns,
                    lines,
                    window,
                    highlight,
                };
                let reading = self.read_lines(found, wanted);
                let drawing = reading.instrument(info_span!("read lines", %run, %file));
                Ok(match drawing.await? {
                    Some(drawing) => Evidence::Drawing { drawing },
                    None => Evidence::Missing,
                })
            }
        }
    }

    /// Any run of the campaign can have it, because a card without a run can show one too.
    async fn picture(&self, campaign: CampaignId, id: FileId) -> Result<Evidence> {
        Ok(match self.picture_of(campaign, id).await? {
            Some(_) => Evidence::Picture { file: id },
            None => Evidence::Missing,
        })
    }

    pub(crate) async fn picture_of(
        &self,
        campaign: CampaignId,
        id: FileId,
    ) -> Result<Option<FileRow>> {
        let Some(file) = self.store.file(id).await? else {
            return Ok(None);
        };
        let its_run = self.store.run(file.run).await?;
        let shows = file.kind == FileKind::Picture
            && file.state == FileState::Uploaded
            && its_run.is_some_and(|run| run.campaign == campaign);
        Ok(shows.then_some(file))
    }

    /// A file of this run that was read.
    async fn readable(&self, run: RunId, id: FileId) -> Result<Option<FileRow>> {
        let file = self.store.file(id).await?;
        Ok(file.filter(|file| {
            file.run == run
                && matches!(file.kind, FileKind::Jtl | FileKind::Log)
                && file.state == FileState::Uploaded
                && file.reading == ReadingState::Read
        }))
    }

    /// `None` when the file doesn't have them.
    async fn read_lines(&self, file: FileRow, wanted: Wanted) -> Result<Option<Drawing>> {
        let asked = Instant::now();
        let place = self.questions.take(asked).await?;
        let input = Remote::new(&self.files.objects, &file);
        let _end = SetWhenDropped::new(&input);
        let (kind, settings) = (file.kind, file.settings);
        let span = Span::current();
        let work = tokio::task::spawn_blocking(move || {
            let _place = place;
            span.in_scope(|| match kind {
                FileKind::Log => wanted.read_log(input, &log_settings(&settings, Limits::JTL)),
                _ => wanted.read(input, &jtl_settings(&settings, Limits::JTL)),
            })
        });
        let done = timeout_at(asked + QUERY_TIME, work).await;
        done.map_err(|_| QueryError::TooSlow)?
            .map_err(|_| ServiceError::Internal("reading a file panicked"))?
    }
}

/// A log is only drawn as it is, and not all of it.
fn check_log(kind: DrawingKind, lines: &[Lines], columns: &[String]) -> Result<()> {
    let refuse = |text: String| Err(ServiceError::NoDrawing(Sentence::new(text)));
    if kind != DrawingKind::Log || !columns.is_empty() {
        return refuse("Lines of a log can only be drawn as log, without columns.".to_owned());
    }
    let first = lines.iter().map(|range| range.first).min();
    let last = lines.iter().map(|range| range.last).max();
    match first.zip(last) {
        Some((first, last)) if last.saturating_sub(first) < MAX_ROWS as u64 => Ok(()),
        _ => refuse(format!(
            "Point at lines of the log that are at most {MAX_ROWS} apart."
        )),
    }
}

/// Which columns of the file are drawn.
fn columns_of(kind: DrawingKind, names: &[String]) -> Result<Vec<Column>> {
    let refuse = |text: String| Err(ServiceError::NoDrawing(Sentence::new(text)));
    if !matches!(kind, DrawingKind::Log | DrawingKind::Values) {
        return refuse(
            "Lines of a JTL can only be drawn as log or values. Use a query for the others."
                .to_owned(),
        );
    }
    if names.is_empty() {
        return Ok(WORDS.to_vec());
    }
    let mut columns = Vec::new();
    for name in names {
        let found = Column::ALL.into_iter().find(|one| one.name() == name);
        match found {
            Some(column) if columns.contains(&column) => {}
            Some(column) => columns.push(column),
            None => return refuse(format!("A JTL has no column {name}.")),
        }
    }
    Ok(columns)
}

struct Wanted {
    kind: DrawingKind,
    columns: Vec<Column>,
    /// All lines when empty.
    lines: Vec<Lines>,
    window: Option<TimeWindow>,
    highlight: Vec<Lines>,
}

struct Picked {
    line: u64,
    at: String,
    values: Vec<(Column, String)>,
}

fn is_within(line: u64, ranges: &[Lines]) -> bool {
    ranges
        .iter()
        .any(|range| (range.first..=range.last).contains(&line))
}

impl Wanted {
    /// Off the async threads.
    fn read(&self, input: Remote, settings: &jtl::Settings) -> Result<Option<Drawing>> {
        let (broken, enough) = (Arc::clone(&input.broken), Arc::clone(&input.enough));
        let last_line = self.lines.iter().map(|range| range.last).max();
        let mut picked: Vec<Picked> = Vec::new();
        let mut last_seen = 0;
        // Ranges with a row in them.
        let mut found = vec![false; self.lines.len()];
        let read = jtl::read(input, settings, |row| {
            if enough.load(Ordering::Relaxed) {
                return;
            }
            last_seen = row.line;
            if last_line.is_some_and(|last| row.line >= last) || picked.len() > MAX_ROWS {
                enough.store(true, Ordering::Relaxed);
            }
            for (range, found) in self.lines.iter().zip(&mut found) {
                *found |= is_within(row.line, &[*range]);
            }
            if self.wants(row) {
                picked.push(Picked {
                    line: row.line,
                    at: time_text(Timestamp::from_millis(row.start.as_millisecond())),
                    values: self
                        .columns
                        .iter()
                        .filter_map(|column| Some((*column, value_of(row, *column)?)))
                        .collect(),
                });
            }
        });
        if broken.load(Ordering::Relaxed) {
            return Err(ObjectError::Unavailable.into());
        }
        if picked.len() > MAX_ROWS {
            return Err(ServiceError::NoDrawing(Sentence::new(format!(
                "A drawing takes at most {MAX_ROWS} lines."
            ))));
        }
        match read {
            // It stopped here on purpose, and all before this is right.
            _ if enough.load(Ordering::Relaxed) => {}
            // In XML, the last lines of a file are no rows.
            Ok(summary) if summary.layout == Layout::Xml => {}
            // Or something would be left out without saying it.
            Ok(_) if last_line.is_some_and(|last| last > last_seen) => return Ok(None),
            Ok(_) => {}
            Err(_) => return Ok(None),
        }
        if picked.is_empty() || found.contains(&false) {
            return Ok(None);
        }
        self.draw(picked).map(Some)
    }

    /// The lines of a log. It can end before the last one.
    fn read_log(&self, input: Remote, settings: &log::Settings) -> Result<Option<Drawing>> {
        let broken = Arc::clone(&input.broken);
        let first = self.lines.iter().map(|range| range.first).min();
        let last = self.lines.iter().map(|range| range.last).max();
        let (first, last) = (first.unwrap_or(1), last.unwrap_or(1));
        let read = log::lines(input, settings, first, last);
        if broken.load(Ordering::Relaxed) {
            return Err(ObjectError::Unavailable.into());
        }
        let Ok(read) = read else { return Ok(None) };
        let time = |at: jiff::Timestamp| Timestamp::from_millis(at.as_millisecond());
        let lines: Vec<LogLine> = read
            .into_iter()
            .filter(|line| self.has(line.number, line.at.map(time)))
            .map(|line| LogLine {
                at: line.at.map(|at| time_text(time(at))).unwrap_or_default(),
                words: line.text,
                red: is_within(line.number, &self.highlight),
            })
            .collect();
        Ok((!lines.is_empty()).then_some(Drawing::Log { lines }))
    }

    fn wants(&self, row: &Row) -> bool {
        let start = Timestamp::from_millis(row.start.as_millisecond());
        self.has(row.line, Some(start))
    }

    fn has(&self, line: u64, at: Option<Timestamp>) -> bool {
        (self.lines.is_empty() || is_within(line, &self.lines))
            && self.window.is_none_or(|window| {
                at.is_some_and(|at| (window.start()..=window.end()).contains(&at))
            })
    }

    fn draw(&self, picked: Vec<Picked>) -> Result<Drawing> {
        if self.kind == DrawingKind::Log {
            let lines = picked.into_iter().map(|one| {
                let words: Vec<String> = one.values.into_iter().map(|(_, text)| text).collect();
                LogLine {
                    at: one.at,
                    words: words.join(" "),
                    red: is_within(one.line, &self.highlight),
                }
            });
            return Ok(Drawing::Log {
                lines: lines.collect(),
            });
        }
        // Each column of one line.
        let mut picked = picked.into_iter();
        let (Some(one), None) = (picked.next(), picked.next()) else {
            return Err(ServiceError::NoDrawing(Sentence::new(
                "Values show one line of a JTL. Point at a single one.",
            )));
        };
        let rows = one.values.into_iter().map(|(column, value)| Value {
            name: column.name().to_owned(),
            value,
            red: is_within(one.line, &self.highlight),
        });
        Ok(Drawing::Values {
            rows: rows.collect(),
        })
    }
}

/// Nothing when the row leaves it empty.
fn value_of(row: &Row, column: Column) -> Option<String> {
    let text = |text: Option<&str>| text.filter(|text| !text.is_empty()).map(str::to_owned);
    let length = |length: Option<jiff::SignedDuration>| length.map(|it| it.as_millis().to_string());
    match column {
        Column::Time => Some(time_text(Timestamp::from_millis(
            row.start.as_millisecond(),
        ))),
        Column::Elapsed => length(Some(row.elapsed)),
        Column::Label => text(Some(row.label)),
        Column::Success => Some(row.success.to_string()),
        Column::Thread => text(row.thread),
        Column::Code => text(row.code),
        Column::Message => text(row.message),
        // It isn't kept.
        Column::DataType => None,
        Column::Failure => text(row.failure),
        Column::Bytes => row.bytes.map(|it| it.to_string()),
        Column::SentBytes => row.sent_bytes.map(|it| it.to_string()),
        Column::GroupThreads => row.group_threads.map(|it| it.to_string()),
        Column::AllThreads => row.all_threads.map(|it| it.to_string()),
        Column::Url => text(row.url),
        Column::Latency => length(row.latency),
        Column::Idle => length(row.idle),
        Column::Connect => length(row.connect),
    }
}

/// Also stops the thread when the question itself is dropped.
pub(crate) struct SetWhenDropped(Arc<AtomicBool>);

impl SetWhenDropped {
    pub(crate) fn new(input: &Remote) -> Self {
        Self(Arc::clone(&input.gone))
    }
}

impl Drop for SetWhenDropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// A file in S3, read piece by piece from a thread that may wait.
pub(crate) struct Remote {
    objects: Arc<dyn Objects>,
    key: String,
    size: u64,
    at: u64,
    piece: Bytes,
    piece_at: u64,
    server: Handle,
    /// Nobody waits for it any more.
    gone: Arc<AtomicBool>,
    /// S3 didn't give a piece, which isn't the fault of the file.
    broken: Arc<AtomicBool>,
    /// The rows that are wanted are read.
    enough: Arc<AtomicBool>,
}

impl Remote {
    /// Inside the async threads.
    pub(crate) fn new(objects: &Arc<dyn Objects>, file: &FileRow) -> Self {
        Self {
            objects: Arc::clone(objects),
            key: file.object_key.clone(),
            size: file.size,
            at: 0,
            piece: Bytes::new(),
            piece_at: 0,
            server: Handle::current(),
            gone: Arc::new(AtomicBool::new(false)),
            broken: Arc::new(AtomicBool::new(false)),
            enough: Arc::new(AtomicBool::new(false)),
        }
    }

    pub(crate) fn broken(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.broken)
    }
}

impl Read for Remote {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.gone.load(Ordering::Relaxed) || self.enough.load(Ordering::Relaxed) {
            return Err(io::Error::other("stopped"));
        }
        if self.at >= self.size {
            return Ok(0);
        }
        let end = self.piece_at + self.piece.len() as u64;
        if !(self.piece_at..end).contains(&self.at) {
            let range = self.at..self.size.min(self.at + PIECE);
            let length = range.end - range.start;
            let piece = self.server.block_on(self.objects.read(&self.key, range));
            let piece = piece.ok().filter(|piece| piece.len() as u64 == length);
            let Some(piece) = piece else {
                self.broken.store(true, Ordering::Relaxed);
                return Err(io::Error::other("a piece can't be read"));
            };
            (self.piece, self.piece_at) = (piece, self.at);
        }
        let from = usize::try_from(self.at - self.piece_at).map_err(io::Error::other)?;
        let left = &self.piece[from..];
        let length = left.len().min(buffer.len());
        buffer[..length].copy_from_slice(&left[..length]);
        self.at += length as u64;
        Ok(length)
    }
}

impl Seek for Remote {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let to = match position {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.size.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = to.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}
