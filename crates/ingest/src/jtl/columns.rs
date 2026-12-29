//! Works out from the first lines of a CSV how it is written and what each column holds.

use super::csv::{Fields, Line, Split, decode, split, still_open};
use super::time::{Formats, is_time};
use super::{Column, Settings, TimeFormat};
use crate::Error;
use crate::jmx::is_secret_name;

/// In order of preference when two split a file equally well.
pub(crate) const DELIMITERS: [u8; 8] = *b",;\t|:^~#";

pub(super) struct Columns {
    pub(super) delimiter: u8,
    pub(super) header: bool,
    /// Fields in a row.
    pub(super) width: usize,
    /// Position of each column, by `Column as usize`.
    at: [Option<usize>; 17],
    /// Position of `SampleCount`, which only a header can tell us.
    pub(super) sample_count: Option<usize>,
    /// The first column that JMeter doesn't write by itself, and its name. Only a header can tell us.
    pub(super) recorded: Option<(usize, String)>,
    /// The times are written without a fraction of a second.
    pub(super) whole_seconds: bool,
}

impl Columns {
    pub(super) fn position(&self, column: Column) -> Option<usize> {
        self.at[column as usize]
    }

    fn set(&mut self, column: Column, position: usize) {
        self.at[column as usize] = Some(position);
    }

    pub(super) fn missing(&self) -> Vec<Column> {
        Column::ALL
            .into_iter()
            .filter(|column| !column.required() && self.position(*column).is_none())
            .collect()
    }
}

/// What JMeter can write besides [`Column::ALL`], also when it adds up samples.
const OTHERS: [&str; 5] = [
    "SampleCount",
    "ErrorCount",
    "Filename",
    "Encoding",
    "Hostname",
];

/// A credential isn't kept, so the next column counts instead.
fn is_recorded(name: &str) -> bool {
    !name.is_empty()
        && known(name).is_none()
        && !OTHERS.iter().any(|one| one.eq_ignore_ascii_case(name))
        && !is_secret_name(name)
}

/// A sampled row and the line it starts on.
struct Record {
    line: u64,
    fields: Vec<String>,
}

/// The sampled lines as rows, joining those a quoted field spreads over several.
fn records(lines: &[Line], delimiter: u8) -> Vec<Record> {
    let mut records = Vec::new();
    let mut scratch = String::new();
    let mut fields = Fields::default();
    let mut index = 0;
    while let Some(first) = lines.get(index) {
        index += 1;
        if first.bytes.is_empty() {
            continue;
        }
        let mut text = decode(&first.bytes, &mut scratch).to_owned();
        if split(&text, delimiter, &mut fields) == Split::Open {
            let mut ending = first.ending;
            let mut next = index;
            let mut joined = text.clone();
            while let Some(line) = lines.get(next) {
                next += 1;
                let part = decode(&line.bytes, &mut scratch);
                joined.push_str(ending.text());
                joined.push_str(part);
                ending = line.ending;
                if !still_open(part, delimiter) {
                    text = joined;
                    index = next;
                    break;
                }
            }
            split(&text, delimiter, &mut fields);
        }
        records.push(Record {
            line: first.number,
            fields: (0..fields.len())
                .map(|i| fields.get(i).to_owned())
                .collect(),
        });
    }
    records
}

pub(crate) fn known(name: &str) -> Option<Column> {
    let name = name.trim().trim_matches('"').trim();
    Column::ALL
        .into_iter()
        .find(|column| column.name().eq_ignore_ascii_case(name))
}

/// Finds the delimiter, header, columns and time format.
pub(super) fn detect(lines: &[Line], settings: &Settings) -> Result<(Columns, TimeFormat), Error> {
    let (mut columns, records) = match header(lines) {
        Some(found) => found,
        None => headerless(lines)?,
    };
    if let Some(column) = Column::ALL
        .into_iter()
        .find(|&column| column.required() && columns.position(column).is_none())
    {
        let line = records.first().map_or(1, |r| r.line);
        return Err(Error::MissingColumn { line, column });
    }
    let data = &records[usize::from(columns.header)..];
    let data = data.iter().filter(|r| r.fields.len() == columns.width);
    let mut formats = Formats::default();
    let mut first = None;
    if let Some(time) = columns.position(Column::Time) {
        for record in data {
            first.get_or_insert(record.line);
            formats.add(&record.fields[time], record.line);
        }
    }
    let format = match (formats.decide(settings)?, first) {
        (Some(format), _) => format,
        (None, Some(line)) => return Err(Error::UnknownTime { line }),
        (None, None) => TimeFormat::Milliseconds,
    };
    columns.whole_seconds = formats.whole_seconds();
    columns.width = columns.width.max(1);
    Ok((columns, format))
}

/// A first line naming at least two known columns.
fn header(lines: &[Line]) -> Option<(Columns, Vec<Record>)> {
    let first = lines.iter().position(|line| !line.bytes.is_empty())?;
    let mut scratch = String::new();
    let text = decode(&lines[first].bytes, &mut scratch).to_owned();
    let mut fields = Fields::default();
    let mut best = (1, 0);
    for delimiter in DELIMITERS {
        split(&text, delimiter, &mut fields);
        let names = (0..fields.len())
            .filter(|&i| known(fields.get(i)).is_some())
            .count();
        if names > best.0 {
            best = (names, delimiter);
        }
    }
    let delimiter = best.1;
    if delimiter == 0 {
        return None;
    }
    let records = records(lines, delimiter);
    let names = &records.first()?.fields;
    let mut columns = Columns {
        delimiter,
        header: true,
        width: names.len(),
        at: [None; 17],
        sample_count: names
            .iter()
            .position(|name| name.trim().eq_ignore_ascii_case("SampleCount")),
        recorded: (names.iter().map(|name| name.trim()).enumerate())
            .find(|(_, name)| is_recorded(name))
            .map(|(position, name)| (position, name.to_owned())),
        whole_seconds: false,
    };
    for (position, name) in names.iter().enumerate() {
        if let Some(column) = known(name)
            && columns.position(column).is_none()
        {
            columns.set(column, position);
        }
    }
    Some((columns, records))
}

fn whole(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn boolean(text: &str) -> bool {
    text.eq_ignore_ascii_case("true") || text.eq_ignore_ascii_case("false")
}

fn address(text: &str) -> bool {
    text == "null" || text.contains("://")
}

fn thread(text: &str) -> bool {
    text.rsplit_once(' ')
        .and_then(|(_, numbers)| numbers.split_once('-'))
        .is_some_and(|(group, number)| whole(group) && whole(number))
}

/// Picks the delimiter that splits the most lines into the same number of fields, among lines
/// that look like results.
fn headerless(lines: &[Line]) -> Result<(Columns, Vec<Record>), Error> {
    let looks_right = |r: &Record| {
        r.fields
            .windows(2)
            .any(|pair| is_time(&pair[0]) && whole(&pair[1]))
    };
    let mut best: Option<(usize, usize, u8, Vec<Record>)> = None;
    let mut narrow = None;
    for delimiter in DELIMITERS {
        let records = records(lines, delimiter);
        let mut widths = std::collections::BTreeMap::new();
        for record in records.iter().filter(|r| looks_right(r)) {
            narrow.get_or_insert(record.line);
            if record.fields.len() >= 4 {
                *widths.entry(record.fields.len()).or_insert(0) += 1;
            }
        }
        let Some((width, count)) = widths.into_iter().max_by_key(|&(_, count)| count) else {
            continue;
        };
        if best.as_ref().is_none_or(|best| count > best.0) {
            best = Some((count, width, delimiter, records));
        }
    }
    let Some((_, width, delimiter, records)) = best else {
        return Err(match narrow {
            Some(line) => Error::MissingColumn {
                line,
                column: Column::Label,
            },
            None => Error::NotAJtl { line: 1 },
        });
    };
    let columns = by_content(&records, width, delimiter)?;
    Ok((columns, records))
}

/// The sampled rows of the usual width, by column.
struct Sample<'a> {
    rows: Vec<&'a Record>,
}

impl Sample<'_> {
    /// Whether the column holds such values, leaving room for the odd broken line.
    fn holds(&self, column: usize, is: impl Fn(&str) -> bool) -> bool {
        let total = self.rows.len();
        let failed = self.rows.iter().filter(|r| !is(&r.fields[column])).count();
        failed == 0 || failed * 10 <= total || (failed == 1 && total >= 3)
    }

    fn has(&self, column: usize, is: impl Fn(&str) -> bool) -> bool {
        self.rows.iter().any(|r| is(&r.fields[column]))
    }

    /// Only such values or empty ones, and at least one of them.
    fn mostly(&self, column: usize, is: impl Fn(&str) -> bool) -> bool {
        self.has(column, &is) && self.holds(column, |v| v.is_empty() || is(v))
    }

    fn numbers(&self, column: usize) -> bool {
        self.mostly(column, whole)
    }
}

fn by_content(records: &[Record], width: usize, delimiter: u8) -> Result<Columns, Error> {
    let sample = Sample {
        rows: records.iter().filter(|r| r.fields.len() == width).collect(),
    };
    let line = sample.rows.first().map_or(1, |r| r.line);
    let missing = |column| Error::MissingColumn { line, column };
    let mut columns = Columns {
        delimiter,
        header: false,
        width,
        at: [None; 17],
        sample_count: None,
        recorded: None,
        whole_seconds: false,
    };

    if width == Column::ALL.len() && default_order(&sample) {
        for (position, column) in Column::ALL.into_iter().enumerate() {
            columns.set(column, position);
        }
        return Ok(columns);
    }

    let time = (0..width)
        .find(|&c| sample.holds(c, is_time))
        .ok_or_else(|| missing(Column::Time))?;
    let elapsed = time + 1;
    if elapsed >= width || !sample.holds(elapsed, whole) {
        return Err(missing(Column::Elapsed));
    }
    let label = elapsed + 1;
    if label >= width {
        return Err(missing(Column::Label));
    }
    let success = (label + 1..width)
        .find(|&c| sample.holds(c, boolean))
        .ok_or_else(|| missing(Column::Success))?;
    columns.set(Column::Time, time);
    columns.set(Column::Elapsed, elapsed);
    columns.set(Column::Label, label);
    columns.set(Column::Success, success);

    let found_thread = (label + 1..width).find(|&c| c != success && sample.mostly(c, thread));
    if let Some(at) = found_thread {
        columns.set(Column::Thread, at);
    }

    let code = label + 1;
    let is_code = |v: &str| (v.len() == 3 && whole(v)) || v.starts_with("Non HTTP response code");
    let mut after = label;
    if code < success && Some(code) != found_thread && sample.mostly(code, is_code) {
        columns.set(Column::Code, code);
        after = code;
        let message = code + 1;
        let data_type = |v: &str| v == "text" || v == "bin";
        let fits = match found_thread {
            Some(thread) => message < thread,
            None => message < success && !sample.mostly(message, data_type),
        };
        if fits {
            columns.set(Column::Message, message);
            after = message;
        }
    }

    let start = found_thread.unwrap_or(after);
    let data_type = (start + 1..success)
        .find(|&c| sample.holds(c, |v| v.is_empty() || v == "text" || v == "bin"));
    if let Some(at) = data_type {
        columns.set(Column::DataType, at);
    }

    let url = (success + 1..width)
        .find(|&c| sample.has(c, address) && sample.holds(c, address))
        // Some requests have none. A failure message can hold an address, but among other words.
        .or_else(|| {
            let only_address = |v: &str| v.contains("://") && !v.contains(' ');
            (success + 1..width).find(|&c| {
                sample.has(c, only_address)
                    && sample.holds(c, |v| v.is_empty() || v == "null" || only_address(v))
            })
        });
    if let Some(at) = url {
        columns.set(Column::Url, at);
    }

    let mut numbers = success + 1;
    if numbers < width && Some(numbers) != url && !sample.numbers(numbers) {
        columns.set(Column::Failure, numbers);
        numbers += 1;
    }
    let run = |from: usize| (from..width).take_while(|&c| sample.numbers(c)).count();
    if let Some(url) = url {
        use Column::{AllThreads, Bytes, Connect, GroupThreads, Idle, Latency, SentBytes};
        if numbers + 4 == url && run(numbers) == 4 {
            for (i, column) in [Bytes, SentBytes, GroupThreads, AllThreads]
                .into_iter()
                .enumerate()
            {
                columns.set(column, numbers + i);
            }
        }
        // Only when they end the row: other columns may come between them.
        if url + 4 == width && run(url + 1) == 3 {
            for (i, column) in [Latency, Idle, Connect].into_iter().enumerate() {
                columns.set(column, url + 1 + i);
            }
        }
    }
    Ok(columns)
}

/// Whether 17 columns hold what JMeter's default order puts there.
fn default_order(sample: &Sample) -> bool {
    let number = |v: &str| v.is_empty() || whole(v);
    sample.holds(0, is_time)
        && sample.holds(1, whole)
        && sample.holds(7, boolean)
        && [9, 10, 11, 12, 14, 15, 16]
            .into_iter()
            .all(|c| sample.holds(c, number))
        && sample.holds(13, |v| v.is_empty() || address(v))
}
