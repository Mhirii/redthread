//! CSV results damaged the way real files are.

use std::ops::Range;

/// Ends in the middle of its last line.
pub fn cut_off(csv: &[u8]) -> Vec<u8> {
    let end = csv
        .iter()
        .rposition(|byte| !matches!(byte, b'\n' | b'\r'))
        .map_or(0, |last| last + 1);
    let start = csv[..end]
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |newline| newline + 1);
    csv[..start + (end - start) / 2].to_vec()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Damage {
    FewerColumns,
    MoreColumns,
    BadTime,
    BadElapsed,
    BadSuccess,
    UnclosedQuote,
}

/// Where the columns are, from the header or else JMeter's default order.
struct Columns {
    delimiter: u8,
    header: bool,
    time: usize,
    elapsed: usize,
    label: usize,
    success: usize,
}

fn columns(first: &[u8]) -> Columns {
    // The delimiter is whatever follows the first name, or the first time.
    let delimiter = first
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_alphanumeric() && *byte != b'"')
        .unwrap_or(b',');
    let names: Vec<&[u8]> = first
        .split(|byte| *byte == delimiter)
        .map(<[u8]>::trim_ascii)
        .collect();
    let find = |name: &str| names.iter().position(|one| *one == name.as_bytes());
    let header = find("timeStamp").is_some();
    Columns {
        delimiter,
        header,
        time: find("timeStamp").unwrap_or(0),
        elapsed: find("elapsed").unwrap_or(1),
        label: find("label").unwrap_or(2),
        success: find("success").unwrap_or(7),
    }
}

/// The fields of one line. A delimiter between quotes doesn't separate.
fn fields(line: &[u8], delimiter: u8) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (at, byte) in line.iter().enumerate() {
        if *byte == b'"' {
            quoted = !quoted;
        } else if *byte == delimiter && !quoted {
            found.push(start..at);
            start = at + 1;
        }
    }
    found.push(start..line.len());
    found
}

fn damage_line(line: &[u8], damage: Damage, columns: &Columns) -> Vec<u8> {
    let found = fields(line, columns.delimiter);
    let mut damaged = line.to_vec();
    let mut replace = |column: usize, value: &[u8]| {
        if let Some(field) = found.get(column) {
            damaged.splice(field.clone(), value.iter().copied());
        }
    };
    match damage {
        Damage::BadTime => replace(columns.time, b"not-a-time"),
        Damage::BadElapsed => replace(columns.elapsed, b"fast"),
        Damage::BadSuccess => replace(columns.success, b"maybe"),
        Damage::UnclosedQuote => {
            if let Some(field) = found.get(columns.label) {
                damaged.insert(field.start, b'"');
            }
        }
        Damage::FewerColumns => {
            if let Some(last) = found.last() {
                damaged.truncate(last.start.saturating_sub(1));
            }
        }
        Damage::MoreColumns => damaged.extend([columns.delimiter, b'1']),
    }
    damaged
}

/// Damages `count` lines, spread evenly, never the header or the last line. Returns the new
/// file and the line numbers (the first line is 1). The input must have no line breaks inside
/// quotes. For [`Damage::UnclosedQuote`], lines whose label is already quoted are left alone.
pub fn damaged(csv: &[u8], damage: Damage, count: usize) -> (Vec<u8>, Vec<u64>) {
    let lines: Vec<&[u8]> = csv.split_inclusive(|byte| *byte == b'\n').collect();
    let Some(first) = lines.first() else {
        return (Vec::new(), Vec::new());
    };
    let columns = columns(first);
    let eligible: Vec<usize> = (usize::from(columns.header)..lines.len().saturating_sub(1))
        .filter(|at| {
            damage != Damage::UnclosedQuote
                || fields(lines[*at], columns.delimiter)
                    .get(columns.label)
                    .is_some_and(|label| lines[*at].get(label.start) != Some(&b'"'))
        })
        .collect();
    let count = count.min(eligible.len());
    // The middle of each of `count` equal stretches.
    let chosen: Vec<usize> = (0..count)
        .map(|one| eligible[(2 * one + 1) * eligible.len() / (2 * count)])
        .collect();

    let mut file = Vec::with_capacity(csv.len() + 16 * count);
    for (at, line) in lines.iter().enumerate() {
        if chosen.binary_search(&at).is_err() {
            file.extend_from_slice(line);
            continue;
        }
        let end = line
            .iter()
            .position(|byte| matches!(byte, b'\r' | b'\n'))
            .unwrap_or(line.len());
        file.extend(damage_line(&line[..end], damage, &columns));
        file.extend_from_slice(&line[end..]);
    }
    let numbers = chosen.iter().map(|at| *at as u64 + 1).collect();
    (file, numbers)
}
