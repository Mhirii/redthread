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
        group.text.ends_with("Took … ms for row … of …"),
        "{}",
        group.text
    );
}

/// The text of each group without its class, and how often it was there.
fn groups(messages: &[&str]) -> Vec<(String, u64)> {
    let line = |(at, message): (usize, &&str)| {
        format!("2026-03-02 14:10:{at:02},000 WARN o.a.j.p.Reader: {message}\n")
    };
    let text: String = messages.iter().enumerate().map(line).collect();
    let found = read_text(&text);
    let counted: u64 = found.groups.iter().map(|group| group.seen.count).sum();
    assert_eq!(counted + found.others, messages.len() as u64);
    let groups = found.groups.into_iter();
    let shown = |text: String| text.replace("o.a.j.p.Reader: ", "");
    groups
        .map(|group| (shown(group.text), group.seen.count))
        .collect()
}

#[test]
fn messages_that_differ_in_the_name_of_a_user_are_one() {
    let names = [
        "anna.keller",
        "marc.dubois",
        "lea",
        "noah",
        "mia",
        "luca",
        "emma",
        "leon",
        "lina",
        "ben",
        "sara",
        "tim",
    ];
    let failed = names.map(|name| format!("Login failed for {name} after 3 tries"));
    let short: Vec<&str> = failed.iter().map(String::as_str).collect();
    let wanted = "Login failed for … after 3 tries".to_owned();
    assert_eq!(groups(&short), [(wanted, 12)]);
    // Also when the message is too long to be shown whole.
    let long = failed
        .each_ref()
        .map(|one| format!("{one} {}", "again ".repeat(80)));
    let long: Vec<&str> = long.iter().map(String::as_str).collect();
    let [(text, 12)] = &groups(&long)[..] else {
        panic!("more than one message");
    };
    assert!(text.starts_with("Login failed for … after 3 tries again"));
    assert!(text.ends_with('…'));
    // Two names could be anything.
    assert_eq!(groups(&short[..2]).len(), 2);
}

#[test]
fn other_words_that_differ_stay() {
    let refused = [
        "Connection refused",
        "Connection reset",
        "Connection closed",
    ];
    assert_eq!(groups(&refused).len(), 3);
    let samplers = ["Login", "Pay", "Search", "Basket", "Logout"];
    let samplers = samplers.map(|name| format!("No answer from sampler: '{name}'"));
    let samplers: Vec<&str> = samplers.iter().map(String::as_str).collect();
    assert_eq!(groups(&samplers).len(), 5);
}

#[test]
fn an_address_is_never_shown() {
    let found = groups(&["Mail to anna@bank.example failed", "Took 5 ms"]);
    assert_eq!(found[0].0, "Mail to … failed");
    assert_eq!(found[1].0, "Took 5 ms");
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
