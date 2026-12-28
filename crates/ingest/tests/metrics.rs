//! Reading metrics. Expected values are written by hand, or counted from the text of the file.

use std::io::Cursor;

use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};
use redthread_ingest::jtl::{DateOrder, Settings};
use redthread_ingest::metrics::{Summary, read};
use redthread_ingest::{Error, Limits};
use redthread_testgen::{Scenario, generate};

type Rows = Vec<(Timestamp, Vec<Option<f64>>)>;

fn settings() -> Settings {
    Settings {
        limits: Limits::METRICS,
        ..Settings::default()
    }
}

fn read_with(data: &[u8], settings: &Settings) -> Result<(Summary, Rows), Error> {
    let mut rows = Vec::new();
    let summary = read(Cursor::new(data), settings, |at, values| {
        rows.push((at, values.to_vec()));
    })?;
    Ok((summary, rows))
}

fn names(summary: &Summary) -> Vec<&str> {
    let names = summary.columns.iter().map(|(_, name)| name.as_str());
    names.collect()
}

#[test]
fn the_metrics_of_testgen_give_their_three_curves() {
    let data = generate(Scenario::PoolSaturation, 1).unwrap();
    let zoned = Settings {
        zone: Some(TimeZone::fixed(Offset::from_hours(1).unwrap())),
        ..settings()
    };
    let (summary, rows) = read_with(&data.metrics, &zoned).unwrap();
    assert_eq!(
        names(&summary),
        ["app_cpu_percent", "app_heap_mb", "db_pool_active"]
    );
    assert_eq!((summary.rows, summary.broken), (121, 0));
    assert!(summary.without_zone);
    let mut reader = csv::Reader::from_reader(data.metrics.as_slice());
    let written: Vec<Vec<f64>> = reader
        .records()
        .map(|row| {
            let row = row.unwrap();
            (1..=3).map(|place| row[place].parse().unwrap()).collect()
        })
        .collect();
    for place in 0..3 {
        let curve = |rows: &[Vec<f64>]| {
            let values: Vec<f64> = rows.iter().map(|row| row[place]).collect();
            let most = values.iter().copied().fold(f64::MIN, f64::max);
            (values[0], values[values.len() - 1], most)
        };
        let found: Vec<Vec<f64>> = rows
            .iter()
            .map(|(_, values)| values.iter().map(|value| value.unwrap()).collect())
            .collect();
        assert_eq!(curve(&found), curve(&written));
    }
    // The pool is full to the end.
    assert_eq!(rows[120].1[2], Some(20.0));
    assert_eq!(summary.first, Some(rows[0].0));
    assert_eq!(
        rows[120].0.duration_since(rows[0].0).as_secs(),
        1200,
        "20 minutes"
    );
}

#[test]
fn a_zone_only_counts_for_times_without_one() {
    let zone = Settings {
        zone: Some(TimeZone::fixed(Offset::from_hours(2).unwrap())),
        ..settings()
    };
    let (own, rows) = read_with(b"time,cpu\n2026-03-03T09:00:00Z,1\n", &zone).unwrap();
    assert!(!own.without_zone);
    assert_eq!(rows[0].0.to_string(), "2026-03-03T09:00:00Z");
    let (none, rows) = read_with(b"time,cpu\n2026-03-03 09:00:00,1\n", &zone).unwrap();
    assert!(none.without_zone);
    assert_eq!(rows[0].0.to_string(), "2026-03-03T07:00:00Z");
    let (guessed, rows) = read_with(b"time,cpu\n2026-03-03 09:00:00,1\n", &settings()).unwrap();
    assert!(guessed.without_zone);
    assert_eq!(rows[0].0.to_string(), "2026-03-03T09:00:00Z");
}

#[test]
fn other_ways_to_write_them() {
    let text = "host;Time;CPU;Heap;CPU\n\
        web;03.04.2026 09:00:00;1,5;;7\n\
        web;03.04.2026 09:00:10;2,5;400;8\n";
    let day_first = Settings {
        date_order: Some(DateOrder::DayFirst),
        ..settings()
    };
    let (summary, rows) = read_with(text.as_bytes(), &day_first).unwrap();
    assert_eq!(names(&summary), ["CPU", "Heap", "CPU (2)"]);
    assert_eq!(rows[0].0.to_string(), "2026-04-03T09:00:00Z");
    assert_eq!(rows[0].1, [Some(1.5), None, Some(7.0)]);
    assert_eq!(rows[1].1, [Some(2.5), Some(400.0), Some(8.0)]);
    assert_eq!(
        read_with(text.as_bytes(), &settings()),
        Err(Error::AmbiguousDate { line: 2 })
    );
}

#[test]
fn a_column_can_start_empty() {
    let mut text = "time,errors,note,cpu\n".to_owned();
    for row in 0..300 {
        let errors = if row < 250 { "" } else { "4" };
        text += &format!(
            "2026-03-03 09:{:02}:{:02},{errors},,1\n",
            row / 60,
            row % 60
        );
    }
    let (summary, rows) = read_with(text.as_bytes(), &settings()).unwrap();
    assert_eq!(names(&summary), ["errors", "cpu"]);
    let errors = summary.columns[0].0;
    assert_eq!(
        (rows[249].1[errors], rows[250].1[errors]),
        (None, Some(4.0))
    );
}

#[test]
fn what_is_refused() {
    let refused = |text: &str| read_with(text.as_bytes(), &settings()).unwrap_err();
    assert_eq!(refused("name,cpu\nweb,1\n"), Error::NoTimes);
    assert_eq!(
        refused("time,host\n2026-03-03 09:00:00,web\n"),
        Error::NoNumbers
    );
    let results = generate(Scenario::CleanRun, 1).unwrap().results;
    assert_eq!(
        read_with(&results, &settings()).unwrap_err(),
        Error::JmeterResults
    );
    assert!(Error::JmeterResults.to_string().contains(".jtl"));
    assert!(Error::NoTimes.to_string().contains("times"));
}
