//! Reading JTLs. Expected values are written by hand.

use std::io::Cursor;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;
use redthread_ingest::jtl::{
    Column, DateOrder, Layout, Row, RowKind, Settings, Stamp, Summary, TimeFormat, read,
};
use redthread_ingest::{Encoding, Error, Limits};
use redthread_testgen::messy::{self, Damage};
use redthread_testgen::{Scenario, generate, samples};

const HEADER: &str = "timeStamp,elapsed,label,responseCode,responseMessage,threadName,dataType,\
success,failureMessage,bytes,sentBytes,grpThreads,allThreads,URL,Latency,IdleTime,Connect";
/// 2026-03-03T09:00:00Z.
const T: i64 = 1_772_528_400_000;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Owned {
    line: u64,
    label: String,
    start: i64,
    elapsed: i64,
    success: bool,
    kind: u8,
    thread: Option<String>,
    code: Option<String>,
    message: Option<String>,
    failure: Option<String>,
    url: Option<String>,
    numbers: [Option<u64>; 7],
}

fn own(row: &Row) -> Owned {
    let text = |s: Option<&str>| s.map(str::to_owned);
    let millis = |d: Option<SignedDuration>| d.map(|d| d.as_millis() as u64);
    Owned {
        line: row.line,
        label: row.label.to_owned(),
        start: row.start.as_millisecond(),
        elapsed: row.elapsed.as_millis() as i64,
        success: row.success,
        kind: match row.kind {
            RowKind::Request => 0,
            RowKind::Transaction => 1,
            RowKind::Unknown => 2,
        },
        thread: text(row.thread),
        code: text(row.code),
        message: text(row.message),
        failure: text(row.failure),
        url: text(row.url),
        numbers: [
            row.bytes,
            row.sent_bytes,
            row.group_threads.map(u64::from),
            row.all_threads.map(u64::from),
            millis(row.latency),
            millis(row.idle),
            millis(row.connect),
        ],
    }
}

fn parse_with(input: &[u8], settings: &Settings) -> Result<(Summary, Vec<Owned>), Error> {
    let mut rows = Vec::new();
    let summary = read(Cursor::new(input), settings, |row| rows.push(own(row)))?;
    Ok((summary, rows))
}

fn parse(input: impl AsRef<[u8]>) -> (Summary, Vec<Owned>) {
    parse_with(input.as_ref(), &Settings::default()).expect("the file should be read")
}

fn fails(input: impl AsRef<[u8]>) -> Error {
    parse_with(input.as_ref(), &Settings::default()).expect_err("the file should be refused")
}

fn accept() -> Settings {
    Settings {
        accept_broken: true,
        ..Settings::default()
    }
}

fn labels(rows: &[Owned]) -> Vec<&str> {
    rows.iter().map(|r| r.label.as_str()).collect()
}

/// A CSV with the four required columns and these labels.
fn simple(lines: &[&str]) -> String {
    let mut text = "timeStamp,elapsed,label,success\n".to_owned();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    text
}

fn good(label: &str) -> String {
    format!("{T},5,{label},true")
}

#[test]
fn every_column() {
    let text = format!(
        "{HEADER}\r\n{T},38,\"a, \"\"b\"\"\",200,OK,TG 1-1,text,TRUE,,155,183,2,3,http://h.test/,35,4,25\r\n\
         {T},7,x,,,,,False,boom,,,,,null,,,\r\n"
    );
    let (summary, rows) = parse(text);
    assert_eq!(summary.rows, 2);
    assert_eq!(summary.missing, []);
    assert_eq!(
        summary.layout,
        Layout::Csv {
            delimiter: ',',
            header: true
        }
    );
    assert_eq!(summary.time, TimeFormat::Milliseconds);
    assert!(!summary.zone_guessed);
    assert_eq!(
        rows[0],
        Owned {
            line: 2,
            label: "a, \"b\"".into(),
            start: T,
            elapsed: 38,
            success: true,
            kind: 0,
            thread: Some("TG 1-1".into()),
            code: Some("200".into()),
            message: Some("OK".into()),
            failure: Some(String::new()),
            url: Some("http://h.test/".into()),
            numbers: [155, 183, 2, 3, 35, 4, 25].map(Some),
        }
    );
    assert_eq!(rows[1].kind, 2);
    assert_eq!(rows[1].thread, None);
    assert_eq!(rows[1].url, None);
    assert_eq!(rows[1].code, Some(String::new()));
    assert_eq!(rows[1].failure, Some("boom".into()));
    assert_eq!(rows[1].numbers, [None; 7]);
}

#[test]
fn delimiters_and_header_order() {
    for delimiter in [',', ';', '\t', '|'] {
        let text = "Success;label;Hostname;ELAPSED;\"timeStamp\"\ntrue;a;h;5;1772528400000\n"
            .replace(';', &delimiter.to_string());
        let (summary, rows) = parse(text);
        assert_eq!(
            summary.layout,
            Layout::Csv {
                delimiter,
                header: true
            }
        );
        assert_eq!(labels(&rows), ["a"]);
        assert_eq!(rows[0].elapsed, 5);
        assert_eq!(rows[0].code, None);
        assert_eq!(rows[0].failure, None);
    }
}

#[test]
fn missing_columns() {
    let columns = ["timeStamp", "elapsed", "label", "success"];
    let required = [
        Column::Time,
        Column::Elapsed,
        Column::Label,
        Column::Success,
    ];
    for (skip, column) in required.into_iter().enumerate() {
        let mut names = columns.to_vec();
        names.remove(skip);
        let text = format!("{}\n1,2,3\n", names.join(","));
        assert_eq!(fails(text), Error::MissingColumn { line: 1, column });
    }
    for column in Column::ALL.into_iter().filter(|c| !c.required()) {
        let names: Vec<_> = HEADER.split(',').filter(|n| *n != column.name()).collect();
        let row: Vec<_> = names
            .iter()
            .map(|name| match *name {
                "timeStamp" => T.to_string(),
                "success" => "true".into(),
                _ => "1".into(),
            })
            .collect();
        let (summary, rows) = parse(format!("{}\n{}\n", names.join(","), row.join(",")));
        assert_eq!(summary.missing, [column]);
        assert_eq!(rows.len(), 1);
    }
}

#[test]
fn no_header_in_default_order() {
    let text = format!(
        "{T},38,GET /a,200,OK,G 1-1,text,true,,155,183,1,2,http://h.test/a,35,3,25\n\
         {T},14,Login,200,\"Number of samples in transaction : 1, number of failing samples : 0\",G 1-1,,true,,310,446,1,2,null,14,13,1\n"
    );
    let (summary, rows) = parse(text);
    assert_eq!(
        summary.layout,
        Layout::Csv {
            delimiter: ',',
            header: false
        }
    );
    assert_eq!(summary.missing, []);
    assert_eq!((rows[0].line, rows[0].kind, rows[1].kind), (1, 0, 1));
    assert_eq!(rows[0].numbers, [155, 183, 1, 2, 35, 3, 25].map(Some));
}

#[test]
fn no_header_with_fewer_columns() {
    // No sent bytes: the numbers can't be told apart, so none is guessed.
    let text = format!(
        "{T};38;GET /a;200;OK;G 1-1;text;true;;155;1;2;http://h.test/a;35;3;25\n\
         {T};9;GET /b;404;Not Found;G 1-2;text;false;Wrong;99;1;2;http://h.test/b;9;0;1\n"
    );
    let (summary, rows) = parse(text);
    assert_eq!(
        summary.layout,
        Layout::Csv {
            delimiter: ';',
            header: false
        }
    );
    assert_eq!(
        summary.missing,
        [
            Column::Bytes,
            Column::SentBytes,
            Column::GroupThreads,
            Column::AllThreads
        ]
    );
    assert_eq!(rows[1].thread, Some("G 1-2".into()));
    assert_eq!(rows[1].code, Some("404".into()));
    assert_eq!(rows[1].message, Some("Not Found".into()));
    assert_eq!(rows[1].failure, Some("Wrong".into()));
    assert_eq!(rows[1].url, Some("http://h.test/b".into()));
    assert_eq!(rows[1].numbers[4..], [Some(9), Some(0), Some(1)]);

    let (summary, rows) = parse(format!("{T}\t5\ta\ttrue\n{T}\t6\tb\tfalse\n"));
    assert_eq!(labels(&rows), ["a", "b"]);
    assert_eq!(summary.missing.len(), 13);
}

#[test]
fn no_header_and_requests_without_an_address() {
    let line = |url: &str| format!("{T};38;a;200;OK;G 1-1;text;true;;155;{url};35;0;25\n");
    let text = [line("http://h.test/a"), line(""), line("")].concat();
    let (summary, rows) = parse(text);
    assert!(!summary.missing.contains(&Column::Url));
    assert_eq!(rows[0].url, Some("http://h.test/a".into()));
    assert_eq!(rows[1].url, None);
    assert_eq!(rows[1].numbers[4..], [Some(35), Some(0), Some(25)]);

    // A message that holds an address isn't one.
    let failed = "Expected to contain http://h.test/ok";
    let line = |message: &str| format!("{T};38;a;200;OK;G 1-1;text;true;{message};155;35\n");
    let (summary, rows) = parse([line(""), line(failed), line("")].concat());
    assert!(summary.missing.contains(&Column::Url));
    assert_eq!(rows[1].failure, Some(failed.into()));
}

#[test]
fn damaged_lines_are_counted_and_the_rest_is_read() {
    let whole = generate(Scenario::CleanRun, 3).unwrap().results;
    let samples = whole.iter().filter(|&&byte| byte == b'\n').count() as u64 - 1;
    for damage in [
        Damage::FewerColumns,
        Damage::MoreColumns,
        Damage::BadTime,
        Damage::BadElapsed,
        Damage::BadSuccess,
        Damage::UnclosedQuote,
    ] {
        let (file, lines) = messy::damaged(&whole, damage, 7);
        let (summary, _) = parse_with(&file, &accept()).unwrap();
        assert_eq!(summary.broken_lines, lines, "{damage:?}");
        assert_eq!(summary.rows + summary.nested + 7, samples, "{damage:?}");
    }
    let (summary, _) = parse(messy::cut_off(&whole));
    assert_eq!((summary.rows, summary.broken), (samples - 1, 1));
    assert!(summary.cut_off);
}

#[test]
fn every_missing_column_says_what_to_do() {
    for column in Column::ALL {
        assert!(column.setting().starts_with("jmeter.save.saveservice."));
        assert_eq!(column.turns_off().is_none(), column.required(), "{column}");
    }
    let setting = "jmeter.save.saveservice.sent_bytes";
    assert_eq!(Column::SentBytes.setting(), setting);
    assert_eq!(Column::SentBytes.turns_off(), Some("sent data"));
}

#[test]
fn not_results() {
    assert_eq!(fails("hello,world\nfoo,bar\n"), Error::NotAJtl { line: 1 });
    assert_eq!(fails("\n\n"), Error::NotAJtl { line: 1 });
    let missing = |line, column| Error::MissingColumn { line, column };
    assert_eq!(fails(format!("{T},5\n")), missing(1, Column::Label));
    assert_eq!(fails(format!("{T},5,a,b\n")), missing(1, Column::Success));
}

#[test]
fn broken_rows_and_blank_lines() {
    let lines = [
        good("a"),
        String::new(),
        format!("{T},x,b,true"),
        format!("{T},-1,b,true"),
        format!("{T},5,b,yes"),
        "soon,5,b,true".into(),
        format!("{T},5,b"),
        format!("{T},5,b,true,more"),
        format!("{T},5,\"b\"x,true"),
        "timeStamp,elapsed,label,success".into(),
        good("c"),
    ];
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (summary, rows) = parse_with(simple(&lines).as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["a", "c"]);
    assert_eq!(rows[1].line, 12);
    assert_eq!(summary.broken, 8);
    assert_eq!(summary.broken_lines, [4, 5, 6, 7, 8, 9, 10, 11]);
    assert!(!summary.cut_off);
    assert_eq!(
        fails(simple(&lines)),
        Error::TooManyBroken {
            broken: 8,
            total: 10,
            first: 4
        }
    );
}

#[test]
fn one_percent() {
    let file = |rows: usize, broken: usize| {
        let mut lines = vec![good("a"); rows];
        lines.extend(vec!["x".to_owned(); broken]);
        lines.push(good("z"));
        simple(&lines.iter().map(String::as_str).collect::<Vec<_>>())
    };
    // 1 of 100 and 2 of 200 are exactly 1%.
    assert_eq!(parse(file(98, 1)).0.broken, 1);
    assert_eq!(parse(file(197, 2)).0.broken, 2);
    assert_eq!(
        fails(file(97, 1)),
        Error::TooManyBroken {
            broken: 1,
            total: 99,
            first: 99
        }
    );
    let many = parse_with(file(0, 30).as_bytes(), &accept()).unwrap().0;
    assert_eq!((many.broken, many.broken_lines.len()), (30, 20));
}

#[test]
fn cut_off() {
    let text = format!("{}{T},5,b,tr", simple(&[&good("a")]));
    let (summary, rows) = parse(&text);
    assert_eq!(labels(&rows), ["a"]);
    assert!(summary.cut_off);
    assert_eq!((summary.broken, summary.broken_lines), (1, vec![3]));

    let (summary, rows) = parse(format!("{}{T},5,b,true", simple(&[&good("a")])));
    assert_eq!(labels(&rows), ["a", "b"]);
    assert!(!summary.cut_off);

    let text = format!("{}{T},5,\"b", simple(&[&good("a")]));
    assert!(parse(text).0.cut_off);
}

#[test]
fn quoted_line_breaks() {
    let text = format!(
        "{}{T},5,\"one\r\ntwo\n\nfour\",true\n{}\n",
        simple(&[]),
        good("b")
    );
    let (summary, rows) = parse(text);
    assert_eq!(labels(&rows), ["one\r\ntwo\n\nfour", "b"]);
    assert_eq!((rows[0].line, rows[1].line), (2, 6));
    assert_eq!(summary.broken, 0);
}

#[test]
fn a_quote_that_never_closes_costs_one_line() {
    // The next line is a row by itself.
    let bad = format!("{T},5,\"b,true");
    let text = simple(&[&good("a"), &bad, &good("c"), &good("d")]);
    let (summary, rows) = parse_with(text.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["a", "c", "d"]);
    assert_eq!(summary.broken_lines, [3]);

    // The lines after it are not rows until much later, so they are read again.
    let text = simple(&[&bad, "junk", "say \"hi\",x", &good("c")]);
    let (summary, rows) = parse_with(text.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["c"]);
    assert_eq!(summary.broken_lines, [2, 3, 4]);

    // A quote closes on a later line but the record makes no row.
    let text = simple(&[&bad, "no\",x,y", &good("c")]);
    let (summary, rows) = parse_with(text.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["c"]);
    assert_eq!(summary.broken_lines, [2, 3]);

    // Many of them, then the end of the file.
    let text = simple(&vec!["1,\"x"; 500]);
    let text = format!("{text}{}\n", good("z"));
    let (summary, rows) = parse_with(text.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["z"]);
    assert_eq!(summary.broken, 500);
}

#[test]
fn value_limit() {
    let settings = Settings {
        limits: Limits {
            value_bytes: 100,
            ..Limits::JTL
        },
        ..accept()
    };
    let long = "x".repeat(101);
    let text = simple(&[&good("a"), &long]);
    assert_eq!(
        parse_with(text.as_bytes(), &settings).unwrap_err(),
        Error::ValueTooLong {
            line: 3,
            limit: 100
        }
    );
    // A quoted field that grows past the limit is given up, not refused.
    let filler = "y".repeat(60);
    let text = simple(&[&format!("{T},5,\"a"), &filler, &filler, &good("c")]);
    let (summary, rows) = parse_with(text.as_bytes(), &settings).unwrap();
    assert_eq!(labels(&rows), ["c"]);
    assert_eq!(summary.broken, 3);
}

#[test]
fn windows_1252_line() {
    let mut text = simple(&[&good("é")]).into_bytes();
    text.extend_from_slice(format!("{T},5,caf").as_bytes());
    text.extend_from_slice(b"\xe9 \x80,true\n");
    let (summary, rows) = parse(text);
    assert_eq!(labels(&rows), ["é", "café €"]);
    assert_eq!(summary.encoding, Encoding::Utf8);
}

fn times(values: &[&str], settings: &Settings) -> Result<(Summary, Vec<String>), Error> {
    let lines: Vec<String> = values.iter().map(|v| format!("{v};5;a;true")).collect();
    let text = format!("timeStamp;elapsed;label;success\n{}\n", lines.join("\n"));
    let (summary, rows) = parse_with(text.as_bytes(), settings)?;
    let starts = rows
        .iter()
        .map(|r| {
            Timestamp::from_millisecond(r.start)
                .expect("a time in range")
                .to_string()
        })
        .collect();
    Ok((summary, starts))
}

#[test]
fn date_orders() {
    let none = Settings::default();
    let check = |values: &[&str], order, expected: &[&str]| {
        let (summary, starts) = times(values, &none).unwrap();
        assert_eq!(summary.time, TimeFormat::Text(order));
        assert_eq!(starts, expected);
        assert!(summary.zone_guessed);
    };
    check(
        &["2026/03/04 05:06:07.125"],
        DateOrder::YearFirst,
        &["2026-03-04T05:06:07.125Z"],
    );
    check(
        &["03/04/2026 05:06", "25/04/2026 05:06"],
        DateOrder::DayFirst,
        &["2026-04-03T05:06:00Z", "2026-04-25T05:06:00Z"],
    );
    check(
        &["03/04/2026 05:06:07", "04/25/2026 05:06:07"],
        DateOrder::MonthFirst,
        &["2026-03-04T05:06:07Z", "2026-04-25T05:06:07Z"],
    );

    let ambiguous = ["03/04/2026 05:06:07"];
    assert_eq!(
        times(&ambiguous, &none).unwrap_err(),
        Error::AmbiguousDate { line: 2 }
    );
    for (order, expected) in [
        (DateOrder::DayFirst, "2026-04-03T05:06:07Z"),
        (DateOrder::MonthFirst, "2026-03-04T05:06:07Z"),
    ] {
        let settings = Settings {
            date_order: Some(order),
            ..Settings::default()
        };
        assert_eq!(times(&ambiguous, &settings).unwrap().1, [expected]);
        // The lines win over the setting.
        assert_eq!(
            times(&["25/04/2026 00:00"], &settings).unwrap().0.time,
            TimeFormat::Text(DateOrder::DayFirst)
        );
    }
}

#[test]
fn offsets_and_zones() {
    let written = ["2026-03-04T05:00:00Z", "2026-03-04 05:00:00+02:00"];
    let (summary, starts) = times(&written, &Settings::default()).unwrap();
    assert_eq!(starts, ["2026-03-04T05:00:00Z", "2026-03-04T03:00:00Z"]);
    assert!(!summary.zone_guessed);

    // Paris moved its clocks forward on 2026-03-29: 02:30 didn't happen.
    let settings = Settings {
        zone: Some(TimeZone::get("Europe/Paris").unwrap()),
        ..Settings::default()
    };
    let local = [
        "2026-03-29 01:30:00",
        "2026-03-29 02:30:00",
        "2026-03-29 03:30:00",
    ];
    let (summary, starts) = times(&local, &settings).unwrap();
    assert_eq!(
        starts,
        [
            "2026-03-29T00:30:00Z",
            "2026-03-29T01:30:00Z",
            "2026-03-29T01:30:00Z"
        ]
    );
    assert!(!summary.zone_guessed);
}

#[test]
fn unknown_times() {
    let unknown = Error::UnknownTime { line: 2 };
    let none = Settings::default();
    // Seconds, nanoseconds, and no date.
    for value in ["1772528400", "1772528400000000000", "05:06:07"] {
        assert_eq!(times(&[value], &none).unwrap_err(), unknown);
    }
    let text = simple(&[&good("a"), "1772528400,5,b,true"]);
    assert_eq!(parse_with(text.as_bytes(), &accept()).unwrap().0.broken, 1);
}

#[test]
fn stamp_at_the_end() {
    let text =
        format!("timeStamp,elapsed,label,success,IdleTime\n{T},500,a,true,100\n{T},500,b,true,\n");
    let settings = Settings {
        stamp: Stamp::End,
        ..Settings::default()
    };
    let (_, rows) = parse_with(text.as_bytes(), &settings).unwrap();
    assert_eq!((rows[0].start, rows[1].start), (T - 600, T - 500));
    assert_eq!(rows[0].elapsed, 500);
}

#[test]
fn times_below_zero_count_as_zero() {
    let header = "timeStamp,elapsed,label,success,Latency,IdleTime,Connect";
    let text = format!(
        "{header}\n{T},500,a,true,-1,-87,-2\n{T},-500,b,true,1,1,1\n{T},500,c,true,1,-x,1\n"
    );
    let xml = format!(
        r#"<testResults><httpSample ts="{T}" t="500" lb="a" s="true" lt="-1" it="-87" ct="-2"/>
        <httpSample ts="{T}" t="-500" lb="b" s="true" lt="1" it="1" ct="1"/>
        <httpSample ts="{T}" t="500" lb="c" s="true" lt="1" it="-x" ct="1"/></testResults>"#
    );
    for text in [text, xml] {
        let (summary, rows) = parse_with(text.as_bytes(), &accept()).unwrap();
        assert_eq!(labels(&rows), ["a"]);
        assert_eq!(summary.broken, 2);
        assert_eq!((rows[0].start, rows[0].elapsed), (T, 500));
    }
}

#[test]
fn hostile_numbers() {
    let huge = "18446744073709551615";
    let lines = [
        format!("{T},{huge},a,true,,"),
        format!("{T},9223372036854775807,a,true,,"),
        format!("{T},9223372036854775807,a,true,9223372036854775807,"),
        format!("{huge},1,a,true,,"),
        format!("{T},1,a,true,,4294967296"),
        format!("{T},1,a,true,+1,"),
        format!("{T},1,ok,true,,"),
    ];
    let text = format!(
        "timeStamp,elapsed,label,success,IdleTime,allThreads\n{}\n",
        lines.join("\n")
    );
    for stamp in [Stamp::Start, Stamp::End] {
        let settings = Settings { stamp, ..accept() };
        let (summary, rows) = parse_with(text.as_bytes(), &settings).unwrap();
        assert_eq!(labels(&rows), ["ok"]);
        assert_eq!(summary.broken, 6);
    }
}

fn threaded(rows: &[(i64, i64, &str, &str, &str)]) -> (Summary, Vec<Owned>) {
    let mut text = "timeStamp,elapsed,label,threadName,responseMessage,success,URL\n".to_owned();
    for (at, elapsed, label, thread, message) in rows {
        let at = T + at;
        text.push_str(&format!(
            "{at},{elapsed},{label},{thread},{message},true,null\n"
        ));
    }
    parse(text)
}

#[test]
fn nested_rows() {
    let (summary, rows) = threaded(&[
        (0, 20, "a", "t1", "OK"),
        // Another thread's numbered label inside the same time.
        (1, 5, "a-0", "t2", "OK"),
        (0, 10, "a-0", "t1", "OK"),
        (0, 5, "a-0-0", "t1", "OK"),
        // Named by its address.
        (10, 10, "http://h.test/x", "t1", "OK"),
        // Ends after the request does, and the next one still follows it.
        (15, 10, "a-1", "t1", "OK"),
        (16, 2, "a-2", "t1", "OK"),
        // Starts when the request before it ends.
        (25, 0, "b", "t1", "OK"),
        // A transaction over one request, written after it.
        (25, 0, "T", "t1", "Number of samples in transaction : 1"),
    ]);
    assert_eq!(labels(&rows), ["a", "a-0", "b", "T"]);
    assert_eq!(summary.nested, 5);
}

#[test]
fn numbered_rows_that_are_requests_of_their_own() {
    for (second, why) in [
        ((20, 5, "a-0", "t", "OK"), "starts when the request ends"),
        ((21, 5, "a-0", "t", "OK"), "starts later"),
        ((5, 30, "a-1", "t", "OK"), "wrong number"),
        ((5, 30, "a-0", "u", "OK"), "another thread"),
    ] {
        let (summary, _) = threaded(&[(0, 20, "a", "t", "OK"), second]);
        assert_eq!((summary.rows, summary.nested), (2, 0), "{why}");
    }
}

#[test]
fn without_threads_only_names_count() {
    let text = format!(
        "timeStamp,elapsed,label,success,responseMessage\n\
         {T},20,a,true,OK\n{T},10,other,true,OK\n{T},10,a-0,true,OK\n"
    );
    let (summary, rows) = parse(text);
    // `other` overlaps, but may be another user's, and then takes the one slot.
    assert_eq!(labels(&rows), ["a", "other", "a-0"]);
    assert_eq!(summary.nested, 0);
}

#[test]
fn two_injectors_with_the_same_thread_names() {
    // Each row starts and ends inside the one before it, as merged injectors can.
    let (summary, rows) = threaded(&[
        (0, 100, "Search", "TG 1-1", "OK"),
        (10, 20, "Login", "TG 1-1", "OK"),
        (15, 5, "Search", "TG 1-1", "OK"),
        (40, 60, "Basket", "TG 1-1", "OK"),
    ]);
    assert_eq!(labels(&rows), ["Search", "Login", "Search", "Basket"]);
    assert_eq!(summary.nested, 0);
    // And each can end after it. `Login-0` isn't the last request's.
    let (summary, _) = threaded(&[
        (0, 100, "Login", "TG 1-1", "OK"),
        (10, 120, "Search", "TG 1-1", "OK"),
        (20, 130, "Login-0", "TG 1-1", "OK"),
    ]);
    assert_eq!((summary.rows, summary.nested), (3, 0));
}

#[test]
fn appended_results() {
    // JMeter adds to an existing file, header and all.
    let mut lines = vec![good("a"); 100];
    lines.push("timeStamp,elapsed,label,success".into());
    lines.push(good("b"));
    let (summary, rows) = parse(simple(
        &lines.iter().map(String::as_str).collect::<Vec<_>>(),
    ));
    assert_eq!(rows.len(), 101);
    assert_eq!((summary.broken, summary.broken_lines), (1, vec![102]));
}

fn comparable(rows: &[Owned]) -> Vec<(String, u8, Option<String>)> {
    let mut all: Vec<_> = rows
        .iter()
        .map(|r| (r.label.clone(), r.kind, r.thread.clone()))
        .collect();
    all.sort();
    all
}

#[test]
fn jmeter_files() {
    let (csv, csv_rows) = parse(samples::RESULTS);
    let (xml, xml_rows) = parse(samples::RESULTS_XML);
    // 122 samples, of which the 8 redirect steps are nested.
    assert_eq!((csv.rows, csv.nested, csv.broken), (114, 8, 0));
    assert_eq!((xml.rows, xml.nested, xml.broken), (114, 8, 0));
    assert_eq!(xml.layout, Layout::Xml);
    assert_eq!(csv.missing, []);
    assert_eq!(xml.missing, []);
    assert_eq!(comparable(&csv_rows), comparable(&xml_rows));
    let transactions = xml_rows.iter().filter(|r| r.kind == 1).count();
    assert_eq!(transactions, 32);

    let first = &xml_rows[0];
    assert_eq!((first.line, first.start), (3, 1_798_411_094_477));
    assert_eq!(
        first.url.as_deref(),
        Some("http://shop.example.test/warm-up")
    );
    assert_eq!(first.numbers, [155, 183, 1, 1, 29, 0, 20].map(Some));
    assert_eq!(first.failure, Some(String::new()));

    let (flat, _) = parse(samples::RESULTS_WITHOUT_SUBRESULTS);
    assert_eq!((flat.rows, flat.nested, flat.broken), (90, 0, 0));
}

#[test]
fn generated_runs() {
    for scenario in [Scenario::CleanRun, Scenario::LoginCascade] {
        let data = generate(scenario, 7).unwrap();
        let (summary, rows) = parse(&data.results);
        let mut reader = csv::Reader::from_reader(data.results.as_slice());
        let records: Vec<_> = reader.records().map(Result::unwrap).collect();
        assert_eq!(summary.rows, records.len() as u64);
        assert_eq!((summary.nested, summary.broken), (0, 0));
        for (row, record) in rows.iter().zip(&records) {
            let number = |i: usize| record[i].parse::<u64>().ok();
            assert_eq!(row.start, record[0].parse::<i64>().unwrap());
            assert_eq!(row.elapsed, record[1].parse::<i64>().unwrap());
            assert_eq!(row.label, record[2]);
            assert_eq!(row.code.as_deref(), Some(&record[3]));
            assert_eq!(row.message.as_deref(), Some(&record[4]));
            assert_eq!(row.thread.as_deref(), Some(&record[5]));
            assert_eq!(row.success, &record[7] == "true");
            assert_eq!(row.url.as_deref().unwrap_or("null"), &record[13]);
            assert_eq!(row.numbers, [9, 10, 11, 12, 14, 15, 16].map(number));
        }
    }
}

fn xml(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testResults version=\"1.2\">\n{body}</testResults>\n"
    )
}

fn sample(label: &str, message: &str, inside: &str) -> String {
    format!(
        "<sample t=\"5\" ts=\"{T}\" s=\"true\" lb=\"{label}\" rm=\"{message}\" tn=\"t\" dt=\"text\">\n{inside}</sample>\n"
    )
}

#[test]
fn xml_nesting_and_children() {
    let inner = sample("deep", "OK", "");
    let redirect = sample("a-0", "OK", &inner);
    let failed = "<assertionResult><name>n</name><failure>false</failure><error>false</error></assertionResult>\n\
        <assertionResult><failure>true</failure><failureMessage>got &lt;1&gt; &#x41;<![CDATA[&]]></failureMessage></assertionResult>\n\
        <assertionResult><error>true</error><failureMessage>second</failureMessage></assertionResult>\n\
        <responseData class=\"java.lang.String\">ignored &lt;sample/&gt;</responseData>\n\
        <java.net.URL>http://h.test/?a=1&amp;b=2</java.net.URL>\n";
    let request = sample("a &amp; b", "OK", &format!("{redirect}{failed}"));
    let transaction = sample("T", "Number of samples in transaction : 1", &request);
    let (summary, rows) = parse(xml(&transaction));
    assert_eq!(labels(&rows), ["T", "a & b"]);
    assert_eq!((summary.rows, summary.nested, summary.broken), (2, 2, 0));
    assert_eq!((rows[0].line, rows[1].line), (3, 4));
    assert_eq!(rows[1].failure.as_deref(), Some("got <1> A&"));
    assert_eq!(rows[1].url.as_deref(), Some("http://h.test/?a=1&b=2"));
    assert_eq!(rows[0].failure.as_deref(), Some(""));
}

#[test]
fn xml_refusals() {
    assert_eq!(fails("<jmeterTestPlan/>"), Error::NotAJtl { line: 1 });
    assert_eq!(
        fails(
            "<?xml version=\"1.0\"?>\n<!DOCTYPE testResults [<!ENTITY a \"b\">]>\n<testResults/>"
        ),
        Error::Doctype { line: 2 }
    );
    assert_eq!(
        fails(xml("<sample t=\"1\" s=\"true\" lb=\"a\"/>\n")),
        Error::MissingColumn {
            line: 3,
            column: Column::Time
        }
    );
    let settings = Settings {
        limits: Limits {
            depth: 5,
            value_bytes: 1000,
            ..Limits::JTL
        },
        ..Settings::default()
    };
    let deep = xml(&sample("a", "OK", &"<x>".repeat(20)));
    assert!(matches!(
        parse_with(deep.as_bytes(), &settings).unwrap_err(),
        Error::TooDeep { limit: 5, .. }
    ));
    let long = "y".repeat(2000);
    for body in [
        sample(&long, "OK", ""),
        sample("a", "OK", &format!("<responseData>{long}</responseData>\n")),
        sample("a", "OK", &format!("<!--{long}-->\n")),
        // Small pieces that add up.
        sample(
            "a",
            "OK",
            &format!("<java.net.URL>{}</java.net.URL>\n", "&amp;".repeat(1500)),
        ),
        sample("a", "OK", &sample("b", "OK", "").repeat(600)),
    ] {
        assert!(matches!(
            parse_with(xml(&body).as_bytes(), &settings).unwrap_err(),
            Error::ValueTooLong { limit: 1000, .. }
        ));
    }
}

#[test]
fn xml_broken_and_cut_off() {
    let a = sample("a", "OK", "");
    let b = sample("b", "OK", "");
    let missing = "<sample t=\"1\" s=\"true\" lb=\"x\"/>\n";
    let (summary, rows) =
        parse_with(xml(&format!("{a}{missing}{b}")).as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["a", "b"]);
    assert_eq!((summary.broken, summary.broken_lines), (1, vec![5]));

    // Malformed in the middle: reading goes on at the next sample.
    let bad = "<sample t=\"1\" lb=\"x\">\n  </nonsense>\n";
    let (summary, rows) =
        parse_with(xml(&format!("{a}{bad}{b}{a}")).as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["a", "b", "a"]);
    assert_eq!((summary.broken, summary.cut_off), (1, false));
    assert_eq!(rows[1].line, 7);

    // A quote that never closes costs one sample.
    let unclosed = a.replace("lb=\"a\"", "lb=\"a");
    let (summary, rows) =
        parse_with(xml(&format!("{b}{unclosed}{a}{b}")).as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["b", "a", "b"]);
    assert_eq!((summary.broken, summary.broken_lines), (1, vec![5]));

    // JMeter was killed, then added a second run to the same file.
    for (end, broken) in [
        ("", 0),
        ("<sample t=\"5\" ts=\"17725", 1),
        (
            "<sample t=\"5\" ts=\"1772528400000\" s=\"true\" lb=\"c\">\n",
            1,
        ),
    ] {
        let first = format!("<testResults version=\"1.2\">\n{a}{end}");
        let both = format!("{first}\n{}", xml(&b));
        let (summary, rows) = parse_with(both.as_bytes(), &accept()).unwrap();
        assert_eq!(labels(&rows), ["a", "b"], "{end}");
        assert_eq!((summary.broken, summary.cut_off), (broken, false), "{end}");
    }

    // JMeter was killed between two samples.
    let open = format!("<testResults version=\"1.2\">\n{a}{b}");
    let (summary, rows) = parse(&open);
    assert_eq!((rows.len(), summary.broken, summary.cut_off), (2, 0, false));

    // And in the middle of one.
    for end in [
        "<sample t=\"5\" ts=\"17725",
        "<sample t=\"5\" ts=\"1772528400000\" s=\"true\" lb=\"c\">\n<java.net.URL>http",
        "<sample t=\"5\" ts=\"1772528400000\" s=\"true\" lb=\"c\">\n",
    ] {
        let (summary, rows) = parse(format!("{open}{end}"));
        assert_eq!(labels(&rows), ["a", "b"], "{end}");
        assert_eq!((summary.broken, summary.cut_off), (1, true), "{end}");
    }

    // The samples closed inside a cut one are whole.
    let cut = format!(
        "{open}<sample t=\"5\" ts=\"{T}\" s=\"true\" lb=\"T\" rm=\"Number of samples in transaction : 1\">\n{a}"
    );
    let (summary, rows) = parse(cut);
    assert_eq!(labels(&rows), ["a", "b", "a"]);
    assert_eq!((summary.broken, summary.cut_off), (1, true));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn any_bytes_give_an_answer(bytes in proptest::collection::vec(any::<u8>(), 0..2000)) {
        let _ = parse_with(&bytes, &accept());
    }

    #[test]
    fn any_damage_gives_an_answer(
        parts in proptest::collection::vec(
            prop_oneof![
                Just("\"".to_owned()), Just(",".to_owned()), Just("\n".to_owned()),
                Just("<".to_owned()), Just(">".to_owned()), Just("&".to_owned()),
                Just("</sample>".to_owned()), Just("\n<sample ".to_owned()),
                Just("t=\"1\" ".to_owned()), Just("/".to_owned()),
                Just(format!("{T},5,a,true\n")), Just(sample("a", "OK", "")),
                "[ -~]{0,8}",
            ],
            0..60,
        ),
        as_xml in any::<bool>(),
    ) {
        let start = if as_xml {
            "<testResults>\n".to_owned()
        } else {
            simple(&[])
        };
        let _ = parse_with(format!("{start}{}", parts.concat()).as_bytes(), &accept());
    }

    #[test]
    fn written_rows_read_back(
        rows in proptest::collection::vec(
            ("[a-z ,;\"\r\né]{0,12}", 0u32..100_000, any::<bool>(), "[a-z\",\n]{0,12}"),
            1..20,
        ),
    ) {
        let mut writer = csv::Writer::from_writer(Vec::new());
        writer
            .write_record(["timeStamp", "elapsed", "label", "success", "failureMessage"])
            .unwrap();
        for (label, elapsed, success, failure) in &rows {
            writer
                .write_record([&T.to_string(), &elapsed.to_string(), label, &success.to_string(), failure])
                .unwrap();
        }
        let (summary, read) = parse(writer.into_inner().unwrap());
        prop_assert_eq!(summary.broken, 0);
        prop_assert_eq!(read.len(), rows.len());
        for (row, (label, elapsed, success, failure)) in read.iter().zip(&rows) {
            prop_assert_eq!(&row.label, label);
            prop_assert_eq!(row.elapsed, i64::from(*elapsed));
            prop_assert_eq!(row.success, *success);
            prop_assert_eq!(row.failure.as_ref(), Some(failure));
        }
    }
}

#[test]
fn numbered_rows_come_in_order_from_zero() {
    let steps = ["Step", "Step-1", "Step-2"].map(|label| (0, 0, label, "t", "OK"));
    let (summary, rows) = threaded(&steps);
    assert_eq!(labels(&rows), ["Step", "Step-1", "Step-2"]);
    assert_eq!(summary.nested, 0);

    let labelled = ["a", "a-0", "a-0-0", "a-0-1", "a-1", "a-1-0", "a-3", "a-2"];
    let (summary, rows) = threaded(&labelled.map(|label| (0, 0, label, "t", "OK")));
    // `a-3` skips one, so it is a request, and `a-2` isn't its sub-result.
    assert_eq!(labels(&rows), ["a", "a-3", "a-2"]);
    assert_eq!(summary.nested, 5);
}

#[test]
fn rows_named_by_address_follow_their_request() {
    let (_, rows) = threaded(&[
        (0, 100, "page", "t", "OK"),
        (0, 10, "http://h.test/1", "t", "OK"),
        (10, 10, "http://h.test/2", "t", "OK"),
        (20, 10, "other", "t", "OK"),
        // Not directly after `page` any more, and `other` ends too early for it.
        (30, 10, "http://h.test/3", "t", "OK"),
        // Its parent is named by its address, so this is a request of its own.
        (31, 5, "http://h.test/4", "t", "OK"),
    ]);
    assert_eq!(
        labels(&rows),
        ["page", "other", "http://h.test/3", "http://h.test/4"]
    );
}

#[test]
fn whole_seconds() {
    let header = "timeStamp;elapsed;label;success;threadName;responseMessage";
    let file = |at: &str| {
        format!(
            "{header}\n\
             {at};1500;a;true;t;OK\n{at};1600;a-0;true;t;OK\n{at};100;http://h.test/;true;t;OK\n"
        )
    };
    // Cut to the second, a sub-result may seem to end late. Addresses say too little.
    let (summary, rows) = parse(file("2026-03-04 05:00:00"));
    assert_eq!(labels(&rows), ["a", "http://h.test/"]);
    assert_eq!(summary.nested, 1);
    let (_, rows) = parse(file("2026-03-04 05:00:00.000"));
    assert_eq!(labels(&rows), ["a"]);
    // It may seem to start late too.
    let late = |fraction: &str| {
        format!(
            "{header}\n2026-03-04 05:00:00{fraction};900;a;true;t;OK\n\
             2026-03-04 05:00:01{fraction};200;a-0;true;t;OK\n"
        )
    };
    let (_, rows) = parse(late(""));
    assert_eq!(labels(&rows), ["a"]);
    let (_, rows) = parse(late(".000"));
    assert_eq!(labels(&rows), ["a", "a-0"]);
}

#[test]
fn long_names_are_not_remembered() {
    let long = "x".repeat(1001);
    let child = format!("{long}-0");
    for (label, child, thread) in [(long.as_str(), child.as_str(), "t"), ("a", "a-0", &long)] {
        let (summary, _) = threaded(&[(0, 9, label, thread, "OK"), (0, 9, child, thread, "OK")]);
        assert_eq!((summary.rows, summary.nested), (2, 0));
    }
}

#[test]
fn no_header_with_other_columns_among_the_last() {
    let text = format!(
        "{T},38,a,200,OK,G 1-1,text,true,,155,183,1,2,http://h.test/,35,1,0,host,3,25\n\
         {T},39,b,200,OK,G 1-1,text,true,,155,183,1,2,http://h.test/,36,1,0,host,4,26\n"
    );
    let (summary, rows) = parse(text);
    assert_eq!(
        summary.missing,
        [Column::Latency, Column::Idle, Column::Connect]
    );
    assert_eq!(rows[0].numbers[4..], [None; 3]);
}

#[test]
fn cut_inside_a_long_message() {
    let good = good("a");
    let mut text = simple(&vec![good.as_str(); 500]);
    text.push_str(&format!("{T},5,\"b\n"));
    text.push_str(&"  at frame(File:1)\n".repeat(18));
    text.push_str("  at fra");
    let (summary, rows) = parse(text);
    assert_eq!(rows.len(), 500);
    assert_eq!((summary.broken, summary.cut_off), (1, true));
    assert_eq!(summary.broken_lines, [502]);
}

#[test]
fn a_file_that_keeps_failing_retries_less() {
    let long = format!("{T},5,\"{}\nz\",true", "y".repeat(70_000));
    let (_, rows) = parse(simple(&[&long]));
    assert_eq!(rows.len(), 1);

    let (open, good) = (format!("{T},5,\"b,true"), good("a"));
    let mut lines = Vec::new();
    for _ in 0..100 {
        lines.extend([open.as_str(), good.as_str()]);
    }
    lines.push(&long);
    let (summary, rows) = parse_with(simple(&lines).as_bytes(), &accept()).unwrap();
    assert_eq!((rows.len(), summary.broken), (100, 102));
}

#[test]
fn two_digit_dates() {
    let none = Settings::default();
    for value in ["26/03/27 05:00", "25/04/26 05:00", "03/04/26 05:00"] {
        assert_eq!(
            times(&[value], &none).unwrap_err(),
            Error::AmbiguousDate { line: 2 }
        );
    }
    for (order, expected) in [
        (DateOrder::YearFirst, "2026-03-27T05:00:00Z"),
        (DateOrder::DayFirst, "2027-03-26T05:00:00Z"),
    ] {
        let settings = Settings {
            date_order: Some(order),
            ..Settings::default()
        };
        assert_eq!(times(&["26/03/27 05:00"], &settings).unwrap().1, [expected]);
    }
    let (summary, starts) = times(&["03/27/26 05:00"], &none).unwrap();
    assert_eq!(summary.time, TimeFormat::Text(DateOrder::MonthFirst));
    assert_eq!(starts, ["2026-03-27T05:00:00Z"]);
}

#[test]
fn averages_are_refused() {
    let csv = |count: &str| {
        format!(
            "timeStamp,elapsed,label,success,SampleCount\n{T},5,a,true,1\n{T},5,a,true,{count}\n"
        )
    };
    assert_eq!(parse(csv("0")).1.len(), 2);
    assert_eq!(fails(csv("2")), Error::Averages { line: 3 });

    let counted = |count: &str| {
        xml(&format!(
            "<sample t=\"5\" ts=\"{T}\" s=\"true\" lb=\"a\" sc=\"{count}\"/>\n"
        ))
    };
    assert_eq!(parse(counted("1")).1.len(), 1);
    assert_eq!(fails(counted("7")), Error::Averages { line: 3 });
}

#[test]
fn other_delimiters() {
    for delimiter in [':', '^', '~', '#'] {
        for header in [true, false] {
            let names = if header {
                "timeStamp,elapsed,label,success\n"
            } else {
                ""
            };
            let text = format!("{names}{T},5,a,true\n{T},6,b,false\n")
                .replace(',', &delimiter.to_string());
            let (summary, rows) = parse(text);
            assert_eq!(summary.layout, Layout::Csv { delimiter, header });
            assert_eq!(labels(&rows), ["a", "b"]);
        }
    }
}

#[test]
fn a_tag_that_never_closes() {
    let a = sample("a", "OK", "");
    // With and without line breaks, and the next sample right against it.
    for bad in ["<sample t=\"1\" lb=\"x\"\n", "<sample t=\"1\" lb=\"x"] {
        let file = xml(&format!("{a}{bad}{a}{a}"));
        for file in [file.clone(), file.replace('\n', "")] {
            let (summary, rows) = parse_with(file.as_bytes(), &accept()).unwrap();
            assert_eq!(rows.len(), 3, "{file}");
            assert_eq!(summary.broken, 1, "{file}");
        }
    }
}

#[test]
fn samples_after_the_end_of_the_results() {
    let text = format!("{}{}", xml(&sample("a", "OK", "")), sample("b", "OK", ""));
    let (summary, rows) = parse(text);
    assert_eq!(labels(&rows), ["a", "b"]);
    assert_eq!(summary.broken, 0);
}

#[test]
fn samples_inside_something_unknown_are_counted() {
    let (a, b) = (sample("a", "OK", ""), sample("b", "OK", ""));
    for (body, rows, broken) in [
        (format!("{a}<x>\n{b}{b}</x>\n{a}"), 2, 2),
        // Never closed, so everything after it is inside, and its own damage counts once.
        (format!("{a}<x>\n{b}{b}{b}"), 1, 4),
    ] {
        let (summary, _) = parse_with(xml(&body).as_bytes(), &accept()).unwrap();
        assert_eq!((summary.rows, summary.broken), (rows, broken), "{body}");
        assert_eq!(summary.nested, 0);
    }
}

#[test]
fn damage_right_after_a_tag_opens_costs_one_sample() {
    let good = sample("a", "OK", "");
    let bad = good.replacen("sample t=\"5\"", "\"", 1);
    let text = xml(&format!("{good}{bad}{}", good.repeat(400)));
    let (summary, _) = parse_with(text.as_bytes(), &accept()).unwrap();
    assert_eq!((summary.rows, summary.cut_off), (401, false));
    assert_eq!(summary.broken, 1);
}

#[test]
fn two_samples_run_together_are_broken() {
    let good = sample("a", "OK", "");
    let merged = good.replacen("dt=\"text\"", "dt=\"te\" lb=\"b\" rm=\"OK\"", 1);
    let text = xml(&format!("{good}{merged}{good}"));
    let (summary, rows) = parse_with(text.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["a", "a"]);
    assert_eq!(summary.broken, 1);
}

#[test]
fn a_garbled_first_sample_is_only_broken() {
    let good = sample("a", "OK", "");
    for bad in [
        good.replace("s=\"true\"", "s=true"),
        good.replace("lb=\"a\"", "lb=\"&nothing;\""),
    ] {
        let text = xml(&format!("{bad}{good}"));
        let (summary, _) = parse_with(text.as_bytes(), &accept()).unwrap();
        assert_eq!((summary.rows, summary.broken), (1, 1), "{bad}");
        // The first one that can be read still has to hold every required column.
        let text = xml(&format!("{bad}{}", good.replace("s=\"true\"", "")));
        assert!(matches!(
            parse_with(text.as_bytes(), &accept()).unwrap_err(),
            Error::MissingColumn {
                column: Column::Success,
                ..
            }
        ));
    }
}

#[test]
fn sub_results_of_a_broken_request_are_nested() {
    let request = sample("a", "OK", &sample("a-0", "OK", ""));
    let text = xml(&request.replacen("t=\"5\"", "t=\"x\"", 1));
    let text = text.replacen(
        "<testResults version=\"1.2\">\n",
        &format!("<testResults version=\"1.2\">\n{}", sample("b", "OK", "")),
        1,
    );
    let (summary, rows) = parse_with(text.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["b"]);
    assert_eq!((summary.nested, summary.broken), (1, 1));
}

#[test]
fn many_runs_in_one_file() {
    let runs = 2_000;
    let one = format!("<testResults version=\"1.2\">\n{}", sample("a", "OK", ""));
    let (summary, _) = parse(one.repeat(runs));
    assert_eq!((summary.rows, summary.broken), (runs as u64, 0));
}

#[test]
fn results_without_samples() {
    assert_eq!(parse(xml("")).0.rows, 0);
    assert_eq!(parse("<testResults/>").0.rows, 0);
    let old = xml("<sampleResult timeStamp=\"1\" label=\"a\"/>\n");
    assert_eq!(fails(old), Error::NotAJtl { line: 3 });
}

#[test]
fn forbidden_character_references() {
    let inside = "<java.net.URL>http://h.test/&#x1;&#65;</java.net.URL>\n";
    let (summary, rows) = parse(xml(&sample("a&#x0;b&#xD800;&#x41;&amp;", "OK", inside)));
    assert_eq!(summary.broken, 0);
    assert_eq!(rows[0].label, "a\u{fffd}b\u{fffd}A&");
    assert_eq!(rows[0].url.as_deref(), Some("http://h.test/\u{fffd}A"));
}

#[test]
fn too_many_nested_samples() {
    let child = format!("<sample t=\"1\" ts=\"{T}\" s=\"true\" lb=\"c\"/>");
    let file = xml(&sample("a", "OK", &child.repeat(100_001)));
    assert_eq!(fails(file), Error::TooManyElements { limit: 100_000 });
}

/// A request on thread `t` at `T + at`, with what is inside it.
fn timed(at: i64, elapsed: i64, label: &str, inside: &str) -> String {
    format!(
        "<httpSample t=\"{elapsed}\" ts=\"{}\" s=\"true\" lb=\"{label}\" rm=\"OK\" tn=\"t\" dt=\"text\">\n{inside}</httpSample>\n",
        T + at
    )
}

#[test]
fn a_cut_inside_a_child_costs_one_sample() {
    let after = timed(10, 5, "b", "").repeat(3);
    for cut in [
        "<java.net.URL>http://h/",
        "<responseData class=\"java.lang.String\">abc",
        "<assertionResult><name>a",
        "<assertionResult><failureMessage>x",
    ] {
        let whole = timed(0, 5, "a", "");
        let broken = format!("<httpSample t=\"5\" ts=\"{T}\" s=\"true\" lb=\"c\">\n{cut}\n");
        let empty = format!("<sample t=\"5\" ts=\"{T}\" s=\"true\" lb=\"e\"/>\n");
        for next in [&after, &empty.repeat(3)] {
            let file = xml(&format!("{whole}{broken}{next}"));
            let (summary, rows) = parse_with(file.as_bytes(), &accept()).unwrap();
            assert_eq!(rows.len(), 4, "{file}");
            assert_eq!((summary.broken, summary.nested), (1, 0), "{file}");
        }
    }
}

#[test]
fn a_cut_end_tag_keeps_the_next_sample() {
    let a = timed(0, 5, "a", "");
    let cut = a.replace("</httpSample>", "</httpSample");
    let next = [timed(10, 5, "b", ""), timed(20, 5, "c", "")];
    let file = xml(&format!("{a}{cut}{}{}", next[0], next[1]));
    let (summary, rows) = parse_with(file.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["a", "b", "c"]);
    assert_eq!(summary.broken, 1);
}

#[test]
fn sub_results_stay_nested_after_a_garbled_one() {
    let child = |at, label| timed(at, 10, label, "");
    let garbled = "<httpSample t=\"1\" lb=\"x\n</httpSample>\n";
    let inside = format!(
        "{}{garbled}{}{}",
        child(0, "a-0"),
        child(20, "a-2"),
        child(30, "a-3")
    );
    let request = timed(0, 100, "a", &inside);
    let file = xml(&format!("{request}{}", child(100, "b")));
    let (summary, rows) = parse_with(file.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["b"]);
    assert_eq!((summary.nested, summary.broken), (3, 1));

    // The request's end is lost too: only its time says what was inside it.
    let lost = format!(
        "<httpSample t=\"100\" ts=\"{T}\" s=\"true\" lb=\"a\" rm=\"OK\" tn=\"t\">\n{garbled}"
    );
    let other = timed(50, 5, "other", "").replace("tn=\"t\"", "tn=\"u\"");
    let file = xml(&format!(
        "{lost}{}{other}{}{}",
        child(20, "a-1"),
        child(100, "b"),
        // Inside the time, but the thread had moved on.
        child(40, "c")
    ));
    let (summary, rows) = parse_with(file.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["other", "b", "c"]);
    assert_eq!((summary.nested, summary.broken), (1, 1));

    // Once the request has ended, its time holds nothing.
    let file = xml(&format!(
        "{}{}",
        timed(0, 100, "a", garbled.trim_end_matches("</httpSample>\n")),
        child(10, "d")
    ));
    let file = file.replace(
        "lb=\"x\n</httpSample>",
        &format!("lb=\"x\n{}</httpSample>", child(1, "a-1")),
    );
    let (_, rows) = parse_with(file.as_bytes(), &accept()).unwrap();
    assert_eq!(labels(&rows), ["d"]);
}

#[test]
fn a_stray_quote_does_not_hide_damage() {
    let good = good("a");
    let mut lines = vec![good.clone(); 300];
    lines.push(format!("{T},5,\"b,true"));
    lines.extend(vec![format!("{good},more"); 2000]);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert_eq!(
        fails(simple(&lines)),
        Error::TooManyBroken {
            broken: 2001,
            total: 2301,
            first: 302
        }
    );
    // Lines too short for a row, but each with a time.
    let short = format!("{T},5");
    let text = simple(&[&format!("{T},5,\"b"), &short, &short]);
    let (summary, _) = parse_with(text.as_bytes(), &accept()).unwrap();
    assert_eq!(summary.broken, 3);
}

#[test]
fn only_a_column_that_jmeter_never_writes_is_recorded() {
    let recorded = |text: &str| {
        let mut found = Vec::new();
        let each = |row: &Row| {
            found.push(
                row.recorded
                    .map(|one| (one.column.to_owned(), one.value.to_owned())),
            );
        };
        read(Cursor::new(text.as_bytes()), &Settings::default(), each).expect("the file is read");
        found
    };
    let plain = simple(&[&good("Home"), &good("Cart")]);
    assert_eq!(recorded(&plain), [None, None]);
    let own = "timeStamp,elapsed,label,success,SampleCount,Encoding,label\n\
        1772528400000,10,Home,true,1,UTF-8,Home\n";
    assert_eq!(recorded(own), [None]);
    let pod = "timeStamp,elapsed,label,success,apiKey,\"pod\"\n\
        1772528400000,10,Home,true,planted,app-7f\n";
    let expected = ("pod".to_owned(), "app-7f".to_owned());
    assert_eq!(recorded(pod), [Some(expected)]);
}
