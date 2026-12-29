//! How a file should be read, and what reading it gave. Kept in Postgres, and sent as it is to the
//! front end, which writes the sentences.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{FileId, Timestamp, UnknownFileWord};

/// What the file itself doesn't say.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ReadSettings {
    /// A name such as `Europe/Zurich`, for times written without one. When unset, they are read as
    /// UTC and marked as guessed.
    pub timezone: Option<String>,
    /// For dates like 03/04/2026.
    pub date_order: Option<DateOrder>,
    pub row_time: RowTime,
    /// Continue when more than 1% of the lines are broken.
    pub accept_broken: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DateOrder {
    YearFirst,
    DayFirst,
    MonthFirst,
}

/// Whether the time of a request is when it started or when it ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum RowTime {
    #[default]
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadingState {
    Waiting,
    Reading,
    Read,
    /// The file is the problem.
    Refused,
    /// We are the problem.
    Failed,
}

impl ReadingState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Reading => "reading",
            Self::Read => "read",
            Self::Refused => "refused",
            Self::Failed => "failed",
        }
    }
}

impl FromStr for ReadingState {
    type Err = UnknownFileWord;

    fn from_str(text: &str) -> Result<Self, UnknownFileWord> {
        [
            Self::Waiting,
            Self::Reading,
            Self::Read,
            Self::Refused,
            Self::Failed,
        ]
        .into_iter()
        .find(|state| state.as_str() == text)
        .ok_or(UnknownFileWord)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ReadOutcome {
    Jtl(JtlReport),
    Jmx(JmxReport),
    Log(LogReport),
    Metrics(MetricsReport),
    Refused(Refusal),
}

/// `rows + nested + broken` is every sample in the file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct JtlReport {
    pub rows: u64,
    /// Redirects and embedded resources, which JMeter writes next to their request.
    pub nested: u64,
    pub broken: u64,
    /// Where the first broken lines are.
    pub broken_lines: Vec<u64>,
    /// The file ends in the middle of a line.
    pub cut_off: bool,
    /// Optional columns the file doesn't have.
    pub missing: Vec<MissingColumn>,
    pub layout: Layout,
    pub packing: Packing,
    /// Such as `UTF-8`.
    pub encoding: String,
    pub time: TimeFormat,
    /// The times have no timezone and none was given, so they were read as UTC.
    pub zone_guessed: bool,
    /// When the first request started and the last one ended.
    pub first: Option<Timestamp>,
    pub last: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct JmxReport {
    /// All elements of the script, those inside others included.
    pub elements: u64,
}

/// What JMeter wrote about itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LogReport {
    /// What was written, with a time. One can have several lines.
    pub entries: u64,
    /// The first one that happened comes first.
    pub problems: Vec<LoadProblem>,
    /// The most frequent warnings and errors. Those that only differ in their numbers are one.
    pub messages: Vec<LogMessage>,
    /// How many more warnings and errors there are.
    pub others: u64,
    /// The times never have a timezone, and none was given, so they were read as UTC.
    pub zone_guessed: bool,
    pub first: Timestamp,
    pub last: Timestamp,
}

/// Something that went wrong with the machine that made the load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LoadProblem {
    #[serde(rename = "problem")]
    pub kind: LoadProblemKind,
    pub count: u64,
    pub first: Timestamp,
    pub last: Timestamp,
    /// Where the first one is.
    pub line: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum LoadProblemKind {
    OutOfMemory,
    /// No free network ports or open files are left.
    OutOfPorts,
    LostRemote,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LogMessage {
    /// An error, and not only a warning.
    pub is_error: bool,
    /// The first one, without credentials.
    pub text: String,
    pub count: u64,
    pub first: Timestamp,
    pub last: Timestamp,
    pub line: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct MetricsReport {
    /// The names of its curves. Each comes once.
    pub columns: Vec<String>,
    pub rows: u64,
    pub broken: u64,
    /// Its times are written without a timezone, whether the settings give one or not.
    pub without_zone: bool,
    pub first: Option<Timestamp>,
    pub last: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct MissingColumn {
    /// Its name in a CSV header.
    pub column: String,
    /// The JMeter setting that saves it.
    pub setting: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Layout {
    Csv { delimiter: char, header: bool },
    Xml,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Packing {
    None,
    Gzip,
    Zip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum TimeFormat {
    Milliseconds,
    YearFirst,
    DayFirst,
    MonthFirst,
}

/// Why a file can't be used, and where. It never quotes the file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Refusal {
    Empty,
    NotText,
    DamagedArchive,
    ArchiveFiles {
        files: u64,
    },
    ArchiveKind,
    TooLarge {
        limit: u64,
    },
    Doctype {
        line: u64,
    },
    TooDeep {
        line: u64,
        limit: u64,
    },
    TooManyElements {
        limit: u64,
    },
    ValueTooLong {
        line: u64,
        limit: u64,
    },
    BrokenXml {
        line: u64,
    },
    NotAJmx {
        line: u64,
    },
    NotAJtl {
        line: u64,
    },
    NotALog,
    MissingColumn {
        line: u64,
        column: String,
        setting: String,
    },
    UnknownTime {
        line: u64,
    },
    AmbiguousDate {
        line: u64,
    },
    Averages {
        line: u64,
    },
    TooManyBroken {
        broken: u64,
        total: u64,
        first: u64,
    },
    /// Metrics need a column of times,
    NoTimes,
    /// and one of numbers.
    NoNumbers,
    /// One curve for each of them would be too many.
    TooManySeries {
        limit: u64,
    },
    /// Named as metrics, but it holds the results of JMeter.
    JmeterResults,
    /// The run has this file already, so every request would count twice.
    Duplicate {
        of: FileId,
    },
}

impl Refusal {
    /// For metrics and logs.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::NotText => "not_text",
            Self::DamagedArchive => "damaged_archive",
            Self::ArchiveFiles { .. } => "archive_files",
            Self::ArchiveKind => "archive_kind",
            Self::TooLarge { .. } => "too_large",
            Self::Doctype { .. } => "doctype",
            Self::TooDeep { .. } => "too_deep",
            Self::TooManyElements { .. } => "too_many_elements",
            Self::ValueTooLong { .. } => "value_too_long",
            Self::BrokenXml { .. } => "broken_xml",
            Self::NotAJmx { .. } => "not_a_jmx",
            Self::NotAJtl { .. } => "not_a_jtl",
            Self::NotALog => "not_a_log",
            Self::MissingColumn { .. } => "missing_column",
            Self::UnknownTime { .. } => "unknown_time",
            Self::AmbiguousDate { .. } => "ambiguous_date",
            Self::Averages { .. } => "averages",
            Self::TooManyBroken { .. } => "too_many_broken",
            Self::NoTimes => "no_times",
            Self::NoNumbers => "no_numbers",
            Self::TooManySeries { .. } => "too_many_series",
            Self::JmeterResults => "jmeter_results",
            Self::Duplicate { .. } => "duplicate",
        }
    }
}
