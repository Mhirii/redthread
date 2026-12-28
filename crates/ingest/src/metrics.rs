//! Metrics of a monitoring tool, as CSV: a column with times, and columns of numbers.

use std::collections::BTreeSet;
use std::io::{Read, Seek};

use jiff::Timestamp;

use crate::Error;
use crate::input::{Compression, Encoding, Text, open};
use crate::jtl::columns::{DELIMITERS, known};
use crate::jtl::csv::{Ending, Fields, Line, Source, Split, decode, split};
use crate::jtl::nested::Tally;
use crate::jtl::time::{Clock, Formats, is_time};
use crate::jtl::{Column, Settings, TimeFormat};

/// How many lines detection looks at.
const SAMPLE_LINES: usize = 200;

/// What was read. `rows + broken` is every line with something in it, except the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    /// The curves, in the order of the file: which of the values of a row, and its name. Each name
    /// comes once.
    pub columns: Vec<(usize, String)>,
    pub rows: u64,
    pub broken: u64,
    pub compression: Compression,
    pub encoding: Encoding,
    pub time: TimeFormat,
    /// The times are written without a timezone, whether one was given or not.
    pub without_zone: bool,
    pub first: Option<Timestamp>,
    pub last: Option<Timestamp>,
}

struct Shape {
    delimiter: u8,
    width: usize,
    time: usize,
    /// Position and name of each column that holds numbers, or nothing yet. A count of errors can
    /// stay empty until the first one.
    curves: Vec<(usize, String)>,
    header: bool,
}

/// Gives every row to `each`, in file order, with one value for each column that may be a
/// curve. The summary says which ones are. When this returns an error, forget the rows already
/// given.
pub fn read<R: Read + Seek>(
    input: R,
    settings: &Settings,
    each: impl FnMut(Timestamp, &[Option<f64>]),
) -> Result<Summary, Error> {
    open(input, &settings.limits, |text| parse(text, settings, each))
}

fn parse(
    text: Text,
    settings: &Settings,
    mut each: impl FnMut(Timestamp, &[Option<f64>]),
) -> Result<Summary, Error> {
    if text.xml {
        return Err(Error::NoTimes);
    }
    let mut source = Source::new(text.reader, settings.limits.value_bytes);
    let mut sample = Vec::new();
    while sample.len() < SAMPLE_LINES {
        let mut line = Line::default();
        if !source.next(&mut line)? {
            break;
        }
        if !line.bytes.is_empty() {
            sample.push(line);
        }
    }
    let shape = shape(&sample)?;
    let time = time_format(&sample, &shape, settings)?;
    source.put_back(sample);

    let mut clock = Clock::new(time, settings);
    let mut tally = Tally::default();
    let mut fields = Fields::default();
    let mut scratch = String::new();
    let mut values = Vec::with_capacity(shape.curves.len());
    let mut has_number = vec![false; shape.curves.len()];
    let mut header = shape.header;
    let (mut first, mut last) = (None, None);
    let mut line = Line::default();
    while source.next(&mut line)? {
        if line.bytes.is_empty() || std::mem::take(&mut header) {
            continue;
        }
        let done = split(
            decode(&line.bytes, &mut scratch),
            shape.delimiter,
            &mut fields,
        );
        let at = (done == Split::Done && fields.len() == shape.width)
            .then(|| clock.read(fields.get(shape.time).trim()))
            .flatten();
        let Some(moment) = at else {
            if line.ending == Ending::None {
                tally.cut_off(line.number);
            } else {
                tally.broken(line.number);
            }
            continue;
        };
        clock.guessed |= moment.without_zone;
        let at = moment.at;
        first = Some(first.map_or(at, |first: Timestamp| first.min(at)));
        last = Some(last.map_or(at, |last: Timestamp| last.max(at)));
        tally.rows += 1;
        values.clear();
        values.extend(
            shape
                .curves
                .iter()
                .map(|(place, _)| number(fields.get(*place), shape.delimiter)),
        );
        for (has, value) in has_number.iter_mut().zip(&values) {
            *has |= value.is_some();
        }
        each(at, &values);
    }
    tally.check(settings.accept_broken)?;
    let named = shape.curves.into_iter().enumerate();
    let columns: Vec<_> = named
        .filter(|(place, _)| has_number[*place])
        .map(|(place, (_, name))| (place, name))
        .collect();
    if columns.is_empty() {
        return Err(Error::NoNumbers);
    }
    Ok(Summary {
        columns,
        rows: tally.rows,
        broken: tally.broken,
        compression: text.compression,
        encoding: text.encoding,
        time,
        without_zone: clock.guessed,
        first,
        last,
    })
}

/// With a decimal comma too, where the comma doesn't separate the fields.
fn number(text: &str, delimiter: u8) -> Option<f64> {
    let text = text.trim();
    let number: f64 = if delimiter != b',' && text.contains(',') && !text.contains('.') {
        text.replacen(',', ".", 1).parse().ok()?
    } else {
        text.parse().ok()?
    };
    number.is_finite().then_some(number)
}

type Rows = Vec<Vec<String>>;

fn rows(lines: &[Line], delimiter: u8) -> Rows {
    let mut fields = Fields::default();
    let mut scratch = String::new();
    let each = lines.iter().map(|line| {
        split(decode(&line.bytes, &mut scratch), delimiter, &mut fields);
        (0..fields.len())
            .map(|place| fields.get(place).trim().to_owned())
            .collect()
    });
    each.collect()
}

/// The first column whose values are times, in most of the rows.
fn time_column(rows: &[Vec<String>], width: usize) -> Option<usize> {
    let rows: Vec<_> = rows.iter().filter(|row| row.len() == width).collect();
    (0..width).find(|&place| {
        let times = rows.iter().filter(|row| is_time(&row[place])).count();
        times > 0 && times * 2 >= rows.len()
    })
}

/// How the file is written, and what is in its columns.
fn shape(lines: &[Line]) -> Result<Shape, Error> {
    let mut found: Option<(u8, usize, usize, Rows)> = None;
    for delimiter in DELIMITERS {
        let rows = rows(lines, delimiter);
        let Some(first) = rows.first() else { continue };
        if is_jmeter(first) {
            return Err(Error::JmeterResults);
        }
        let width = first.len();
        let better = found.as_ref().is_none_or(|(_, most, ..)| width > *most);
        if width > 1
            && better
            && let Some(time) = time_column(&rows, width)
        {
            found = Some((delimiter, width, time, rows));
        }
    }
    let (delimiter, width, time, rows) = found.ok_or(Error::NoTimes)?;
    let header = !is_time(&rows[0][time]);
    let data: Vec<_> = rows[usize::from(header)..]
        .iter()
        .filter(|row| row.len() == width)
        .collect();
    let mut names = BTreeSet::new();
    let mut curves = Vec::new();
    for place in (0..width).filter(|&place| place != time) {
        let given: Vec<_> = data
            .iter()
            .map(|row| row[place].as_str())
            .filter(|text| !text.is_empty())
            .collect();
        let numbers = given
            .iter()
            .filter(|text| number(text, delimiter).is_some())
            .count();
        // Room for words such as "null" in between.
        if numbers * 2 < given.len() {
            continue;
        }
        let name = match rows[0][place].as_str() {
            name if header && !name.is_empty() => name.to_owned(),
            _ => (place + 1).to_string(),
        };
        let mut unique = name.clone();
        let mut count = 1;
        while !names.insert(unique.clone()) {
            count += 1;
            unique = format!("{name} ({count})");
        }
        curves.push((place, unique));
    }
    if curves.is_empty() {
        return Err(Error::NoNumbers);
    }
    Ok(Shape {
        delimiter,
        width,
        time,
        curves,
        header,
    })
}

/// Whether a header names what only the results of JMeter have together.
fn is_jmeter(header: &[String]) -> bool {
    let has = |column| header.iter().any(|name| known(name) == Some(column));
    has(Column::Time) && has(Column::Elapsed) && has(Column::Label)
}

fn time_format(lines: &[Line], shape: &Shape, settings: &Settings) -> Result<TimeFormat, Error> {
    let mut formats = Formats::default();
    let rows = rows(lines, shape.delimiter);
    for (line, row) in lines.iter().zip(&rows).skip(usize::from(shape.header)) {
        if row.len() == shape.width {
            formats.add(&row[shape.time], line.number);
        }
    }
    formats.decide(settings)?.ok_or(Error::NoTimes)
}
