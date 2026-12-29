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

/// Each curve with its name and values, in the order of the file.
fn curves(data: &[u8]) -> Vec<(String, Vec<Option<f64>>)> {
    let (summary, rows) = read_with(data, &settings()).expect("the file is read");
    let columns = summary.columns.into_iter();
    let curve = |(place, name): (usize, String)| {
        let values = rows.iter().map(|(_, values)| values[place]);
        // Without what doubles make of a decimal number.
        let round = |value: f64| (value * 1e6).round() / 1e6;
        (name, values.map(|value| value.map(round)).collect())
    };
    columns.map(curve).collect()
}

fn curve(name: &str, values: &[f64]) -> (String, Vec<Option<f64>>) {
    (name.to_owned(), values.iter().copied().map(Some).collect())
}

#[test]
fn values_with_units_are_turned_into_one() {
    let text = "\"Time\",\"CPU\",\"Heap\",\"Answer\",\"Load\",\"Requests\"\r\n\
        2026-03-03 09:00:00,12.3%,512 MiB,250 ms,1.5,900\r\n\
        2026-03-03 09:00:10,45%,1.50 GiB,1.20 s,2,1.20 K\r\n\
        2026-03-03 09:00:20,0%,0 B,0 ns,0,0\r\n";
    assert_eq!(
        curves(text.as_bytes()),
        [
            curve("CPU (%)", &[12.3, 45.0, 0.0]),
            curve("Heap (MiB)", &[512.0, 1_536.0, 0.0]),
            curve("Answer (ms)", &[250.0, 1_200.0, 0.0]),
            curve("Load", &[1.5, 2.0, 0.0]),
            curve("Requests", &[900.0, 1_200.0, 0.0]),
        ]
    );
}

#[test]
fn a_file_from_dynatrace_has_its_units_right_behind_the_numbers() {
    let text = "\u{feff}Date,Heap of the shop,\"CPU, all\",Busy,Pauses,Objects\r\n\
        2026-03-03 09:00,512MiB,250mCores,1.5%,0.5s,900k\r\n\
        2026-03-03 09:01,1.5GiB,1.25Cores,2%,1 min 11.1 s,2.5M\r\n\
        2026-03-03 09:02,\"1,016MiB\",0mCores,0%,1s,1.5G";
    assert_eq!(
        curves(text.as_bytes()),
        [
            curve("Heap of the shop (MiB)", &[512.0, 1_536.0, 1_016.0]),
            curve("CPU, all (Cores)", &[0.25, 1.25, 0.0]),
            curve("Busy (%)", &[1.5, 2.0, 0.0]),
            curve("Pauses (ms)", &[500.0, 71_100.0, 1_000.0]),
            curve("Objects", &[9e5, 2.5e6, 1.5e9]),
        ]
    );
}

#[test]
fn thousands_of_a_unit_are_counted() {
    let text = "Time,Rate\n\
        2026-03-03 09:00:00,950 req/s\n\
        2026-03-03 09:00:10,1.20K req/s\n\
        2026-03-03 09:00:20,3M req/s\n";
    let wanted = curve("Rate (req/s)", &[950.0, 1_200.0, 3_000_000.0]);
    assert_eq!(curves(text.as_bytes()), [wanted]);
}

#[test]
fn classes_of_answers_are_series() {
    let text = "Time,code,Value\n\
        2026-03-03 09:00:00,2xx,120\n\
        2026-03-03 09:00:00,5xx,3\n\
        2026-03-03 09:00:10,2xx,110\n\
        2026-03-03 09:00:10,5xx,4\n";
    let wanted = [
        ("2xx".to_owned(), vec![Some(120.0), None, Some(110.0), None]),
        ("5xx".to_owned(), vec![None, Some(3.0), None, Some(4.0)]),
    ];
    assert_eq!(curves(text.as_bytes()), wanted);
}

#[test]
fn a_value_with_another_unit_is_left_out() {
    let text = "Time,Rate,State\n\
        2026-03-03 09:00:00,3 req/s,200 OK then\n\
        2026-03-03 09:00:10,4 MiB,503 Service Unavailable\n\
        2026-03-03 09:00:20,5,200 OK then\n\
        2026-03-03 09:00:30,0,200 OK then\n";
    let wanted = vec![Some(3.0), None, None, Some(0.0)];
    assert_eq!(
        curves(text.as_bytes()),
        [("Rate (req/s)".to_owned(), wanted)]
    );
}

#[test]
fn series_joined_by_time_keep_their_gaps() {
    let text = "Time,web-1,web-2\n\
        2026-03-03 09:00:00,10%,\n\
        2026-03-03 09:00:10,,20%\n\
        2026-03-03 09:00:20,30%,40%\n";
    assert_eq!(
        curves(text.as_bytes()),
        [
            ("web-1 (%)".to_owned(), vec![Some(10.0), None, Some(30.0)]),
            ("web-2 (%)".to_owned(), vec![None, Some(20.0), Some(40.0)]),
        ]
    );
}

#[test]
fn every_way_to_save_the_same_numbers_gives_the_same_curves() {
    let plain = "Time,CPU,Heap\n\
        2026-03-03 09:00:00,1.5,400\n\
        2026-03-03 09:00:10,2.5,500\n";
    let wanted = curves(plain.as_bytes());
    let commas = plain.replace(',', ";").replace('.', ",");
    let excel = plain.replace(',', "\t").replace('\n', "\r\n");
    let excel = format!("\u{feff}{excel}");
    let excel: Vec<u8> = excel.encode_utf16().flat_map(u16::to_le_bytes).collect();
    for data in [
        commas.clone().into_bytes(),
        format!("sep=,\r\n{plain}").into_bytes(),
        format!("sep=;\n{commas}").into_bytes(),
        excel,
    ] {
        assert_eq!(curves(&data), wanted);
    }
}

fn at(second: usize) -> String {
    format!("2026-03-03 09:{:02}:{:02}", second / 60, second % 60)
}

#[test]
fn each_value_in_a_row_of_its_own_gives_a_curve_for_each_host() {
    let row = |second, host: &str, value| format!("{},eu,{host},{value}\n", at(second));
    let rows = |host, first| (0..250).map(move |second| row(second, host, first + second));
    let by_host: String = rows("web-1", 0).chain(rows("web-2", 1_000)).collect();
    let by_time = (0..250).flat_map(|at| [row(at, "web-2", 1_000 + at), row(at, "web-1", at)]);
    for rows in [by_host, by_time.collect()] {
        let text = format!("Time,region,host,Value\n{rows}");
        let found = curves(text.as_bytes());
        let found: Vec<(&str, Vec<f64>)> = found
            .iter()
            .map(|(name, values)| (name.as_str(), values.iter().copied().flatten().collect()))
            .collect();
        let from = |first: u32| (first..first + 250).map(f64::from).collect();
        assert_eq!(found, [("web-1", from(0)), ("web-2", from(1_000))]);
    }
}

#[test]
fn each_metric_in_such_a_file_has_its_own_unit() {
    let text = "Time,Metric,Value,Limit\n\
        2026-03-03 09:00:00,CPU,10%,80%\n\
        2026-03-03 09:00:00,Heap,1 GiB,2 GiB\n\
        2026-03-03 09:00:10,CPU,20%,80%\n\
        2026-03-03 09:00:10,Heap,512 MiB,2 GiB\n";
    let values = |all: [Option<f64>; 4]| all.to_vec();
    let (cpu, heap) = (Some(80.0), Some(2_048.0));
    assert_eq!(
        curves(text.as_bytes()),
        [
            (
                "CPU / Value (%)".to_owned(),
                values([Some(10.0), None, Some(20.0), None])
            ),
            ("CPU / Limit (%)".to_owned(), values([cpu, None, cpu, None])),
            (
                "Heap / Value (MiB)".to_owned(),
                values([None, Some(1_024.0), None, Some(512.0)])
            ),
            (
                "Heap / Limit (MiB)".to_owned(),
                values([None, heap, None, heap])
            ),
        ]
    );
}

#[test]
fn a_text_that_changes_over_time_makes_no_series() {
    let text = "Time,status,CPU,Heap\n\
        2026-03-03 09:00:00,fine,1,400\n\
        2026-03-03 09:00:10,fine,2,500\n\
        2026-03-03 09:00:20,busy,3,600\n";
    assert_eq!(
        curves(text.as_bytes()),
        [
            curve("CPU", &[1.0, 2.0, 3.0]),
            curve("Heap", &[400.0, 500.0, 600.0]),
        ]
    );
}

#[test]
fn more_than_50_series_are_refused() {
    let text = |hosts: usize| {
        let rows = (0..2).flat_map(|second| {
            (0..hosts).map(move |host| format!("{},web-{host},1\n", at(second)))
        });
        let rows: String = rows.collect();
        format!("Time,host,CPU\n{rows}")
    };
    assert_eq!(curves(text(50).as_bytes()).len(), 50);
    assert_eq!(
        read_with(text(51).as_bytes(), &settings()),
        Err(Error::TooManySeries { limit: 50 })
    );
}
