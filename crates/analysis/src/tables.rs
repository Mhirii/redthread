//! The columns of the Parquet files, and writing them in parts, so that memory doesn't grow with
//! the results.

use std::io::Write;
use std::rc::Rc;
use std::sync::Arc;

use datafusion::arrow::array::{
    ArrayBuilder, ArrayRef, BooleanBuilder, DurationMillisecondBuilder, ListBuilder, StringBuilder,
    TimestampMillisecondBuilder, UInt32Builder, UInt64Builder,
};
use datafusion::arrow::error::ArrowError;
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::parquet::file::properties::WriterProperties;
use jiff::{SignedDuration, Timestamp};
use redthread_core::ElementId;
use redthread_ingest::jtl::RowKind;
use redthread_script::{Match, Need};

use crate::Error;

/// Rows that are collected before they are handed to the writer.
const TOGETHER: usize = 8_192;
/// Rows that the writer keeps in memory before they go out.
const GROUP: usize = 128 * 1_024;

pub(crate) trait Columns: Default {
    fn len(&self) -> usize;
    /// Everything collected so far, and starts again.
    fn take(&mut self) -> Result<RecordBatch, ArrowError>;
}

pub(crate) struct Table<W: Write + Send, C> {
    writer: ArrowWriter<W>,
    columns: C,
}

impl<W: Write + Send, C: Columns> Table<W, C> {
    pub(crate) fn new(out: W) -> Result<Self, Error> {
        let schema = C::default().take()?.schema();
        let properties = WriterProperties::builder().set_max_row_group_row_count(Some(GROUP));
        Ok(Self {
            writer: ArrowWriter::try_new(out, schema, Some(properties.build()))?,
            columns: C::default(),
        })
    }

    pub(crate) fn add(&mut self, add: impl FnOnce(&mut C)) -> Result<(), Error> {
        add(&mut self.columns);
        if self.columns.len() >= TOGETHER {
            self.writer.write(&self.columns.take()?)?;
        }
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<W, Error> {
        self.writer.write(&self.columns.take()?)?;
        Ok(self.writer.into_inner()?)
    }
}

/// One row of the results, kept until the matcher knows where it came from.
pub(crate) struct Held {
    pub line: u64,
    pub kind: RowKind,
    pub start: Timestamp,
    pub elapsed: SignedDuration,
    pub pauses: Option<SignedDuration>,
    pub label: Rc<str>,
    pub code: Option<Rc<str>>,
    /// Only of a failure.
    pub message: Option<Rc<str>>,
    pub success: bool,
    pub thread: Option<Rc<str>>,
    pub injector: Option<Rc<str>>,
    pub all_threads: Option<u32>,
    pub group_threads: Option<u32>,
    pub bytes: Option<u64>,
    pub latency: Option<SignedDuration>,
    pub connect: Option<SignedDuration>,
    /// The column and the value.
    pub recorded: Option<(Rc<str>, Rc<str>)>,
}

/// Every row of the results.
#[derive(Default)]
pub(crate) struct Rows {
    file: UInt32Builder,
    row: UInt64Builder,
    line: UInt64Builder,
    kind: StringBuilder,
    start: TimestampMillisecondBuilder,
    elapsed: DurationMillisecondBuilder,
    pauses: DurationMillisecondBuilder,
    element: StringBuilder,
    found: StringBuilder,
    label: StringBuilder,
    code: StringBuilder,
    message: StringBuilder,
    success: BooleanBuilder,
    thread: StringBuilder,
    injector: StringBuilder,
    all_threads: UInt32Builder,
    group_threads: UInt32Builder,
    bytes: UInt64Builder,
    latency: DurationMillisecondBuilder,
    connect: DurationMillisecondBuilder,
    recorded_as: StringBuilder,
    recorded: StringBuilder,
}

impl Rows {
    pub(crate) fn add(&mut self, file: u32, row: u64, held: &Held, answer: Match) {
        let (found, element) = match answer {
            Match::Matched(element) => ("matched", Some(element)),
            Match::Guessed(element) => ("guessed", Some(element)),
            Match::Unmatched(_) => ("unmatched", None),
        };
        self.file.append_value(file);
        self.row.append_value(row);
        self.line.append_value(held.line);
        self.kind.append_value(match held.kind {
            RowKind::Request => "request",
            RowKind::Transaction => "transaction",
            RowKind::Unknown => "unknown",
        });
        self.start.append_value(held.start.as_millisecond());
        self.elapsed.append_value(millis(held.elapsed));
        self.pauses.append_option(held.pauses.map(millis));
        self.element
            .append_option(element.map(|element| element.to_string()));
        self.found.append_value(found);
        self.label.append_value(&held.label);
        self.code.append_option(held.code.as_deref());
        self.message.append_option(held.message.as_deref());
        self.success.append_value(held.success);
        self.thread.append_option(held.thread.as_deref());
        self.injector.append_option(held.injector.as_deref());
        self.all_threads.append_option(held.all_threads);
        self.group_threads.append_option(held.group_threads);
        self.bytes.append_option(held.bytes);
        self.latency.append_option(held.latency.map(millis));
        self.connect.append_option(held.connect.map(millis));
        let recorded = held.recorded.as_ref();
        self.recorded_as
            .append_option(recorded.map(|(column, _)| &**column));
        self.recorded
            .append_option(recorded.map(|(_, value)| &**value));
    }
}

impl Columns for Rows {
    fn len(&self) -> usize {
        self.success.len()
    }

    fn take(&mut self) -> Result<RecordBatch, ArrowError> {
        let columns: [(&str, ArrayRef, bool); 22] = [
            ("file", Arc::new(self.file.finish()), false),
            ("row", Arc::new(self.row.finish()), false),
            ("line", Arc::new(self.line.finish()), false),
            ("kind", Arc::new(self.kind.finish()), false),
            ("start", utc(&mut self.start), false),
            ("elapsed", Arc::new(self.elapsed.finish()), false),
            ("pauses", Arc::new(self.pauses.finish()), true),
            ("element", Arc::new(self.element.finish()), true),
            ("found", Arc::new(self.found.finish()), false),
            ("label", Arc::new(self.label.finish()), false),
            ("code", Arc::new(self.code.finish()), true),
            ("success", Arc::new(self.success.finish()), false),
            ("thread", Arc::new(self.thread.finish()), true),
            ("injector", Arc::new(self.injector.finish()), true),
            ("all_threads", Arc::new(self.all_threads.finish()), true),
            ("group_threads", Arc::new(self.group_threads.finish()), true),
            ("bytes", Arc::new(self.bytes.finish()), true),
            ("latency", Arc::new(self.latency.finish()), true),
            ("connect", Arc::new(self.connect.finish()), true),
            ("message", Arc::new(self.message.finish()), true),
            ("recorded_as", Arc::new(self.recorded_as.finish()), true),
            ("recorded", Arc::new(self.recorded.finish()), true),
        ];
        RecordBatch::try_from_iter_with_nullable(columns)
    }
}

/// What a row that has its place still needs, once it is written to [`Rows`].
pub(crate) struct Start {
    pub at: Timestamp,
    pub success: bool,
    pub thread: Rc<str>,
    pub code: Option<Rc<str>>,
}

/// The rows with an element and a thread that failed or had a value from a failed one, with those
/// failed ones.
#[derive(Default)]
pub(crate) struct Needs {
    file: UInt32Builder,
    row: UInt64Builder,
    start: TimestampMillisecondBuilder,
    success: BooleanBuilder,
    thread: StringBuilder,
    iteration: UInt64Builder,
    element: StringBuilder,
    /// Both lists of a row are equally long.
    failed_rows: ListBuilder<UInt64Builder>,
    dependencies: ListBuilder<StringBuilder>,
    code: StringBuilder,
}

impl Needs {
    pub(crate) fn add(
        &mut self,
        file: u32,
        row: u64,
        start: &Start,
        (element, iteration): (ElementId, u64),
        needs: &[Need],
    ) {
        self.file.append_value(file);
        self.row.append_value(row);
        self.start.append_value(start.at.as_millisecond());
        self.success.append_value(start.success);
        self.thread.append_value(&start.thread);
        self.iteration.append_value(iteration);
        self.element.append_value(element.to_string());
        for need in needs.iter().filter(|need| need.failed) {
            self.failed_rows.values().append_value(need.row);
            let dependency = need.dependency.to_string();
            self.dependencies.values().append_value(dependency);
        }
        self.failed_rows.append(true);
        self.dependencies.append(true);
        self.code.append_option(start.code.as_deref());
    }
}

impl Columns for Needs {
    fn len(&self) -> usize {
        self.success.len()
    }

    fn take(&mut self) -> Result<RecordBatch, ArrowError> {
        let columns: [(&str, ArrayRef, bool); 10] = [
            ("file", Arc::new(self.file.finish()), false),
            ("row", Arc::new(self.row.finish()), false),
            ("start", utc(&mut self.start), false),
            ("success", Arc::new(self.success.finish()), false),
            ("thread", Arc::new(self.thread.finish()), false),
            ("iteration", Arc::new(self.iteration.finish()), false),
            ("element", Arc::new(self.element.finish()), false),
            ("failed_rows", Arc::new(self.failed_rows.finish()), false),
            ("dependencies", Arc::new(self.dependencies.finish()), false),
            ("code", Arc::new(self.code.finish()), true),
        ];
        RecordBatch::try_from_iter_with_nullable(columns)
    }
}

fn utc(times: &mut TimestampMillisecondBuilder) -> ArrayRef {
    Arc::new(times.finish().with_timezone("UTC"))
}

fn millis(time: SignedDuration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}
