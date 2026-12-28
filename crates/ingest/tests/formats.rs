//! The same run gives the same rows, whatever format its results were saved in.

use std::io::Cursor;

use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Timestamp};
use redthread_ingest::jtl::{self, Column, RowKind, Settings, Summary};
use redthread_testgen::{Encoding, Layout, Packing, Scenario, Time, Variant, results};

const SEED: u64 = 7;
const CET: Offset = jiff::tz::offset(1);

#[derive(Debug, Clone, PartialEq)]
struct Row {
    kind: RowKind,
    start: Timestamp,
    elapsed: SignedDuration,
    label: String,
    success: bool,
    texts: [Option<String>; 5],
    numbers: [Option<u64>; 4],
    times: [Option<SignedDuration>; 3],
}

fn read(variant: &Variant, settings: &Settings) -> (Vec<Row>, Summary) {
    let file = results(Scenario::LoginCascade, SEED, variant)
        .unwrap_or_else(|error| panic!("{variant:?}: {error}"));
    let mut rows = Vec::new();
    let summary = jtl::read(Cursor::new(file), settings, |row| {
        let text = |value: Option<&str>| value.filter(|value| !value.is_empty()).map(str::to_owned);
        rows.push(Row {
            kind: row.kind,
            start: row.start,
            elapsed: row.elapsed,
            label: row.label.to_owned(),
            success: row.success,
            texts: [row.thread, row.code, row.message, row.failure, row.url].map(text),
            numbers: [
                row.bytes,
                row.sent_bytes,
                row.group_threads.map(u64::from),
                row.all_threads.map(u64::from),
            ],
            times: [row.latency, row.connect, row.idle],
        });
    })
    .unwrap_or_else(|error| panic!("{variant:?}: {error}"));
    assert_eq!(summary.rows, rows.len() as u64, "{variant:?}");
    assert_eq!(summary.broken, 0, "{variant:?}");
    (rows, summary)
}

/// XML has no assertion message on the sample itself.
fn without_failure(mut rows: Vec<Row>) -> Vec<Row> {
    for row in &mut rows {
        row.texts[3] = None;
    }
    rows
}

/// Every encoding and packing of one layout.
fn check(layout: Layout) {
    let plain = Variant {
        rename: Some(("My account", "Mon récapitulatif, \"été\"")),
        ..Variant::default()
    };
    let (mut expected, _) = read(&plain, &Settings::default());
    assert!(expected.iter().any(|row| row.label.contains("été")));
    if layout == Layout::Xml {
        expected = without_failure(expected);
    }
    for (encoding, packing) in [
        (Encoding::Utf8, Packing::None),
        (Encoding::Utf8WithMark, Packing::None),
        (Encoding::Utf16Le, Packing::Zip),
        (Encoding::Utf16Be, Packing::None),
        (Encoding::Windows1252, Packing::Gzip),
    ] {
        let variant = Variant {
            layout,
            encoding,
            packing,
            ..plain.clone()
        };
        let (mut rows, _) = read(&variant, &Settings::default());
        if layout == Layout::Xml {
            rows = without_failure(rows);
        }
        assert_eq!(rows.len(), expected.len(), "{variant:?}");
        for (row, expected) in rows.iter().zip(&expected) {
            assert_eq!(row, expected, "{variant:?}");
        }
    }
}

// One test per layout, so that they run side by side.
macro_rules! layouts {
    ($($name:ident: $layout:expr,)*) => {
        $(#[test] fn $name() { check($layout); })*
    };
}

layouts! {
    xml: Layout::Xml,
    comma: Layout::Csv { delimiter: b',', header: true },
    comma_without_header: Layout::Csv { delimiter: b',', header: false },
    semicolon: Layout::Csv { delimiter: b';', header: true },
    semicolon_without_header: Layout::Csv { delimiter: b';', header: false },
    tab: Layout::Csv { delimiter: b'\t', header: true },
    tab_without_header: Layout::Csv { delimiter: b'\t', header: false },
    pipe: Layout::Csv { delimiter: b'|', header: true },
    pipe_without_header: Layout::Csv { delimiter: b'|', header: false },
}

#[test]
fn written_times_are_the_same_moments() {
    let (expected, _) = read(&Variant::default(), &Settings::default());
    for (format, seconds_only) in [
        ("%Y/%m/%d %H:%M:%S.%3f", false),
        ("%Y-%m-%d %H:%M:%S.%3f", false),
        ("%Y-%m-%dT%H:%M:%S.%3f", false),
        ("%Y-%m-%d %H:%M:%S", true),
    ] {
        let variant = Variant {
            time: Time::Text {
                format,
                offset: CET,
            },
            ..Variant::default()
        };
        let settings = Settings {
            zone: Some(TimeZone::fixed(CET)),
            ..Settings::default()
        };
        let (rows, summary) = read(&variant, &settings);
        assert!(!summary.zone_guessed, "{format}");
        assert_eq!(rows.len(), expected.len());
        for (row, expected) in rows.iter().zip(&expected) {
            let start = if seconds_only {
                Timestamp::from_second(expected.start.as_second()).unwrap()
            } else {
                expected.start
            };
            assert_eq!(row.start, start, "{format}");
        }
        assert!(read(&variant, &Settings::default()).1.zone_guessed);
    }
}

/// A missing column is named, and the rest is unchanged.
fn check_missing(layout: Layout) {
    let (expected, _) = read(&Variant::default(), &Settings::default());
    for column in Column::ALL {
        if column.required() {
            continue;
        }
        let variant = Variant {
            layout,
            without: vec![column.name()],
            ..Variant::default()
        };
        let (rows, summary) = read(&variant, &Settings::default());
        // XML can't tell: a message is only written next to a failure.
        let told = !(layout == Layout::Xml && column == Column::Failure);
        assert_eq!(summary.missing.contains(&column), told, "{variant:?}");
        assert_eq!(rows.len(), expected.len(), "{variant:?}");
        let same = rows.iter().zip(&expected).all(|(row, expected)| {
            (row.start, row.elapsed, &row.label, row.success)
                == (
                    expected.start,
                    expected.elapsed,
                    &expected.label,
                    expected.success,
                )
        });
        assert!(same, "{variant:?}");
    }
}

#[test]
fn a_missing_csv_column() {
    check_missing(Variant::default().layout);
}

#[test]
fn a_missing_xml_attribute() {
    check_missing(Layout::Xml);
}
