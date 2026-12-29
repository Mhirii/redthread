//! JMeter results, as CSV or XML, read as a stream.

use std::fmt;
use std::io::{Read, Seek};

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use crate::Error;
use crate::input::{Compression, Encoding, Limits, open};

pub(crate) mod columns;
pub(crate) mod csv;
pub(crate) mod nested;
pub(crate) mod time;
mod xml;

pub use time::{DateOrder, TimeFormat};

/// How to read what the file itself doesn't say.
#[derive(Debug, Clone)]
pub struct Settings {
    /// For times written without one. `None` reads them as UTC and says so.
    pub zone: Option<TimeZone>,
    /// For dates like 03/04/2026.
    pub date_order: Option<DateOrder>,
    pub stamp: Stamp,
    /// Continue when more than 1% of the lines are broken.
    pub accept_broken: bool,
    pub limits: Limits,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            zone: None,
            date_order: None,
            stamp: Stamp::Start,
            accept_broken: false,
            limits: Limits::JTL,
        }
    }
}

/// What `timeStamp` holds, from JMeter's `sampleresult.timestamp.start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stamp {
    Start,
    End,
}

/// One sample. Results nested in a request, such as redirects, are only counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<'a> {
    pub line: u64,
    pub kind: RowKind,
    pub start: Timestamp,
    pub elapsed: SignedDuration,
    pub label: &'a str,
    pub success: bool,
    pub thread: Option<&'a str>,
    pub code: Option<&'a str>,
    pub message: Option<&'a str>,
    pub failure: Option<&'a str>,
    pub url: Option<&'a str>,
    pub bytes: Option<u64>,
    pub sent_bytes: Option<u64>,
    pub group_threads: Option<u32>,
    pub all_threads: Option<u32>,
    pub latency: Option<SignedDuration>,
    pub connect: Option<SignedDuration>,
    pub idle: Option<SignedDuration>,
    /// What the tester saved with it by `sample_variables`, from the first such column of a CSV.
    pub recorded: Option<Recorded<'a>>,
}

/// A value of a column that JMeter doesn't write by itself. It is never empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recorded<'a> {
    pub column: &'a str,
    pub value: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Request,
    /// A transaction controller's total. Never count it together with its requests.
    Transaction,
    /// The row doesn't say. The script does.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Column {
    Time,
    Elapsed,
    Label,
    Success,
    Thread,
    Code,
    Message,
    DataType,
    Failure,
    Bytes,
    SentBytes,
    GroupThreads,
    AllThreads,
    Url,
    Latency,
    Idle,
    Connect,
}

impl Column {
    /// JMeter's default order.
    pub const ALL: [Self; 17] = [
        Self::Time,
        Self::Elapsed,
        Self::Label,
        Self::Code,
        Self::Message,
        Self::Thread,
        Self::DataType,
        Self::Success,
        Self::Failure,
        Self::Bytes,
        Self::SentBytes,
        Self::GroupThreads,
        Self::AllThreads,
        Self::Url,
        Self::Latency,
        Self::Idle,
        Self::Connect,
    ];

    pub fn required(self) -> bool {
        matches!(
            self,
            Self::Time | Self::Elapsed | Self::Label | Self::Success
        )
    }

    /// The name in a CSV header.
    pub fn name(self) -> &'static str {
        match self {
            Self::Time => "timeStamp",
            Self::Elapsed => "elapsed",
            Self::Label => "label",
            Self::Success => "success",
            Self::Thread => "threadName",
            Self::Code => "responseCode",
            Self::Message => "responseMessage",
            Self::DataType => "dataType",
            Self::Failure => "failureMessage",
            Self::Bytes => "bytes",
            Self::SentBytes => "sentBytes",
            Self::GroupThreads => "grpThreads",
            Self::AllThreads => "allThreads",
            Self::Url => "URL",
            Self::Latency => "Latency",
            Self::Idle => "IdleTime",
            Self::Connect => "Connect",
        }
    }

    /// The JMeter setting that saves this column.
    pub fn setting(self) -> &'static str {
        match self {
            Self::Time => {
                "jmeter.save.saveservice.timestamp_format=ms and jmeter.save.saveservice.time"
            }
            Self::Elapsed => "jmeter.save.saveservice.time",
            Self::Label => "jmeter.save.saveservice.label",
            Self::Success => "jmeter.save.saveservice.successful",
            Self::Thread => "jmeter.save.saveservice.thread_name",
            Self::Code => "jmeter.save.saveservice.response_code",
            Self::Message => "jmeter.save.saveservice.response_message",
            Self::DataType => "jmeter.save.saveservice.data_type",
            Self::Failure => "jmeter.save.saveservice.assertion_results_failure_message",
            Self::Bytes => "jmeter.save.saveservice.bytes",
            Self::SentBytes => "jmeter.save.saveservice.sent_bytes",
            Self::GroupThreads | Self::AllThreads => "jmeter.save.saveservice.thread_counts",
            Self::Url => "jmeter.save.saveservice.url",
            Self::Latency => "jmeter.save.saveservice.latency",
            Self::Idle => "jmeter.save.saveservice.idle_time",
            Self::Connect => "jmeter.save.saveservice.connect_time",
        }
    }

    /// What can't be done without this column. `None` when the file can't be read at all.
    pub fn turns_off(self) -> Option<&'static str> {
        Some(match self {
            Self::Time | Self::Elapsed | Self::Label | Self::Success => return None,
            Self::Thread => {
                "telling thread groups apart, and following a user from one request to the next"
            }
            Self::Code => "telling kinds of errors apart",
            Self::Message | Self::DataType => {
                "telling a transaction from a request when the names don't"
            }
            Self::Failure => "saying which assertion failed",
            Self::Bytes => "received data",
            Self::SentBytes => "sent data",
            Self::GroupThreads => "active threads per thread group",
            Self::AllThreads => "the load curve",
            Self::Url => "showing the address of a request",
            Self::Latency => "time to the first byte",
            Self::Idle => "pauses inside a transaction",
            Self::Connect => "connection time",
        })
    }
}

impl fmt::Display for Column {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What was read. `rows + nested + broken` is every sample in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub rows: u64,
    /// Redirects and embedded resources, which JMeter writes next to their request.
    pub nested: u64,
    pub broken: u64,
    /// Where the first broken lines are, at most [`FIRST_BROKEN`].
    pub broken_lines: Vec<u64>,
    /// The file ends in the middle of a line. It counts as broken, but not towards the 1%.
    pub cut_off: bool,
    /// Optional columns the file doesn't have.
    pub missing: Vec<Column>,
    pub compression: Compression,
    pub encoding: Encoding,
    pub layout: Layout,
    pub time: TimeFormat,
    /// The times have no timezone and none was given, so they were read as UTC.
    pub zone_guessed: bool,
}

pub const FIRST_BROKEN: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Csv { delimiter: char, header: bool },
    Xml,
}

/// Gives every sample to `each`, in file order. When this returns an error, forget the rows
/// already given.
pub fn read<R: Read + Seek>(
    input: R,
    settings: &Settings,
    each: impl FnMut(&Row),
) -> Result<Summary, Error> {
    open(input, &settings.limits, |text| {
        if text.xml {
            xml::read(text, settings, each)
        } else {
            csv::read(text, settings, each)
        }
    })
}
