//! What the detector finds, against the expected files and results made by hand.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::Cursor;

use proptest::prelude::*;
use redthread_analysis::{DefaultMethod, Resources, Run, RunWriter, Summary, read_slas};
use redthread_core::{
    Amount, Breaks, Course, ElementId, Incident, Measure, Millis, Note, NoteKind, Ramp, SampleOf,
    Sign, Signal, TimeWindow, Timestamp,
};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use redthread_testgen::expected::{Expected, IncidentKind};
use redthread_testgen::{Scenario, generate};

pub struct Found {
    pub incidents: Vec<Incident>,
    pub notes: Vec<Note>,
    pub summary: Summary,
    /// Names from the thread group down.
    paths: HashMap<ElementId, String>,
}

impl Found {
    pub fn name<'a>(&'a self, of: &'a SampleOf) -> &'a str {
        match of {
            SampleOf::Element(element) => &self.paths[element],
            SampleOf::Label(label) => label,
        }
    }
}

pub async fn found(script: &[u8], results: &[u8], slas: &str) -> Found {
    let jmx = jmx::read(Cursor::new(script), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let folder = tempfile::tempdir().expect("a folder");
    let path = |name: &str| folder.path().join(name);
    let create = |name: &str| File::create(path(name)).expect("a file");
    let dependencies = Dependencies::new(&script);
    let mut writer = RunWriter::new(&script, &dependencies, create("rows"), create("needs"))
        .expect("the files are begun");
    let file = writer.add(Cursor::new(results), &Settings::default());
    let files = [file.expect("the results are read")];
    writer.finish().expect("the files are written");
    let resources = Resources::default();
    let run = Run::new(&script, &path("rows"), folder.path(), &resources).await;
    let run = run.expect("the run is opened");
    let phases = run.phases(&script).await.expect("the phases").phases;
    let needs = path("needs");
    let cascades = run.cascades(&script, &dependencies, &needs, &files).await;
    let cascades = cascades.expect("the cascades");
    let slas = read_slas(slas).expect("the limits are read");
    let verdicts = run.verdicts(&script, &slas, &DefaultMethod, &phases, &[]);
    let verdicts = verdicts.await.expect("the verdicts");
    let detected = run.incidents(&script, &slas, &phases, &cascades, &verdicts);
    let detected = detected.await.expect("the incidents");
    let summary = run.summary(&script, &phases, &cascades, &[]).await;
    let mut paths: HashMap<ElementId, String> = HashMap::new();
    for one in &script.elements {
        let around = one.parent.map(|parent| format!("{} > ", paths[&parent]));
        paths.insert(one.id, around.unwrap_or_default() + &one.name);
    }
    Found {
        incidents: detected.incidents,
        notes: detected.notes,
        summary: summary.expect("the summary"),
        paths,
    }
}

/// The code and the message of each failed request in this time, without user actions, and how many.
fn failed(results: &[u8], window: TimeWindow) -> BTreeMap<(String, String), u64> {
    let mut reader = csv::Reader::from_reader(results);
    let names = reader.headers().expect("the names").clone();
    let at = |name: &str| names.iter().position(|one| one == name).expect("a column");
    let columns = ["timeStamp", "responseCode", "responseMessage", "success"].map(at);
    let mut found = BTreeMap::new();
    for row in reader.records() {
        let row = row.expect("a row");
        let [start, code, message, success] = columns.map(|column| &row[column]);
        let start: i64 = start.parse().expect("a time");
        let is_in = (window.start().as_millis()..window.end().as_millis()).contains(&start);
        let is_action = code.is_empty() || message.starts_with("Number of samples");
        if success == "false" && is_in && !is_action {
            let key = (code.to_owned(), message.to_owned());
            *found.entry(key).or_default() += 1;
        }
    }
    found
}

#[tokio::test]
async fn the_login_fails_with_500_and_the_rest_because_of_it_with_401() {
    for seed in [1, 7, 4242] {
        let data = generate(Scenario::LoginCascade, seed).expect("a scenario");
        let found = found(&data.script, &data.results, data.slas).await;
        let [incident] = &found.incidents[..] else {
            panic!("not one incident: {:#?}", found.incidents);
        };
        let codes = incident.codes.iter();
        let codes: Vec<_> = codes
            .map(|one| (one.code.as_str(), one.is_consequence))
            .collect();
        assert_eq!(codes, [("500", false), ("401", true)], "{seed}");
        let in_its_time = failed(&data.results, incident.window);
        let all = TimeWindow::new(Timestamp::from_millis(0), Timestamp::from_millis(i64::MAX));
        // What needs the token of a failed login can come much later.
        let ever = failed(&data.results, all.expect("a window"));
        for (one, there) in incident.codes.iter().zip([in_its_time, ever]) {
            let key = (one.code.clone(), one.message.clone());
            assert_eq!(there.get(&key), Some(&one.failures), "{seed}: {one:?}");
        }
    }
}

#[tokio::test]
async fn each_scenario_has_the_incidents_of_its_expected_file() {
    for scenario in [
        Scenario::LoginCascade,
        Scenario::ErrorBurst,
        Scenario::GeneralOutage,
        Scenario::PoolSaturation,
        Scenario::Regression,
    ] {
        for seed in [1, 7, 4242] {
            let data = generate(scenario, seed).expect("a scenario");
            let found = found(&data.script, &data.results, data.slas).await;
            let expected: Expected = serde_json::from_str(data.expected).expect("the file");
            let count = expected.incidents.len();
            assert_eq!(
                found.incidents.len(),
                count,
                "{scenario:?} {seed}: {:#?}",
                found.incidents
            );
            for (one, expected) in found.incidents.iter().zip(expected.incidents) {
                let signal = match expected.kind {
                    IncidentKind::Errors => Signal::Errors,
                    IncidentKind::Sla => Signal::Sla,
                    IncidentKind::Latency => Signal::Latency,
                };
                assert_eq!(one.signal, signal, "{scenario:?} {seed}");
                assert_eq!(one.breaks, Breaks::Run);
                for (found, expected) in [
                    (one.window.start(), expected.cause_window.start),
                    (one.window.end(), expected.cause_window.end),
                ] {
                    let off = found.as_millis() - expected.as_millisecond();
                    assert!(off.abs() <= 60_000, "{scenario:?} {seed}: {off} ms");
                }
                let signs = one.signs.iter();
                let signs = signs.filter(|one| one.measure != Measure::Throughput);
                for (at, sign) in one.signs.iter().enumerate() {
                    let is_same =
                        |other: &Sign| other.of == sign.of && other.measure == sign.measure;
                    assert!(
                        !one.signs[..at].iter().any(is_same),
                        "{sign:?} is there twice"
                    );
                }
                let affected: BTreeSet<&str> = signs.map(|one| found.name(&one.of)).collect();
                let symptom = expected.symptom.iter().map(|one| one.element.as_str());
                let listed = expected.affected.iter().map(|one| one.element.as_str());
                assert_eq!(
                    affected,
                    symptom.chain(listed).collect(),
                    "{scenario:?} {seed}"
                );
                let consequences = one.consequences.keys();
                let consequences: BTreeSet<&str> =
                    consequences.map(|one| found.paths[one].as_str()).collect();
                let listed = expected.consequences.iter();
                let listed = listed.chain(&expected.failed_containers);
                let listed: BTreeSet<&str> = listed.map(|one| one.element.as_str()).collect();
                assert_eq!(consequences, listed, "{scenario:?} {seed}");
            }
        }
    }
}

#[tokio::test]
async fn a_clean_run_has_none() {
    nothing_in(Scenario::CleanRun).await;
}

#[tokio::test]
async fn more_load_alone_is_none() {
    nothing_in(Scenario::LoadOnly).await;

    // Each step against the same one, although the later ones are slower.
    let summary = async |seed| {
        let data = generate(Scenario::LoadOnly, seed).expect("a scenario");
        found(&data.script, &data.results, data.slas).await.summary
    };
    let comparison = summary(1).await.against(&summary(2).await);
    assert_eq!(comparison.incidents, []);
}

async fn nothing_in(scenario: Scenario) {
    for seed in 1..=24 {
        let data = generate(scenario, seed).expect("a scenario");
        let found = found(&data.script, &data.results, data.slas).await;
        assert_eq!(found.incidents, [], "{seed}");
        assert_eq!(found.notes, [], "{seed}");
    }
}

#[tokio::test]
async fn a_regression_only_shows_against_the_baseline() {
    let clean = generate(Scenario::CleanRun, 1).expect("a scenario");
    let clean = found(&clean.script, &clean.results, clean.slas).await;
    for seed in [1, 7, 4242] {
        let data = generate(Scenario::Regression, seed).expect("a scenario");
        let found = found(&data.script, &data.results, data.slas).await;
        let comparison = found.summary.against(&clean.summary);
        assert!(comparison.is_same_load());
        let [incident] = &comparison.incidents[..] else {
            panic!("{seed}: {:#?}", comparison.incidents);
        };
        assert_eq!(incident.signal, Signal::Latency);
        let expected: Expected = serde_json::from_str(data.expected).expect("the file");
        let expected = expected.against_baseline.expect("a baseline").incidents;
        let window = &expected[0].cause_window;
        for (found, expected) in [
            (incident.window.start(), window.start),
            (incident.window.end(), window.end),
        ] {
            let off = found.as_millis() - expected.as_millisecond();
            assert!(off.abs() <= 60_000, "{seed}: {off} ms");
        }
        let affected = expected[0].affected.iter().map(|one| one.element.as_str());
        let signs = incident.signs.iter().map(|one| found.name(&one.of));
        assert_eq!(
            signs.collect::<BTreeSet<_>>(),
            affected.collect::<BTreeSet<_>>()
        );
    }
    for seed in 2..=8 {
        let data = generate(Scenario::CleanRun, seed).expect("a scenario");
        let found = found(&data.script, &data.results, data.slas).await;
        let comparison = found.summary.against(&clean.summary);
        assert_eq!(comparison.incidents, [], "{seed}");
    }
}

const START: i64 = 1_772_528_400_000;
pub const NO_LIMIT: &str = "default: { avg_ms: 1000000 }";

/// One thread group with so many requests, `A0` and up.
pub fn script(requests: usize) -> String {
    let request = |at| format!(r#"<HTTPSamplerProxy testname="A{at}" enabled="true"/><hashTree/>"#);
    let requests: String = (0..requests).map(request).collect();
    format!(
        r#"<jmeterTestPlan><hashTree>
             <TestPlan testname="Plan" enabled="true"/><hashTree>
               <ThreadGroup testname="Users" enabled="true"/><hashTree>{requests}</hashTree>
             </hashTree>
           </hashTree></jmeterTestPlan>"#
    )
}

/// The results of 100 users, who start `per_minute` samples of each request, evenly. Gives the
/// milliseconds and the success of each by request, number in its window of 30 s, and second.
pub fn results(
    requests: usize,
    seconds: i64,
    per_minute: i64,
    sample: impl Fn(usize, i64, i64) -> (i64, bool),
) -> String {
    results_of(requests, seconds, per_minute, |_| 100, sample)
}

/// The same, with so many users in each second.
fn results_of(
    requests: usize,
    seconds: i64,
    per_minute: i64,
    users: impl Fn(i64) -> i64,
    sample: impl Fn(usize, i64, i64) -> (i64, bool),
) -> String {
    let mut results =
        "timeStamp,elapsed,label,threadName,success,grpThreads,allThreads\n".to_owned();
    for number in 0..seconds * per_minute / 60 {
        let after = number * 60_000 / per_minute;
        for request in 0..requests {
            let second = after / 1_000;
            let in_window = number % (per_minute / 2);
            let (elapsed, success) = sample(request, in_window, second);
            let (start, users) = (START + after, users(second));
            results +=
                &format!("{start},{elapsed},A{request},Users 1-1,{success},{users},{users}\n");
        }
    }
    results
}

/// What is found for one request, in seconds.
async fn one(
    seconds: i64,
    per_minute: i64,
    sample: impl Fn(i64, i64) -> (i64, bool),
) -> Vec<(Measure, i64, i64)> {
    let results = results(1, seconds, per_minute, |_, number, second| {
        sample(number, second)
    });
    let found = found(script(1).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let seconds = |at: redthread_core::Timestamp| (at.as_millis() - START) / 1_000;
    let signs = found.incidents.iter().flat_map(|one| &one.signs);
    let signs = signs.filter(|one| one.measure != Measure::Throughput);
    let sign = |one: &redthread_core::Sign| {
        (
            one.measure,
            seconds(one.window.start()),
            seconds(one.window.end()),
        )
    };
    signs.map(sign).collect()
}

fn median() -> Measure {
    Measure::Percentile(redthread_core::Percentile::new(50).expect("a percentile"))
}

fn high() -> Measure {
    Measure::Percentile(redthread_core::Percentile::new(90).expect("a percentile"))
}

fn is_slow(second: i64) -> bool {
    (300..390).contains(&second)
}

#[tokio::test]
async fn slower_by_half_and_50_ms_is_out_of_line() {
    let slower = async |usual: i64, slow: i64| {
        let found = one(600, 60, |_, second| {
            (if is_slow(second) { slow } else { usual }, true)
        });
        found.await.iter().any(|one| *one == (median(), 300, 390))
    };
    assert!(!slower(200, 300).await);
    assert!(slower(200, 301).await);
    assert!(!slower(60, 110).await);
    assert!(slower(60, 111).await);

    // The slowest fifth alone.
    let high_only = async |usual: i64, slow: i64| {
        let found = one(600, 60, |number, second| {
            let is_one = number % 5 == 0;
            let elapsed = match (is_one, is_slow(second)) {
                (true, true) => slow,
                (true, false) => usual,
                (false, _) => 10,
            };
            (elapsed, true)
        });
        found.await
    };
    assert_eq!(high_only(200, 400).await, []);
    assert_eq!(high_only(200, 401).await, [(high(), 300, 390)]);
    assert_eq!(high_only(40, 90).await, []);
    assert_eq!(high_only(40, 91).await, [(high(), 300, 390)]);
}

#[tokio::test]
async fn what_moves_a_lot_has_to_go_further() {
    // The windows take 200, 220 and 240 ms in turn, so a deviation is 20 ms, scaled 29.7.
    let moving = |second: i64| 200 + 20 * (second / 30 % 3);
    let slower = async |slow: i64, before: i64| {
        let found = one(600, 60, |_, second| {
            let elapsed = match second {
                300..390 => slow,
                270..300 => before,
                _ => moving(second),
            };
            (elapsed, true)
        });
        let found = found.await;
        found
            .iter()
            .find(|one| one.0 == median())
            .map(|one| (one.1, one.2))
    };
    assert_eq!(slower(368, 200).await, None);
    assert_eq!(slower(369, 200).await, Some((300, 390)));
    // The start goes back over a window that is three deviations off.
    assert_eq!(slower(500, 308).await, Some((300, 390)));
    assert_eq!(slower(500, 309).await, Some((270, 390)));
    // And 20%.
    let steady = async |before: i64| {
        let found = one(600, 60, |_, second| {
            let elapsed = match second {
                300..390 => 500,
                270..300 => before,
                _ => 200,
            };
            (elapsed, true)
        });
        found.await[0].1
    };
    assert_eq!(steady(240).await, 300);
    assert_eq!(steady(241).await, 270);
}

#[tokio::test]
async fn two_windows_begin_a_stretch_and_two_end_it() {
    let slow = async |windows: &[i64]| {
        let found = one(600, 60, |_, second| {
            (
                if windows.contains(&(second / 30)) {
                    500
                } else {
                    200
                },
                true,
            )
        });
        let found = found.await.into_iter().filter(|one| one.0 == median());
        found
            .map(|one| (one.1 / 30, one.2 / 30))
            .collect::<Vec<_>>()
    };
    assert_eq!(slow(&[10]).await, []);
    assert_eq!(slow(&[10, 12]).await, []);
    assert_eq!(slow(&[10, 11]).await, [(10, 12)]);
    assert_eq!(slow(&[8, 9, 11]).await, [(8, 12)]);
    assert_eq!(slow(&[6, 7, 10, 11]).await, [(6, 8), (10, 12)]);
}

#[tokio::test]
async fn five_minutes_say_what_is_normal_or_half_of_a_shorter_phase() {
    // The first windows are good, and all others slow.
    let good = async |seconds: i64, windows: i64| {
        let found = one(seconds, 60, |_, second| {
            (if second < windows * 30 { 200 } else { 500 }, true)
        });
        !found.await.is_empty()
    };
    // The middle of 10 windows, and of 5.
    assert!(good(900, 5).await);
    assert!(!good(900, 4).await);
    assert!(good(300, 3).await);
    assert!(!good(300, 2).await);
}

#[tokio::test]
async fn windows_widen_until_they_hold_enough() {
    let slow = async |per_minute: i64, seconds: i64| {
        let found = one(1_200, per_minute, |_, second| {
            let is_slow = (600..600 + seconds).contains(&second);
            (if is_slow { 500 } else { 200 }, true)
        });
        let found = found.await.into_iter();
        found.map(|one| (one.0, one.2 - one.1)).collect::<Vec<_>>()
    };
    // 10 in 30 s, then only in 60 s, then only in 120 s, then never.
    assert_eq!(slow(20, 60).await[0], (median(), 60));
    assert_eq!(slow(18, 60).await, []);
    assert_eq!(slow(18, 120).await[0], (median(), 120));
    assert_eq!(slow(9, 120).await, []);
    assert_eq!(slow(9, 240).await, [(median(), 240)]);
    assert_eq!(slow(4, 480).await, []);
    // The p90 needs 20.
    assert_eq!(slow(40, 60).await, [(median(), 60), (high(), 60)]);
    assert_eq!(slow(38, 60).await, [(median(), 60)]);
}

#[tokio::test]
async fn errors_are_three_and_1_percent_and_more_than_usual() {
    let failing = async |per_minute: i64, usual: i64, more: i64| {
        let found = one(600, per_minute, |number, second| {
            let failures = if is_slow(second) { more } else { usual };
            (100, number >= failures)
        });
        found.await.iter().any(|one| one.0 == Measure::Errors)
    };
    assert!(!failing(60, 0, 2).await);
    assert!(failing(60, 0, 3).await);
    // 3 of 300 and of 303.
    assert!(failing(600, 0, 3).await);
    assert!(!failing(606, 0, 3).await);
    // Three times 4%.
    assert!(!failing(200, 4, 12).await);
    assert!(failing(200, 4, 13).await);
    // 20 points above 40%.
    assert!(!failing(200, 40, 60).await);
    assert!(failing(200, 40, 61).await);
    // It never works from 50% on.
    assert!(!failing(200, 49, 49).await);
    assert!(failing(200, 50, 50).await);
}

#[tokio::test]
async fn throughput_is_30_percent_below_normal() {
    let fewer = async |left: i64| {
        let all = results(1, 600, 600, |_, number, second| {
            // In 30 s there are 300.
            (100, !is_slow(second) || number < left)
        });
        let kept: String = all
            .split_inclusive('\n')
            .filter(|line| !line.contains("false"))
            .collect();
        let found = found(script(1).as_bytes(), kept.as_bytes(), NO_LIMIT).await;
        found
            .incidents
            .iter()
            .map(|one| one.signal)
            .collect::<Vec<_>>()
    };
    assert_eq!(fewer(210).await, []);
    assert_eq!(fewer(209).await, [Signal::Throughput]);
}

#[tokio::test]
async fn a_limit_breaks_in_one_minute_with_30_samples() {
    let minute = async |per_minute: i64, slow: i64| {
        let results = results(1, 600, per_minute, |_, _, second| {
            (
                if (300..360).contains(&second) {
                    slow
                } else {
                    1_400
                },
                true,
            )
        });
        let slas = "default: { avg_ms: 1500 }";
        let found = found(script(1).as_bytes(), results.as_bytes(), slas).await;
        let incidents = found.incidents.iter();
        incidents
            .map(|one| (one.signal, one.breaks))
            .collect::<Vec<_>>()
    };
    let window = [(Signal::Sla, Breaks::Window)];
    assert_eq!(minute(30, 1_501).await, window);
    assert_eq!(minute(30, 1_500).await, []);
    assert_eq!(minute(29, 1_501).await, []);
}

#[tokio::test]
async fn two_minutes_are_a_spike_and_the_end_of_the_phase_a_shift() {
    let course = async |from: i64, until: i64| {
        let results = results(1, 1_200, 60, |_, _, second| {
            (
                if (from..until).contains(&second) {
                    500
                } else {
                    200
                },
                true,
            )
        });
        let found = found(script(1).as_bytes(), results.as_bytes(), NO_LIMIT).await;
        assert_eq!(found.incidents.len(), 1);
        found.incidents[0].course
    };
    assert_eq!(course(600, 720).await, Course::Spike);
    assert_eq!(course(600, 750).await, Course::Burst);
    assert_eq!(course(900, 1_200).await, Course::Shift);
}

#[tokio::test]
async fn what_shares_half_of_its_time_is_one_incident() {
    let together = async |second_start: i64| {
        let results = results(2, 1_200, 60, |request, _, second| {
            let slow = if request == 0 {
                300..540
            } else {
                second_start..second_start + 120
            };
            (if slow.contains(&second) { 500 } else { 200 }, true)
        });
        let found = found(script(2).as_bytes(), results.as_bytes(), NO_LIMIT).await;
        found.incidents.len()
    };
    assert_eq!(together(480).await, 1);
    assert_eq!(together(510).await, 2);
}

#[tokio::test]
async fn forty_slow_requests_are_one_incident() {
    let results = results(40, 600, 60, |_, _, second| {
        (if is_slow(second) { 500 } else { 200 }, true)
    });
    let found = found(script(40).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let [incident] = &found.incidents[..] else {
        panic!("one incident, not {}", found.incidents.len());
    };
    let names: BTreeSet<&str> = incident
        .signs
        .iter()
        .map(|one| found.name(&one.of))
        .collect();
    assert_eq!(names.len(), 40);
    assert_eq!(incident.signal, Signal::Latency);
    assert_eq!(incident.samples, 40 * 90);
    let sign = &incident.signs[0];
    let time = |millis| Amount::Time {
        millis: Millis(millis),
    };
    assert_eq!((sign.normal, sign.worst), (time(200), time(500)));
}

#[tokio::test]
async fn each_step_has_its_own_normal() {
    let users = |second: i64| if second < 600 { 50 } else { 100 };
    let results = results_of(1, 1_200, 60, users, |_, _, second| {
        (if second < 600 { 200 } else { 500 }, true)
    });
    let found = found(script(1).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    assert_eq!(found.incidents, []);
}

#[tokio::test]
async fn a_ramp_down_is_only_checked_for_errors_and_limits() {
    // From 600 s on, one user less each second.
    let users = |second: i64| (700 - second).min(100);
    let signals = async |slas: &str, elapsed: i64, success: bool| {
        let results = results_of(1, 700, 60, users, |_, _, second| {
            if second < 600 {
                (200, true)
            } else {
                (elapsed, success)
            }
        });
        let found = found(script(1).as_bytes(), results.as_bytes(), slas).await;
        let incidents = found.incidents.iter();
        incidents.map(|one| one.signal).collect::<Vec<_>>()
    };
    assert_eq!(signals(NO_LIMIT, 500, true).await, []);
    assert_eq!(signals(NO_LIMIT, 200, false).await, [Signal::Errors]);
    let slas = "default: { avg_ms: 400 }";
    assert_eq!(signals(slas, 500, true).await, [Signal::Sla]);
}

#[tokio::test]
async fn broken_limits_come_first_and_then_the_most_samples() {
    let order = async |slowest: i64| {
        let results = results(3, 1_200, 60, |request, _, second| {
            let elapsed = match (request, second) {
                (0, 300..360) => slowest,
                (1 | 2, 600..660) => 500,
                _ => 200,
            };
            (elapsed, true)
        });
        let slas = "default: { avg_ms: 1500 }";
        let found = found(script(3).as_bytes(), results.as_bytes(), slas).await;
        let incidents = found.incidents.iter();
        incidents
            .map(|one| (one.breaks, one.samples))
            .collect::<Vec<_>>()
    };
    let nothing = Breaks::Nothing;
    assert_eq!(order(500).await, [(nothing, 120), (nothing, 60)]);
    assert_eq!(order(2_000).await, [(Breaks::Window, 60), (nothing, 120)]);
}

#[tokio::test]
async fn a_whole_level_does_not_take_in_what_is_shorter() {
    // The second step has errors from its start to its end, and is slow for a minute.
    let users = |second: i64| if second < 600 { 50 } else { 100 };
    let results = results_of(2, 1_200, 60, users, |request, _, second| {
        let elapsed = if (900..960).contains(&second) {
            500
        } else {
            200
        };
        (elapsed, request == 1 || second < 600)
    });
    let found = found(script(2).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let signals: Vec<Signal> = found.incidents.iter().map(|one| one.signal).collect();
    assert_eq!(signals, [Signal::Errors, Signal::Latency]);
}

#[tokio::test]
async fn a_request_is_not_counted_again_in_its_user_action() {
    let results = visits(|number| (if is_slow(number / 4) { 500 } else { 200 }, true));
    let found = found(VISIT.as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let [incident] = &found.incidents[..] else {
        panic!("one incident, not {}", found.incidents.len());
    };
    let names: BTreeSet<&str> = incident
        .signs
        .iter()
        .map(|one| found.name(&one.of))
        .collect();
    let expected = ["Users > Visit", "Users > Visit > Open"];
    assert_eq!(names, BTreeSet::from(expected));
    assert_eq!(incident.samples, 4 * 90);
}

/// Numbers from 0 to 1 that look random, the same ones each time.
fn random(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }
}

#[tokio::test]
async fn ordinary_noise_is_none_however_rare_a_request_is() {
    // The p90 is 1.9 times the median, as with many real servers.
    for per_minute in [6, 8, 12, 20, 40, 60] {
        for seed in 1..=4 {
            let next = std::cell::RefCell::new(random(seed));
            let results = results(5, 3_600, per_minute, |_, _, _| {
                let mut next = next.borrow_mut();
                let (radius, angle) = ((-2.0 * (1.0 - next()).ln()).sqrt(), next());
                let normal = radius * (std::f64::consts::TAU * angle).cos();
                ((400.0 * (0.5 * normal).exp()).round() as i64, true)
            });
            let found = found(script(5).as_bytes(), results.as_bytes(), NO_LIMIT).await;
            assert_eq!(found.incidents, [], "{per_minute} a minute, {seed}");
        }
    }
}

#[tokio::test]
async fn what_gets_slow_and_rare_is_still_found() {
    // 12 in 30 s, and then only 5.
    let found = one(1_200, 60, |_, _| (0, true)).await;
    assert_eq!(found, []);
    let mut results = "timeStamp,elapsed,label,threadName,success\n".to_owned();
    let mut line = |after: i64, elapsed: i64| {
        let start = START + after;
        results += &format!("{start},{elapsed},A0,Users 1-1,true\n");
    };
    (0..360).for_each(|number| line(number * 2_500, 1_000));
    (0..60).for_each(|number| line(900_000 + number * 6_000, 10_000));
    let found = self::found(script(1).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    assert_eq!(incident.signal, Signal::Latency);
    assert_eq!(seconds(incident.window).0, 900);
    assert_eq!(incident.course, Course::Shift);
}

#[tokio::test]
async fn single_failures_are_neither_an_incident_nor_its_start() {
    let slas = "default: { error_rate: 0.01 }";
    // One in every 12 minutes, which is more than 1% of its minute.
    let results = results(1, 3_600, 60, |_, _, second| (100, second % 720 != 400));
    let found = self::found(script(1).as_bytes(), results.as_bytes(), slas).await;
    assert_eq!(found.incidents, []);

    // One in each 30 s from the 10th minute on, and a burst from the 20th.
    let found = one(1_800, 1_000, |number, second| {
        let failures = match second {
            1_200..1_320 => 50,
            600.. => 1,
            _ => 0,
        };
        (100, number >= failures)
    });
    assert_eq!(found.await, [(Measure::Errors, 1_200, 1_320)]);
}

const VISIT: &str = r#"<jmeterTestPlan><hashTree>
  <TestPlan testname="Plan" enabled="true"/><hashTree>
    <ThreadGroup testname="Users" enabled="true"/><hashTree>
      <TransactionController testname="Visit" enabled="true"/><hashTree>
        <HTTPSamplerProxy testname="Open" enabled="true"/><hashTree/>
      </hashTree>
    </hashTree>
  </hashTree>
</hashTree></jmeterTestPlan>"#;

/// Each user action with its request, 4 per second.
fn visits(sample: impl Fn(i64) -> (i64, bool)) -> String {
    let mut results = "timeStamp,elapsed,label,responseMessage,threadName,success\n".to_owned();
    for number in 0..2_400 {
        let (start, (elapsed, success)) = (START + number * 250, sample(number));
        let failed = i64::from(!success);
        results += &format!(
            "{start},{elapsed},Open,OK,Users 1-1,{success}\n\
             {start},{elapsed},Visit,\"Number of samples in transaction : 1, number of failing samples : {failed}\",Users 1-1,{success}\n"
        );
    }
    results
}

#[tokio::test]
async fn a_user_action_breaks_its_limit_by_what_fails_in_it() {
    // 3% from the start to the end.
    let results = visits(|number| (100, number % 33 != 0));
    let slas = "default: { error_rate: 0.01 }";
    let found = found(VISIT.as_bytes(), results.as_bytes(), slas).await;
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    assert_eq!(
        (incident.signal, incident.breaks),
        (Signal::Sla, Breaks::Run)
    );
    assert_eq!(found.name(&incident.signs[0].of), "Users > Visit");
    // With the request that is behind it.
    let [_, request] = &incident.signs[..] else {
        panic!("{:#?}", incident.signs);
    };
    assert_eq!(found.name(&request.of), "Users > Visit > Open");
    assert_eq!(request.measure, Measure::Errors);
}

#[tokio::test]
async fn a_user_action_is_no_incident_beside_what_failed_in_it() {
    // From 3 minutes on, and every second minute only. There are 4 a second.
    let lasting = |number: i64| number < 720 || number % 3 != 0;
    let coming_back = |number: i64| number / 240 % 2 == 0 || number % 3 != 0;
    let signals = async |works: &dyn Fn(i64) -> bool| {
        let results = visits(|number| (100, works(number)));
        let slas = "default: { error_rate: 0.01 }";
        let found = found(VISIT.as_bytes(), results.as_bytes(), slas).await;
        let signals = found.incidents.iter().map(|one| {
            assert_eq!(one.signs.len(), 1, "{one:#?}");
            assert_eq!(one.consequences.len(), 1, "{one:#?}");
            (one.signal, one.breaks)
        });
        signals.collect::<Vec<_>>()
    };
    let errors = (Signal::Errors, Breaks::Run);
    assert_eq!(signals(&lasting).await, [errors]);
    assert_eq!(signals(&coming_back).await, [errors; 5]);
}

#[tokio::test]
async fn what_fails_all_the_time_is_one_incident() {
    // Three of four, 8 times a minute, next to one that gets slow for a while.
    let random = std::cell::RefCell::new(random(7));
    let results = results(2, 3_600, 8, |request, _, second| match request {
        0 => (200, random.borrow_mut()() > 0.75),
        _ if (600..1_200).contains(&second) => (900, true),
        _ => (200, true),
    });
    let found = found(script(2).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let incidents: Vec<_> = (found.incidents.iter())
        .map(|one| (one.signal, seconds(one.window)))
        .collect();
    let [(Signal::Errors, (start, end)), (Signal::Latency, slow)] = incidents[..] else {
        panic!("{incidents:?}");
    };
    assert!(slow.0 >= 570 && slow.1 <= 1_230, "{slow:?}");
    assert!(start <= 60 && end >= 3_540, "{start} {end}");
}

#[tokio::test]
async fn a_limit_that_is_broken_much_longer_is_an_incident_of_its_own() {
    let results = results(2, 3_600, 60, |request, _, second| match request {
        0 => (
            if (600..3_000).contains(&second) {
                260
            } else {
                200
            },
            true,
        ),
        _ => (200, !(1_200..1_320).contains(&second)),
    });
    let slas = "default: { avg_ms: 250 }";
    let found = found(script(2).as_bytes(), results.as_bytes(), slas).await;
    let incidents: Vec<_> = (found.incidents.iter())
        .map(|one| (one.signal, seconds(one.window)))
        .collect();
    let expected = [
        (Signal::Sla, (600, 3_000)),
        (Signal::Errors, (1_200, 1_320)),
    ];
    assert_eq!(incidents, expected);
}

#[tokio::test]
async fn an_outage_is_an_incident_even_with_few_requests() {
    // Each 5 times a minute, so never 3 failures in 30 s twice in a row.
    let results = results(12, 1_200, 5, |_, _, second| {
        (200, !(600..780).contains(&second))
    });
    let found = found(script(12).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    assert_eq!(incident.signal, Signal::Errors);
    let (start, end) = seconds(incident.window);
    assert!(
        (590..=610).contains(&start) && (760..=790).contains(&end),
        "{start} {end}"
    );
}

#[tokio::test]
async fn a_server_that_refuses_at_once_does_not_set_the_usual_throughput() {
    // 5 per second, and 50 while everything fails.
    let all = results(1, 1_200, 3_000, |_, number, second| {
        let is_refused = (600..780).contains(&second);
        (
            if is_refused { 1 } else { 200 },
            !is_refused && number % 10 == 0,
        )
    });
    let is_kept = |(at, line): (usize, &str)| {
        let second = at.saturating_sub(1) / 50;
        line.contains("true") || at == 0 || (600..780).contains(&second)
    };
    let lines = all.split_inclusive('\n').enumerate();
    let kept: String = lines
        .filter(|one| is_kept(*one))
        .map(|(_, line)| line)
        .collect();
    let found = found(script(1).as_bytes(), kept.as_bytes(), NO_LIMIT).await;
    let signals: Vec<Signal> = found.incidents.iter().map(|one| one.signal).collect();
    assert_eq!(signals, [Signal::Errors]);
}

/// One user more every 2 seconds, until there are 300 after 10 minutes. It ends after 20.
fn climbing(second: i64) -> i64 {
    (second / 2 + 1).min(300)
}

fn seconds(window: TimeWindow) -> (i64, i64) {
    let seconds = |at: redthread_core::Timestamp| (at.as_millis() - START) / 1_000;
    (seconds(window.start()), seconds(window.end()))
}

async fn climb(slas: &str, sample: impl Fn(i64) -> (i64, bool)) -> Found {
    let results = results_of(1, 1_200, 60, climbing, |_, _, second| sample(second));
    found(script(1).as_bytes(), results.as_bytes(), slas).await
}

#[tokio::test]
async fn a_warm_up_ends_while_users_are_added() {
    let slow = climb(NO_LIMIT, |second| {
        (if second < 90 { 500 } else { 200 }, true)
    })
    .await;
    assert_eq!(slow.incidents, []);
    let [note] = &slow.notes[..] else {
        panic!("{:#?}", slow.notes);
    };
    assert_eq!(
        (note.kind, seconds(note.window)),
        (NoteKind::WarmUp, (0, 90))
    );

    let failing = climb(NO_LIMIT, |second| (200, second >= 90)).await;
    assert_eq!(failing.incidents.len(), 1);
    assert_eq!(failing.incidents[0].ramp, Some(Ramp::WarmUp));
    assert_eq!(failing.notes, []);
}

#[tokio::test]
async fn what_breaks_in_the_ramp_up_says_with_how_many_users() {
    let break_of = |found: &Found| {
        let [incident] = &found.incidents[..] else {
            panic!("{:#?}", found.incidents);
        };
        let Some(Ramp::Break { users, recovers }) = incident.ramp else {
            panic!("{incident:#?}");
        };
        // 420 seconds are 211 users, and 10 seconds are 5.
        assert!((206..=216).contains(&users), "{users}");
        recovers
    };
    let is_broken = |second: i64| (420..720).contains(&second);
    let recovering = climb(NO_LIMIT, |second| {
        (if is_broken(second) { 500 } else { 200 }, true)
    });
    assert!(break_of(&recovering.await));
    let failing = climb(NO_LIMIT, |second| (200, second < 420)).await;
    assert!(!break_of(&failing));

    // Never faster with so many users.
    let slow = |second: i64| (if second < 420 { 200 } else { 500 }, true);
    let rising = climb(NO_LIMIT, slow).await;
    assert_eq!(rising.incidents, []);
    let [note] = &rising.notes[..] else {
        panic!("{:#?}", rising.notes);
    };
    assert_eq!(note.kind, NoteKind::RisesWithUsers);
    assert_eq!(seconds(note.window).0, 420);
    assert!((206..=216).contains(&note.users), "{}", note.users);
    // Unless a limit breaks.
    let over = climb("default: { avg_ms: 450 }", slow).await;
    assert!(!break_of(&over));
    assert_eq!(over.incidents[0].signal, Signal::Sla);
    assert_eq!(over.notes, []);
    // A limit alone needs too many samples to say with how many it began.
    let always = climb("default: { avg_ms: 150 }", |_| (200, true)).await;
    assert_eq!(always.incidents[0].signal, Signal::Sla);
    assert_eq!(always.incidents[0].ramp, None);
    // More users follow, so it isn't said to last until the end of the ramp-up.
    let ended = climb(NO_LIMIT, |second| (200, !(420..600).contains(&second))).await;
    assert_eq!(ended.incidents[0].course, Course::Burst);
}

#[tokio::test]
async fn a_spike_shows_although_more_users_are_slower() {
    let found = climb(NO_LIMIT, |second| {
        let usual = 100 + climbing(second);
        (
            if (810..900).contains(&second) {
                1_000
            } else {
                usual
            },
            true,
        )
    });
    let found = found.await;
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    assert_eq!(seconds(incident.window), (810, 900));
    let kinds: Vec<NoteKind> = found.notes.iter().map(|one| one.kind).collect();
    assert_eq!(kinds, [NoteKind::RisesWithUsers]);
    // Each is compared with what it was compared with: the first minutes, and 300 users.
    let normal = |sign: &redthread_core::Sign| match sign.normal {
        Amount::Time { millis } => millis.0,
        other => panic!("{other:?}"),
    };
    assert!(normal(&found.notes[0].signs[0]) < 200);
    assert!(normal(&incident.signs[0]) >= 350);
}

#[tokio::test]
async fn a_slower_step_is_a_note_only_with_more_users() {
    let steps = async |users: i64, slow: i64| {
        let users = move |second: i64| if second < 600 { 50 } else { users };
        let results = results_of(1, 1_200, 60, users, |_, _, second| {
            (if second < 600 { 200 } else { slow }, true)
        });
        let found = found(script(1).as_bytes(), results.as_bytes(), NO_LIMIT).await;
        let notes: Vec<_> = (found.notes.iter())
            .map(|one| (one.kind, one.users, seconds(one.window).0))
            .collect();
        (found.incidents.len(), notes)
    };
    assert_eq!(steps(100, 300).await, (0, vec![]));
    let slower = (NoteKind::SlowerStep, 100, 600);
    assert_eq!(steps(100, 301).await, (0, vec![slower]));
    // 10% more, and a little more than that.
    assert_eq!(steps(55, 301).await, (1, vec![]));
    let slower = (NoteKind::SlowerStep, 56, 600);
    assert_eq!(steps(56, 301).await, (0, vec![slower]));
    assert_eq!(steps(25, 301).await, (1, vec![]));

    // Users don't explain what is over with more of them.
    let users = |second: i64| 50 + second / 600 * 50;
    let results = results_of(1, 1_800, 60, users, |_, _, second| {
        (
            if (600..1_200).contains(&second) {
                700
            } else {
                200
            },
            true,
        )
    });
    let found = found(script(1).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    assert_eq!((found.incidents.len(), found.notes.len()), (1, 0));
}

#[tokio::test]
async fn what_an_incident_says_is_no_note() {
    let users = |second: i64| if second < 600 { 50 } else { 100 };
    let results = results_of(2, 1_200, 60, users, |request, _, second| {
        (
            if second < 600 {
                200
            } else {
                400 + 200 * request as i64
            },
            true,
        )
    });
    let slas = "default: { avg_ms: 500 }";
    let found = found(script(2).as_bytes(), results.as_bytes(), slas).await;
    let names = |signs: &[Sign]| -> BTreeSet<String> {
        signs
            .iter()
            .map(|one| found.name(&one.of).to_owned())
            .collect()
    };
    let noted: Vec<_> = found.notes.iter().map(|one| names(&one.signs)).collect();
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    let listed = names(&incident.signs);
    assert!(listed.contains("Users > A1"));
    assert!(
        noted.iter().all(|one| one.is_disjoint(&listed)),
        "{noted:?}"
    );
}

#[tokio::test]
async fn the_baseline_is_only_beaten_by_a_clear_difference() {
    let run = async |samples: i64, users: i64, elapsed: i64, failures: i64| {
        // One of them every 3 seconds.
        let results = results_of(
            1,
            samples * 3,
            20,
            |_| users,
            |_, _, second| (elapsed, second / 3 >= failures),
        );
        let found = found(script(1).as_bytes(), results.as_bytes(), NO_LIMIT).await;
        found.summary
    };
    let signals = async |samples: i64, before: (i64, i64), after: (i64, i64)| {
        let baseline = run(samples, 100, before.0, before.1).await;
        let comparison = run(200, 100, after.0, after.1).await.against(&baseline);
        let signals = comparison.incidents.iter().map(|one| one.signal);
        signals.collect::<Vec<_>>()
    };
    let (slower, failing) = ([Signal::Latency], [Signal::Errors]);
    assert_eq!(signals(200, (200, 0), (240, 0)).await, slower);
    assert_eq!(signals(200, (200, 0), (239, 0)).await, []);
    assert_eq!(signals(200, (50, 0), (70, 0)).await, slower);
    assert_eq!(signals(200, (50, 0), (69, 0)).await, []);
    assert_eq!(signals(199, (200, 0), (240, 0)).await, []);
    assert_eq!(signals(200, (200, 0), (200, 2)).await, failing);
    assert_eq!(signals(200, (200, 1), (200, 2)).await, []);
    // Faster is no problem.
    assert_eq!(signals(200, (200, 2), (100, 0)).await, []);
    // But it is listed, by the same rules.
    let better = async |before: (i64, i64), after: (i64, i64)| {
        let baseline = run(200, 100, before.0, before.1).await;
        let comparison = run(200, 100, after.0, after.1).await.against(&baseline);
        assert_eq!(comparison.incidents, []);
        let differences = comparison.differences.iter();
        let listed = differences.map(|one| (one.measure.signal(), one.is_better));
        listed.collect::<Vec<_>>()
    };
    assert_eq!(better((240, 0), (200, 0)).await, [(Signal::Latency, true)]);
    assert_eq!(better((239, 0), (200, 0)).await, []);
    assert_eq!(better((200, 2), (200, 0)).await, [(Signal::Errors, true)]);
    assert_eq!(better((200, 2), (200, 1)).await, []);

    // Too few samples to say anything.
    let few = run(199, 100, 200, 0)
        .await
        .against(&run(200, 100, 200, 0).await);
    assert_eq!((few.compared, few.elements), (0, 1));
    assert_eq!(few.phases, [] as [usize; 0]);

    let baseline = run(200, 100, 200, 0).await;
    let with = async |users| run(200, users, 200, 0).await.against(&baseline);
    assert!(with(110).await.is_same_load());
    assert!(!with(111).await.is_same_load());
    assert!(!with(90).await.is_same_load());
}

#[tokio::test]
async fn a_limit_broken_over_whole_levels_is_one_incident() {
    // 4 a minute are too few for a window, and it is never faster.
    let users = |second: i64| if second < 600 { 50 } else { 100 };
    let results = results_of(1, 1_200, 4, users, |_, _, _| (500, true));
    let slas = "default: { avg_ms: 300 }";
    let found = found(script(1).as_bytes(), results.as_bytes(), slas).await;
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    let is = (incident.signal, incident.breaks, incident.samples);
    assert_eq!(is, (Signal::Sla, Breaks::Run, 80));
    assert_eq!(incident.phases, [0, 1]);
    let (start, end) = seconds(incident.window);
    assert!(start == 0 && end >= 1_180, "{start} {end}");
    assert_eq!(incident.signs.len(), 1);
    assert!(incident.signs[0].whole_level);

    // What begins in the ramp-up and breaks the limit of the level is not said again.
    let found = climb(slas, |second| {
        (if second < 720 { 5_000 } else { 200 }, true)
    });
    let found = found.await;
    let windows: Vec<_> = (found.incidents.iter())
        .map(|one| seconds(one.window))
        .collect();
    assert_eq!(windows, [(0, 720)]);
}

#[tokio::test]
async fn a_limit_broken_in_nearly_all_of_the_test_is_so_from_start_to_end() {
    // Both are over it, but for a minute. The second one is too rare for windows of a minute.
    let slas = "default: { avg_ms: 300 }";
    for per_minute in [60, 8] {
        let results = results(1, 3_600, per_minute, |_, _, second| {
            let is_fast = (1_800..1_920).contains(&second);
            (if is_fast { 200 } else { 500 }, true)
        });
        let found = found(script(1).as_bytes(), results.as_bytes(), slas).await;
        let [incident] = &found.incidents[..] else {
            panic!("{:#?}", found.incidents);
        };
        assert!(incident.signs[0].whole_test, "{per_minute}");
        let (start, end) = seconds(incident.window);
        assert!(start == 0 && end >= 3_590, "{start} {end}");
    }
    // More of it in the middle, and its value is that of the whole run, as in the tables.
    let busy = results(1, 3_600, 60, |_, _, second| {
        let is_busy = (1_200..2_400).contains(&second);
        (if is_busy { 1_000 } else { 400 }, true)
    });
    let found_busy = found(script(1).as_bytes(), busy.as_bytes(), slas).await;
    let signs = found_busy.incidents.iter().flat_map(|one| &one.signs);
    let whole: Vec<Amount> = signs
        .filter(|one| one.whole_test)
        .map(|one| one.worst)
        .collect();
    let all = Amount::Time {
        millis: Millis(600),
    };
    assert_eq!(whole, [all]);
    // What is fine for the first minutes breaks at a time. With few users, nobody sees it at first.
    let whole = async |results: String| {
        let found = found(script(1).as_bytes(), results.as_bytes(), slas).await;
        let mut signs = found.incidents.iter().flat_map(|one| &one.signs);
        signs.any(|one| one.whole_test)
    };
    let slower_from = |from: i64| move |_, _, second| (if second < from { 200 } else { 500 }, true);
    assert!(!whole(results(1, 3_600, 60, slower_from(300))).await);
    let few = results(1, 1_200, 20, slower_from(1_200));
    let more = results(1, 3_600, 40, slower_from(1_200));
    let later = |line: &&str| {
        let start = line.split(',').next().and_then(|start| start.parse().ok());
        start.is_some_and(|start: i64| start >= START + 1_200_000)
    };
    let more: String = more
        .lines()
        .filter(later)
        .map(|line| line.to_owned() + "\n")
        .collect();
    assert!(!whole(few + &more).await);
    // Half of the test isn't all of it.
    let results = results(1, 3_600, 60, |_, _, second| {
        (if second < 1_800 { 200 } else { 500 }, true)
    });
    let found = found(script(1).as_bytes(), results.as_bytes(), slas).await;
    let limits = found.incidents.iter().flat_map(|one| &one.signs);
    let mut limits = limits.filter(|one| matches!(one.measure, Measure::Limit(_)));
    let limit = limits.next().expect("a limit");
    assert!(!limit.whole_test);
    assert_eq!(seconds(limit.window).0, 1_800);
}

#[tokio::test]
async fn what_failed_before_is_no_consequence() {
    // Three of four fail from the start, and the last one from minute 15 on.
    let requests: String = (0..4)
        .map(|at| format!(r#"<HTTPSamplerProxy testname="A{at}" enabled="true"/><hashTree/>"#))
        .collect();
    let open = r#"<HTTPSamplerProxy testname="Open" enabled="true"/><hashTree/>"#;
    let script = VISIT.replace(open, &requests);
    let mut results = "timeStamp,elapsed,label,responseMessage,threadName,success\n".to_owned();
    for second in 0..1_200 {
        let start = START + second * 1_000;
        for at in 0..4 {
            let is_fine = at == 3 && second < 900;
            results += &format!("{},100,A{at},OK,Users 1-1,{is_fine}\n", start + at * 100);
        }
        results += &format!(
            "{start},400,Visit,\"Number of samples in transaction : 4, number of failing samples : 3\",Users 1-1,false\n"
        );
    }
    let found = found(script.as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let failed = |incident: &Incident| incident.consequences.values().sum::<u64>();
    let late = |one: &&Incident| seconds(one.window).0 >= 800;
    let (late, early): (Vec<&Incident>, Vec<&Incident>) = found.incidents.iter().partition(late);
    assert_eq!((late.len(), early.len()), (1, 1), "{:#?}", found.incidents);
    assert_eq!((failed(late[0]), failed(early[0])), (0, 1_200));
}

#[tokio::test]
async fn errors_of_a_rare_request_are_found_in_longer_windows() {
    // 2 in 30 s, next to one that works.
    let results = results(2, 1_200, 4, |request, _, second| {
        (100, request == 1 || !(600..960).contains(&second))
    });
    let found = found(script(2).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    assert_eq!(incident.signal, Signal::Errors);
    assert_eq!(seconds(incident.window), (600, 960));
}

#[tokio::test]
async fn failures_that_take_as_long_as_each_other_are_a_timeout() {
    // Both fail for 5 minutes, one after about 30 s and the other at once.
    let results = results(2, 1_200, 60, |request, number, second| {
        match (request, (600..900).contains(&second)) {
            (0, true) if number % 3 > 0 => (30_000 + 5 * number, false),
            (_, true) => (5, false),
            _ => (200, true),
        }
    });
    let found = found(script(2).as_bytes(), results.as_bytes(), NO_LIMIT).await;
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    let [timeout] = &incident.timeouts[..] else {
        panic!("{:#?}", incident.timeouts);
    };
    assert_eq!(found.name(&timeout.of), "Users > A0");
    assert!((30_000..30_150).contains(&timeout.after.0), "{timeout:?}");
    // 2 of 3 of the 300 that failed.
    assert_eq!(timeout.failures, 200);
}

#[tokio::test]
async fn nobody_knows_the_users_before_the_first_answer() {
    // It comes after 15 s, and only an answer says how many there are.
    let found = climb(NO_LIMIT, |_| (15_000, false)).await;
    let [incident] = &found.incidents[..] else {
        panic!("{:#?}", found.incidents);
    };
    assert_eq!(seconds(incident.window).0, 0);
    let unknown = Ramp::Break {
        users: 0,
        recovers: false,
    };
    assert_eq!(incident.ramp, Some(unknown));
}

#[tokio::test]
async fn only_the_time_of_an_incident_says_what_it_breaks() {
    // The slow part breaks the average of the run, and the failures before it are fast.
    let results = results(1, 1_200, 60, |_, _, second| {
        let elapsed = if (600..900).contains(&second) {
            1_000
        } else {
            200
        };
        (elapsed, !(120..240).contains(&second))
    });
    let slas = "default: { avg_ms: 250 }";
    let found = found(script(1).as_bytes(), results.as_bytes(), slas).await;
    let incidents = found.incidents.iter();
    let incidents: Vec<_> = incidents.map(|one| (one.signal, one.breaks)).collect();
    let expected = [
        (Signal::Sla, Breaks::Run),
        (Signal::Errors, Breaks::Nothing),
    ];
    assert_eq!(incidents, expected);
}

#[tokio::test]
async fn a_limit_that_follows_its_request_takes_in_nothing_else() {
    // The minutes of the limit reach half into what another request does after the failures.
    let other = r#"<HTTPSamplerProxy testname="Other" enabled="true"/><hashTree/>"#;
    let around = "<TransactionController";
    let script = VISIT.replace(around, &(other.to_owned() + around));
    let mut results = visits(|number| (100, !(270..390).contains(&(number / 4))));
    for second in 0..600 {
        let start = START + second * 1_000;
        let elapsed = if (390..450).contains(&second) {
            500
        } else {
            200
        };
        results += &format!("{start},{elapsed},Other,OK,Users 1-2,true\n");
    }
    let slas = "default: { error_rate: 0.01 }";
    let found = found(script.as_bytes(), results.as_bytes(), slas).await;
    let incidents: Vec<_> = (found.incidents.iter())
        .map(|one| (one.signal, seconds(one.window)))
        .collect();
    let expected = [(Signal::Errors, (270, 390)), (Signal::Latency, (390, 450))];
    assert_eq!(incidents, expected);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Whatever the rows are, there is an answer.
    #[test]
    fn any_rows_give_an_answer(
        rows in prop::collection::vec(
            (0..900_000_i64, 0..100_000_i64, 0..4_usize, any::<bool>(), 0..50_u32),
            0..300,
        ),
    ) {
        let mut results =
            "timeStamp,elapsed,label,threadName,success,grpThreads,allThreads\n".to_owned();
        for (after, elapsed, request, success, users) in rows {
            let start = START + after;
            results += &format!("{start},{elapsed},A{request},Users 1-1,{success},{users},{users}\n");
        }
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let slas = "default: { avg_ms: 10, p90_ms: 20, error_rate: 0.1 }";
        let found = runtime.block_on(found(script(3).as_bytes(), results.as_bytes(), slas));
        for one in &found.incidents {
            prop_assert!(!one.signs.is_empty());
        }
    }
}
