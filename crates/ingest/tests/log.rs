use std::io::Cursor;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use redthread_ingest::log::{Level, ProblemKind, Settings, Summary, lines, read};
use redthread_ingest::{Error, Limits};

fn settings() -> Settings {
    Settings {
        zone: None,
        limits: Limits::JTL,
    }
}

fn read_text(text: &str) -> Summary {
    read(Cursor::new(text.to_owned()), &settings()).expect("the log is read")
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a time")
}

const NORMAL: &str = "\
2026-03-02 14:00:00,012 INFO o.a.j.u.JMeterUtils: Setting Locale to en_EN
2026-03-02 14:00:01,250 INFO o.a.j.JMeter: Memory flags: -XX:+HeapDumpOnOutOfMemoryError
2026-03-02 14:00:02,000 INFO o.a.j.e.StandardJMeterEngine: Running the test!
2026-03-02 14:20:02,000 INFO o.a.j.e.StandardJMeterEngine: Test has ended
";

const NO_MEMORY: &str = "\
2026-03-02 14:00:02,000 INFO o.a.j.e.StandardJMeterEngine: Running the test!
2026-03-02 14:31:07,412 ERROR o.a.j.t.JMeterThread: Uncaught exception in thread Shop 1-12
java.lang.OutOfMemoryError: Java heap space
\tat java.base/java.util.Arrays.copyOf(Arrays.java:3537)
Caused by: java.lang.OutOfMemoryError: Java heap space
2026-03-02 14:31:09,000 ERROR o.a.j.t.JMeterThread: Uncaught exception in thread Shop 1-15
java.lang.OutOfMemoryError: Java heap space
";

#[test]
fn a_full_memory_is_found_with_its_time() {
    let found = read_text(NO_MEMORY);
    let [problem] = &found.problems[..] else {
        panic!("{:?}", found.problems)
    };
    assert_eq!(problem.kind, ProblemKind::OutOfMemory);
    // Twice, although the first one names it on two lines.
    assert_eq!((problem.seen.count, problem.seen.line), (2, 3));
    assert_eq!(problem.seen.first, at("2026-03-02T14:31:07.412Z"));
    assert_eq!(problem.seen.last, at("2026-03-02T14:31:09Z"));

    let normal = read_text(NORMAL);
    assert_eq!((normal.entries, normal.others), (4, 0));
    assert!(normal.problems.is_empty() && normal.groups.is_empty());
}

#[test]
fn ports_and_lost_load_generators_are_found_in_warnings_only() {
    let text = "\
2026/03/02 14:00:00 INFO  - jmeter.engine: java.rmi.server.hostname is set
2026/03/02 14:05:00 WARN  - jmeter.protocol: java.net.BindException: Address already in use
2026/03/02 14:06:00 ERROR - jmeter.samplers: Error invoking listener over RMI. java.rmi.ConnectException
";
    let found = read_text(text);
    let kinds: Vec<_> = found
        .problems
        .iter()
        .map(|problem| (problem.kind, problem.seen.line))
        .collect();
    assert_eq!(
        kinds,
        [(ProblemKind::OutOfPorts, 2), (ProblemKind::LostRemote, 3)]
    );
}

#[test]
fn messages_that_differ_in_numbers_are_one() {
    let mut text = NORMAL.to_owned();
    for number in 0..100 {
        text.push_str(&format!(
            "2026-03-02 14:10:{:02},000 WARN o.a.j.p.Reader: Took {}.{number} ms for row {number} of a.Row@{:x}\n",
            number % 60,
            number * 37,
            number + 4_000_000,
        ));
    }
    let found = read_text(&text);
    let [group] = &found.groups[..] else {
        panic!("{:?}", found.groups)
    };
    assert_eq!((group.level, group.seen.count), (Level::Warning, 100));
    assert!(
        group.text.contains("Took 0.0 ms for row 0"),
        "{}",
        group.text
    );
}

#[test]
fn no_credential_is_kept() {
    let text = "\
2026-03-02 14:05:00,000 WARN o.a.j.p.Reader: Can't read https://shop.example/basket?token=abc
";
    let found = read_text(text);
    assert_eq!(found.groups.len(), 1);
    assert!(!format!("{found:?}").contains("abc"), "{found:?}");
    let shown = lines(Cursor::new(text), &settings(), 1, 1).unwrap();
    assert!(!format!("{shown:?}").contains("abc"), "{shown:?}");
}

#[test]
fn times_are_read_in_the_zone_that_was_given() {
    let zone = Some(TimeZone::get("Europe/Zurich").unwrap());
    let settings = Settings { zone, ..settings() };
    let found = read(Cursor::new(NORMAL), &settings).unwrap();
    assert_eq!(found.first, at("2026-03-02T13:00:00.012Z"));
    assert!(!found.zone_guessed && read_text(NORMAL).zone_guessed);
}

#[test]
fn some_lines_can_be_shown() {
    let found = lines(Cursor::new(NO_MEMORY), &settings(), 2, 3).unwrap();
    let [first, second] = &found[..] else {
        panic!("{found:?}")
    };
    assert!(first.text.starts_with("ERROR o.a.j.t.JMeterThread"));
    // It has no time of its own.
    assert_eq!((second.number, second.at), (3, first.at));
    assert_eq!(second.text, "java.lang.OutOfMemoryError: Java heap space");
}

#[test]
fn another_file_is_refused() {
    let other = "timeStamp,elapsed,label\n1772528400000,12,Login\n";
    assert_eq!(read(Cursor::new(other), &settings()), Err(Error::NotALog));
}
