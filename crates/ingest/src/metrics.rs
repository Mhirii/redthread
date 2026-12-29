//! Metrics of a monitoring tool, as CSV: a column with times, and columns of numbers.

mod series;
mod units;

use std::collections::BTreeSet;
use std::io::{Read, Seek, SeekFrom};

use jiff::Timestamp;

use crate::Error;
use crate::input::{Compression, Encoding, Text, open};
use crate::jtl::columns::{DELIMITERS, known};
use crate::jtl::csv::{Ending, Fields, Line, Source, Split, decode, split};
use crate::jtl::nested::Tally;
use crate::jtl::time::{Clock, Formats, is_time};
use crate::jtl::{Column, Settings, TimeFormat};
use series::{Search, Series};
use units::{Unit, value};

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

/// Gives every row to `each`, in file order, with one value for each curve that there may be.
/// The summary says which ones are. When this returns an error, forget the rows already
/// given.
pub fn read<R: Read + Seek>(
    mut input: R,
    settings: &Settings,
    each: impl FnMut(Timestamp, &[Option<f64>]),
) -> Result<Summary, Error> {
    let series = open(&mut input, &settings.limits, |text| find(text, settings))?;
    input.seek(SeekFrom::Start(0))?;
    open(input, &settings.limits, |text| {
        parse(text, settings, series.as_ref(), each)
    })
}

/// The first lines, and the separator when the first of them names it.
fn begin(source: &mut Source) -> Result<(Vec<Line>, Option<u8>), Error> {
    let mut sample = Vec::new();
    let mut named = None;
    while sample.len() < SAMPLE_LINES {
        let mut line = Line::default();
        if !source.next(&mut line)? {
            break;
        }
        match line.bytes[..] {
            [] => {}
            [b's', b'e', b'p', b'=', separator] if sample.is_empty() && named.is_none() => {
                named = Some(separator);
            }
            _ => sample.push(line),
        }
    }
    Ok((sample, named))
}

/// Whose values these are, when each has a row of its own. Most files are only begun.
fn find(text: Text, settings: &Settings) -> Result<Option<Series>, Error> {
    if text.xml {
        return Err(Error::NoTimes);
    }
    let mut source = Source::new(text.reader, settings.limits.value_bytes);
    let (sample, named) = begin(&mut source)?;
    let shape = shape(&sample, named)?;
    let mut first = rows(&sample, shape.delimiter);
    first.retain(|row| row.len() == shape.width);
    let Some(mut search) = Search::new(&first[usize::from(shape.header)..], &shape) else {
        return Ok(None);
    };
    source.put_back(sample);
    let mut fields = Fields::default();
    let mut scratch = String::new();
    let mut line = Line::default();
    while source.next(&mut line)? {
        let text = decode(&line.bytes, &mut scratch);
        let done = split(text, shape.delimiter, &mut fields);
        if done == Split::Done && fields.len() == shape.width {
            let time = fields.get(shape.time).trim();
            if is_time(time) {
                search.add(time, |place| fields.get(place));
            }
        }
    }
    search.end()
}

fn parse(
    text: Text,
    settings: &Settings,
    series: Option<&Series>,
    mut each: impl FnMut(Timestamp, &[Option<f64>]),
) -> Result<Summary, Error> {
    if text.xml {
        return Err(Error::NoTimes);
    }
    let mut source = Source::new(text.reader, settings.limits.value_bytes);
    let (sample, named) = begin(&mut source)?;
    let shape = shape(&sample, named)?;
    let time = time_format(&sample, &shape, settings)?;
    source.put_back(sample);

    let mut clock = Clock::new(time, settings);
    let mut tally = Tally::default();
    let mut fields = Fields::default();
    let mut scratch = String::new();
    // The curves of the first series, then those of the next.
    let own = shape.curves.len();
    let all = own * series.map_or(1, |series| series.places.len());
    let mut values = vec![None; all];
    let mut has_number = vec![false; all];
    let mut units: Vec<Unit> = Vec::new();
    units.resize_with(all, Unit::default);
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
        values.fill(None);
        let place = match series {
            Some(series) => series.place(|place| fields.get(place)),
            None => Some(0),
        };
        for (at, (field, _)) in place.into_iter().flat_map(|place| {
            let first = place * own;
            (first..).zip(&shape.curves)
        }) {
            let found = value(fields.get(*field), shape.delimiter);
            values[at] = found.and_then(|value| units[at].take(value));
        }
        for (has, value) in has_number.iter_mut().zip(&values) {
            *has |= value.is_some();
        }
        each(at, &values);
    }
    tally.check(settings.accept_broken)?;
    let mut names = BTreeSet::new();
    let named = curve_names(&shape.curves, series).into_iter().zip(units);
    let columns: Vec<_> = named
        .enumerate()
        .filter(|(place, _)| has_number[*place])
        .map(|(place, (name, unit))| (place, unique(unit.name(name), &mut names)))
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

/// Of each curve, without its unit.
fn curve_names(curves: &[(usize, String)], series: Option<&Series>) -> Vec<String> {
    let own = curves.iter().map(|(_, name)| name.clone());
    let Some(series) = series else {
        return own.collect();
    };
    let own: Vec<String> = own.collect();
    let named = |series: &str, name: &String| match (series, own.len()) {
        ("", _) => name.clone(),
        (_, 1) => series.to_owned(),
        _ => format!("{series} / {name}"),
    };
    let names = series.names();
    let each = names
        .iter()
        .flat_map(|series| own.iter().map(|name| named(series, name)));
    each.collect()
}

fn unique(name: String, names: &mut BTreeSet<String>) -> String {
    let mut unique = name.clone();
    let mut count = 1;
    while !names.insert(unique.clone()) {
        count += 1;
        unique = format!("{name} ({count})");
    }
    unique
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
fn shape(lines: &[Line], named: Option<u8>) -> Result<Shape, Error> {
    let mut found: Option<(u8, usize, usize, Rows)> = None;
    let named = named.as_slice();
    for &delimiter in if named.is_empty() {
        &DELIMITERS[..]
    } else {
        named
    } {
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
            .filter(|text| value(text, delimiter).is_some())
            .count();
        // Room for words such as "null" in between.
        if numbers * 2 < given.len() {
            continue;
        }
        let name = match rows[0][place].as_str() {
            name if header && !name.is_empty() => name.to_owned(),
            _ => (place + 1).to_string(),
        };
        curves.push((place, unique(name, &mut names)));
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
