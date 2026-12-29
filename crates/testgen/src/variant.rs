//! The results of a run in the other formats JMeter and its users produce.

use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use jiff::Timestamp;
use jiff::fmt::strtime;
use jiff::tz::Offset;
use quick_xml::escape::escape;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::output::{self, JTL_HEADER};
use crate::simulate::{PODS, Row};
use crate::{Error, Scenario, Simulated, Twist, simulated};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub layout: Layout,
    /// Only for CSV: JMeter always writes milliseconds in XML.
    pub time: Time,
    pub encoding: Encoding,
    pub packing: Packing,
    /// `jmeter.save.saveservice.subresults`: without it, the requests under a parent sample
    /// aren't in the file.
    pub subresults: bool,
    /// CSV header names of the columns to leave out, in both layouts.
    pub without: Vec<&'static str>,
    /// Replaces the first text with the second in every label.
    pub rename: Option<(&'static str, &'static str)>,
    /// Two load generators ran the test, and the second has the threads of each group from this
    /// one on.
    pub second_from: Option<u32>,
    /// A last column that names the pod that answered, as the tester can add it. Only for CSV.
    pub pods: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Csv { delimiter: u8, header: bool },
    Xml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Time {
    Milliseconds,
    /// `format` is for `jiff`'s `strftime`.
    Text {
        format: &'static str,
        offset: Offset,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8WithMark,
    /// With a byte order mark, like the next one.
    Utf16Le,
    Utf16Be,
    Windows1252,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packing {
    None,
    Gzip,
    Zip,
}

impl Default for Variant {
    /// JMeter's default settings.
    fn default() -> Self {
        Self {
            layout: Layout::Csv {
                delimiter: b',',
                header: true,
            },
            time: Time::Milliseconds,
            encoding: Encoding::Utf8,
            packing: Packing::None,
            subresults: true,
            without: Vec::new(),
            rename: None,
            second_from: None,
            pods: false,
        }
    }
}

/// The `results.jtl` of [`crate::generate`], written as `variant` says.
pub fn results(scenario: Scenario, seed: u64, variant: &Variant) -> Result<Vec<u8>, Error> {
    write(&simulated(scenario, seed, Twist::default())?, variant)
}

/// The script element behind each row of [`results`] with the default variant, names from the
/// thread group down joined by ` > `.
pub fn elements(scenario: Scenario, seed: u64) -> Result<Vec<String>, Error> {
    let rows = simulated(scenario, seed, Twist::default())?.run.rows;
    Ok(rows.into_iter().map(|row| row.element).collect())
}

pub(crate) fn write(simulated: &Simulated, variant: &Variant) -> Result<Vec<u8>, Error> {
    let rows: Vec<&Row> = simulated
        .run
        .rows
        .iter()
        .filter(|row| variant.subresults || !row.under_parent)
        .collect();
    let text = match variant.layout {
        Layout::Csv { delimiter, header } => csv(simulated, &rows, variant, delimiter, header)?,
        Layout::Xml => xml(simulated, &rows, variant),
    };
    pack(encode(text, variant.encoding), variant.packing)
}

fn values(simulated: &Simulated, row: &Row, variant: &Variant) -> [String; 17] {
    let mut values = output::values(
        &simulated.groups,
        &simulated.run,
        simulated.end,
        row,
        variant.second_from,
    );
    if let Some((from, to)) = variant.rename {
        values[2] = values[2].replace(from, to);
    }
    values
}

fn kept(variant: &Variant, column: usize) -> bool {
    !variant.without.contains(&JTL_HEADER[column])
}

fn text_time(at: Timestamp, format: &str, offset: Offset) -> Result<String, Error> {
    Ok(strtime::format(
        format,
        &at.to_zoned_datetime(offset.to_time_zone()),
    )?)
}

fn csv(
    simulated: &Simulated,
    rows: &[&Row],
    variant: &Variant,
    delimiter: u8,
    header: bool,
) -> Result<String, Error> {
    let columns: Vec<usize> = (0..JTL_HEADER.len())
        .filter(|column| kept(variant, *column))
        .collect();
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_writer(Vec::new());
    if header {
        let names = columns.iter().map(|column| JTL_HEADER[*column]);
        writer.write_record(names.chain(variant.pods.then_some("pod")))?;
    }
    for row in rows {
        let mut values = values(simulated, row, variant);
        if let Time::Text { format, offset } = variant.time {
            values[0] = text_time(row.start, format, offset)?;
        }
        let values = columns.iter().map(|column| values[*column].as_str());
        writer.write_record(values.chain(variant.pods.then_some(PODS[row.pod])))?;
    }
    Ok(String::from_utf8_lossy(&output::bytes(writer)?).into_owned())
}

/// XML attributes in the order JMeter writes them, each with its column.
const ATTRIBUTES: [(&str, usize); 15] = [
    ("t", 1),
    ("it", 15),
    ("lt", 14),
    ("ct", 16),
    ("ts", 0),
    ("s", 7),
    ("lb", 2),
    ("rc", 3),
    ("rm", 4),
    ("tn", 5),
    ("dt", 6),
    ("by", 9),
    ("sby", 10),
    ("ng", 11),
    ("na", 12),
];

fn xml(simulated: &Simulated, rows: &[&Row], variant: &Variant) -> String {
    let encoding = match variant.encoding {
        Encoding::Utf8 | Encoding::Utf8WithMark => "UTF-8",
        Encoding::Utf16Le | Encoding::Utf16Be => "UTF-16",
        Encoding::Windows1252 => "Windows-1252",
    };
    let mut text =
        format!("<?xml version=\"1.0\" encoding=\"{encoding}\"?>\n<testResults version=\"1.2\">\n");
    let mut rows = rows.iter().peekable();
    while let Some(row) = rows.next() {
        // The requests under a parent sample come right after it, and go inside its element.
        let mut children = Vec::new();
        while let Some(child) = rows.next_if(|next| {
            next.under_parent && (next.group, next.thread) == (row.group, row.thread)
        }) {
            children.push(*child);
        }
        sample(&mut text, simulated, row, &children, variant, "");
    }
    text.push_str("\n</testResults>\n");
    text
}

fn sample(
    text: &mut String,
    simulated: &Simulated,
    row: &Row,
    children: &[&Row],
    variant: &Variant,
    indent: &str,
) {
    let values = values(simulated, row, variant);
    let tag = if row.url.is_some() {
        "httpSample"
    } else {
        "sample"
    };
    text.push_str(indent);
    text.push('<');
    text.push_str(tag);
    for (name, column) in ATTRIBUTES {
        if kept(variant, column) {
            let value = escape(&values[column]);
            text.push_str(&format!(" {name}=\"{value}\""));
        }
    }
    let url = row.url.as_deref().filter(|_| kept(variant, 13));
    if url.is_none() && children.is_empty() {
        text.push_str("/>\n");
        return;
    }
    text.push_str(">\n");
    let deeper = format!("{indent}  ");
    for child in children {
        sample(text, simulated, child, &[], variant, &deeper);
    }
    if let Some(url) = url {
        let url = escape(url);
        text.push_str(&format!("{deeper}<java.net.URL>{url}</java.net.URL>\n"));
    }
    text.push_str(&format!("{indent}</{tag}>\n"));
}

fn encode(text: String, encoding: Encoding) -> Vec<u8> {
    match encoding {
        Encoding::Utf8 => text.into_bytes(),
        Encoding::Utf8WithMark => [b"\xef\xbb\xbf", text.as_bytes()].concat(),
        Encoding::Utf16Le => [0xfeff]
            .into_iter()
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect(),
        Encoding::Utf16Be => [0xfeff]
            .into_iter()
            .chain(text.encode_utf16())
            .flat_map(u16::to_be_bytes)
            .collect(),
        Encoding::Windows1252 => encoding_rs::WINDOWS_1252.encode(&text).0.into_owned(),
    }
}

fn pack(bytes: Vec<u8>, packing: Packing) -> Result<Vec<u8>, Error> {
    match packing {
        Packing::None => Ok(bytes),
        Packing::Gzip => {
            let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
            gzip.write_all(&bytes)?;
            Ok(gzip.finish()?)
        }
        Packing::Zip => {
            let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
            zip.start_file("results.jtl", SimpleFileOptions::default())?;
            zip.write_all(&bytes)?;
            Ok(zip.finish()?.into_inner())
        }
    }
}
