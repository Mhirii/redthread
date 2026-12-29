//! The phases of a run, against the expected files and made by hand.

use std::fs::File;
use std::io::Cursor;

use jiff::Timestamp;
use redthread_analysis::{Resources, Run, RunWriter};
use redthread_core::{MovedEdges, Phase, PhaseKind, PhaseSource, Phases};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use redthread_testgen::expected::{self, Expected};
use redthread_testgen::{Scenario, generate};

const SCENARIOS: [Scenario; 7] = [
    Scenario::CleanRun,
    Scenario::LoginCascade,
    Scenario::ErrorBurst,
    Scenario::GeneralOutage,
    Scenario::Regression,
    Scenario::LoadOnly,
    Scenario::PoolSaturation,
];

async fn phases(script: &str, results: &str) -> Phases {
    phases_with(script, results, None).await.0
}

async fn phases_with(
    script: &str,
    results: &str,
    edges: Option<&MovedEdges>,
) -> (Phases, Option<Vec<Phase>>) {
    let jmx = jmx::read(Cursor::new(script), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let folder = tempfile::tempdir().expect("a folder");
    let create = |name: &str| File::create(folder.path().join(name)).expect("a file");
    let dependencies = Dependencies::new(&script);
    let mut writer = RunWriter::new(&script, &dependencies, create("rows"), create("needs"))
        .expect("the files are begun");
    writer
        .add(Cursor::new(results), &Settings::default())
        .expect("the results are read");
    writer.finish().expect("the files are written");
    let rows = folder.path().join("rows");
    let resources = Resources::default();
    let run = Run::new(&script, &rows, folder.path(), &resources).await;
    let run = run.expect("the run is opened");
    let found = run.phases_with(&script, edges).await;
    found.expect("the phases")
}

/// The script without anything that says how many users there are.
fn without_shape(script: &str) -> String {
    let lines = script.split_inclusive('\n');
    let kept = lines.filter(|line| !line.contains("ThreadGroup.num_threads"));
    kept.collect()
}

fn near(one: redthread_core::Timestamp, other: Timestamp) -> bool {
    one.as_millis().abs_diff(other.as_millisecond()) <= 10_000
}

fn kind(kind: expected::PhaseKind) -> PhaseKind {
    match kind {
        expected::PhaseKind::RampUp => PhaseKind::RampUp,
        expected::PhaseKind::Steady => PhaseKind::Steady,
        expected::PhaseKind::Step => PhaseKind::Step,
        expected::PhaseKind::Climb => PhaseKind::Climb,
    }
}

#[tokio::test]
async fn phases_are_those_of_the_expected_files() {
    for scenario in SCENARIOS {
        let data = generate(scenario, 1).expect("a scenario");
        let expected: Expected = serde_json::from_str(data.expected).expect("the expected file");
        let script = String::from_utf8(data.script).expect("testgen writes UTF-8");
        let results = String::from_utf8(data.results).expect("testgen writes UTF-8");
        let cases = [
            (script.clone(), PhaseSource::Plan),
            (without_shape(&script), PhaseSource::Threads),
        ];
        for (script, source) in cases {
            let found = phases(&script, &results).await;
            assert_eq!(found.source, source, "{scenario:?}");
            assert_eq!(found.phases.len(), expected.phases.len(), "{found:?}");
            for (found, expected) in found.phases.iter().zip(&expected.phases) {
                assert_eq!(found.kind, kind(expected.kind), "{scenario:?} {source:?}");
                assert!(near(found.window.start(), expected.start), "{found:?}");
                assert!(near(found.window.end(), expected.end), "{found:?}");
            }
            let is_level =
                |phase: &&Phase| matches!(phase.kind, PhaseKind::Steady | PhaseKind::Step);
            let levels = found.phases.iter().filter(is_level);
            let users: Vec<u64> = levels.map(|phase| phase.users).collect();
            match scenario {
                Scenario::LoadOnly => assert_eq!(users, [20, 40, 60]),
                _ => assert_eq!(users, [35]),
            }
        }
    }
}

const START: i64 = 1_772_528_400_000;

/// `threads` may also be something that only the test knows. The times are in seconds.
fn group(kind: &str, name: &str, threads: &str, [delay, ramp_up, duration]: [u32; 3]) -> String {
    format!(
        r#"<{kind} testname="{name}" enabled="true">
             <stringProp name="ThreadGroup.num_threads">{threads}</stringProp>
             <stringProp name="ThreadGroup.ramp_time">{ramp_up}</stringProp>
             <boolProp name="ThreadGroup.scheduler">true</boolProp>
             <stringProp name="ThreadGroup.delay">{delay}</stringProp>
             <stringProp name="ThreadGroup.duration">{duration}</stringProp>
           </{kind}><hashTree>
             <HTTPSamplerProxy testname="Open {name}" enabled="true"/><hashTree/>
           </hashTree>"#
    )
}

fn script(groups: &str) -> String {
    format!(
        r#"<jmeterTestPlan><hashTree>
             <TestPlan testname="Plan" enabled="true"/><hashTree>{groups}</hashTree>
           </hashTree></jmeterTestPlan>"#
    )
}

const HEADER: &str = "timeStamp,elapsed,label,threadName,success,grpThreads,allThreads\n";

/// One sample each second in which there are users.
fn samples(name: &str, seconds: std::ops::Range<i64>, users: impl Fn(i64) -> i64) -> String {
    let seconds = seconds.filter(|&second| users(second) > 0);
    let lines = seconds.map(|second| {
        let (start, users) = (START + second * 1_000, users(second));
        format!("{start},10,Open {name},{name} 1-1,true,{users},{users}\n")
    });
    lines.collect()
}

/// Starts in seconds, with the end last.
fn shape(found: &Phases) -> (Vec<PhaseKind>, Vec<i64>) {
    let seconds = |at: redthread_core::Timestamp| (at.as_millis() - START) / 1_000;
    let starts = found.phases.iter().map(|one| seconds(one.window.start()));
    let last = found.phases.last().expect("a phase").window.end();
    (
        found.phases.iter().map(|one| one.kind).collect(),
        starts.chain([seconds(last)]).collect(),
    )
}

/// What the threads alone say.
async fn seen(seconds: i64, users: impl Fn(i64) -> i64) -> (Vec<PhaseKind>, Vec<i64>) {
    let script = script(&group("ThreadGroup", "Users", "${__time()}", [0, 0, 100]));
    let results = HEADER.to_owned() + &samples("Users", 0..seconds, users);
    let found = phases(&script, &results).await;
    assert_eq!(found.source, PhaseSource::Threads);
    shape(&found)
}

#[tokio::test]
async fn threads_win_when_they_are_more_than_30_s_off_plan() {
    let script = script(&group("ThreadGroup", "Users", "100", [0, 60, 300]));
    let source = async |ramp_up: i64, users: i64, end: i64| {
        let users = |second: i64| (second * users / ramp_up + 1).min(users);
        let results = HEADER.to_owned() + &samples("Users", 0..end, users);
        phases(&script, &results).await
    };
    let as_planned = source(60, 100, 300).await;
    assert_eq!(as_planned.source, PhaseSource::Plan);
    let kinds = vec![PhaseKind::RampUp, PhaseKind::Steady];
    assert_eq!(shape(&as_planned), (kinds.clone(), vec![0, 60, 300]));
    // Someone started it with twice the users.
    let doubled = source(60, 200, 300).await;
    assert_eq!(doubled.source, PhaseSource::Plan);
    assert_eq!(doubled.phases[1].users, 200);

    // Everyone is there 30 s and 40 s too late.
    assert_eq!(source(90, 100, 300).await.source, PhaseSource::Plan);
    let late = source(100, 100, 300).await;
    assert_eq!(late.source, PhaseSource::OffPlan);
    assert_eq!(shape(&late), (kinds, vec![0, 90, 300]));
    // It goes on for 30 s and 40 s too long.
    assert_eq!(source(60, 100, 330).await.source, PhaseSource::Plan);
    assert_eq!(source(60, 100, 340).await.source, PhaseSource::OffPlan);
    // Stopped by hand, but as planned until then.
    let stopped = source(60, 100, 200).await;
    assert_eq!(stopped.source, PhaseSource::Plan);
    assert_eq!(shape(&stopped).1, [0, 60, 200]);
}

#[tokio::test]
async fn a_level_is_60_s_within_1_percent_of_the_peak() {
    use PhaseKind::{Climb, RampDown, RampUp, Steady, Step};
    // Up in 100 s, some time at 200 users, down in 100 s.
    let level = |length: i64| {
        move |second: i64| match second {
            ..100 => 2 * second + 1,
            _ if second < 100 + length => 200,
            _ => 200 - 2 * (second - 100 - length),
        }
    };
    let (kinds, starts) = seen(400, level(200)).await;
    assert_eq!(kinds, [RampUp, Steady, RampDown]);
    // In the 10 s before and after, the most users are 199.
    assert_eq!(starts, [0, 90, 310, 400]);

    // A stop on the way up to 200 users.
    let stop = |length: i64| {
        move |second: i64| match second {
            ..100 => second + 1,
            _ if second < 100 + length => 110,
            _ => 121 + second - 100 - length,
        }
    };
    let (kinds, starts) = seen(240, stop(60)).await;
    assert_eq!(kinds, [RampUp, Steady, Climb]);
    assert_eq!(starts, [0, 100, 160, 240]);
    // Too short, so 95% of the peak count.
    let (kinds, starts) = seen(230, stop(50)).await;
    assert_eq!(kinds, [RampUp, Steady]);
    assert_eq!(starts, [0, 210, 230]);
    // The first 10 s are no ramp-up of their own.
    let at_once = |second: i64| if second < 10 { 1 } else { 200 };
    assert_eq!(seen(100, at_once).await, (vec![Steady], vec![0, 100]));

    let step = |more: i64| move |second: i64| if second < 100 { 200 } else { 200 + more };
    assert_eq!(seen(200, step(2)).await, (vec![Steady], vec![0, 200]));
    let steps = (vec![Step, Step], vec![0, 100, 200]);
    assert_eq!(seen(200, step(3)).await, steps);
    // From one level down to another. The first 5% still belong to the first one.
    let down = |second: i64| (300 - second.clamp(100, 200)).max(100);
    let steps = (vec![Step, Climb, Step], vec![0, 120, 200, 300]);
    let (kinds, starts) = seen(300, down).await;
    assert_eq!((kinds, starts), steps);
}

#[tokio::test]
async fn moved_edges_keep_the_kinds_and_count_the_users_again() {
    use PhaseKind::{RampDown, RampUp, Steady};
    // Up in 100 s, 200 s at 200 users, down in 100 s.
    let users = |second: i64| match second {
        ..100 => 2 * second + 1,
        100..300 => 200,
        _ => 200 - 2 * (second - 300),
    };
    let script = script(&group("ThreadGroup", "Users", "${__time()}", [0, 0, 100]));
    let results = HEADER.to_owned() + &samples("Users", 0..400, users);
    let guess = phases(&script, &results).await;
    assert_eq!(shape(&guess).1, [0, 90, 310, 400]);
    let at = |second: i64| redthread_core::Timestamp::from_millis(START + second * 1_000);
    let mut edges = MovedEdges {
        edges: vec![at(50), at(350)],
        guess: guess.phases.clone(),
    };
    let (same, moved) = phases_with(&script, &results, Some(&edges)).await;
    assert_eq!(same, guess, "the guess stays there");
    let phases = moved.expect("they fit");
    let users: Vec<u64> = phases.iter().map(|one| one.users).collect();
    assert_eq!(users, [99, 200, 100]);
    let moved = Phases {
        phases,
        source: guess.source,
        is_held: guess.is_held,
    };
    let kinds = vec![RampUp, Steady, RampDown];
    assert_eq!(shape(&moved), (kinds, vec![0, 50, 350, 400]));

    edges.guess.pop();
    let (same, moved) = phases_with(&script, &results, Some(&edges)).await;
    assert_eq!((same, moved), (guess, None), "made for other phases");
}

#[tokio::test]
async fn threads_that_die_do_not_end_a_level() {
    let script = script(&group("ThreadGroup", "Users", "100", [0, 60, 600]));
    let dying = async |lost: i64| {
        let users = |second: i64| match second {
            ..300 => (second * 100 / 60 + 1).min(100),
            _ => (100 - (second - 300) / 10).max(100 - lost),
        };
        let results = HEADER.to_owned() + &samples("Users", 0..600, users);
        phases(&script, &results).await
    };
    let few = dying(5).await;
    assert_eq!(few.source, PhaseSource::Plan);
    let kinds = vec![PhaseKind::RampUp, PhaseKind::Steady];
    assert_eq!(shape(&few), (kinds, vec![0, 60, 600]));
    assert_eq!(dying(6).await.source, PhaseSource::OffPlan);
}

#[tokio::test]
async fn users_who_leave_bit_by_bit_are_the_ramp_down() {
    use PhaseKind::{Climb, RampDown, Steady, Step};
    // 100 users, and at the end 10 fewer every 80 s.
    let leaving = |length: i64| {
        move |second: i64| match second - length {
            ..0 => 100,
            after => 90 - after / 80 * 10,
        }
    };
    let (kinds, starts) = seen(3_240, leaving(3_000)).await;
    assert_eq!(kinds, [Steady, RampDown]);
    assert_eq!(starts, [0, 3_000, 3_240]);
    // Compared with a short level, 80 s are a step of their own.
    let (kinds, _) = seen(680, leaving(600)).await;
    assert_eq!(kinds, [Step, Step]);
    // And a pause on the way up always is.
    let pause = |second: i64| match second {
        ..80 => 50,
        80..100 => second,
        _ => 100,
    };
    assert_eq!(seen(3_000, pause).await.0, [Step, Climb, Step]);
}

#[tokio::test]
async fn a_slow_climb_is_no_staircase() {
    use PhaseKind::{RampUp, Steady, Step};
    // One user every 20 s, and 10 users every 100 s.
    let slow = |second: i64| (second / 20 + 1).min(200);
    let (kinds, starts) = seen(4_600, slow).await;
    assert_eq!(kinds, [RampUp, Steady]);
    // 1% are two users, so each small level has three. The last one begins with user 199.
    assert_eq!(starts, [0, 3_960, 4_600]);
    let stairs = |second: i64| (second / 100 + 1) * 10;
    assert_eq!(seen(500, stairs).await.0, [Step; 5]);
    let little = |second: i64| 100 + second / 100 * 4;
    assert_eq!(seen(300, little).await.1, [0, 200, 300]);
    assert_eq!(seen(200, little).await.1, [0, 100, 200]);
}

#[tokio::test]
async fn an_answer_that_comes_late_is_on_plan() {
    let script = script(&group("ThreadGroup", "Users", "40", [0, 60, 600]));
    let results =
        HEADER.to_owned() + &samples("Users", 0..600, |second| (second * 40 / 60 + 1).min(40));
    let row = |second: i64, elapsed: i64, users: i64| {
        let start = START + second * 1_000;
        format!("{start},{elapsed},Open Users,Users 1-1,true,{users},{users}\n")
    };
    // All others stop at once.
    let late = row(600, 500, 5) + &row(601, 500, 2) + &row(590, 120_000, 1);
    let found = phases(&script, &(results + &late)).await;
    assert_eq!(found.source, PhaseSource::Plan);
    let kinds = vec![PhaseKind::RampUp, PhaseKind::Steady, PhaseKind::RampDown];
    assert_eq!(shape(&found), (kinds, vec![0, 60, 600, 710]));
    assert_eq!(found.phases[2].users, 5);
}

#[tokio::test]
async fn a_spike_of_a_minute_is_on_plan() {
    let groups = group("ThreadGroup", "Users", "20", [0, 0, 900])
        + &group("ThreadGroup", "Spike", "100", [400, 10, 60]);
    for first in [0, 3, 7] {
        // The test starts within 10 s.
        let users = |second: i64| match second - first {
            400..410 => 21 + (second - first - 400) * 10,
            410..460 => 120,
            _ => 20,
        };
        let all = |second: i64| {
            let start = START + second * 1_000;
            let (users, spike) = (users(second), users(second) - 20);
            let mut rows = format!("{start},10,Open Users,Users 1-1,true,20,{users}\n");
            if spike > 0 {
                rows += &format!("{start},10,Open Spike,Spike 2-1,true,{spike},{users}\n");
            }
            rows
        };
        let results: String = (first..first + 900).map(all).collect();
        let found = phases(&script(&groups), &(HEADER.to_owned() + &results)).await;
        assert_eq!(found.source, PhaseSource::Plan, "{first} s");
    }
}

#[tokio::test]
async fn users_are_those_of_the_whole_test() {
    // The second group has a sample only every 300 s, and all are there until the end.
    let groups = group("ThreadGroup", "Users", "80", [0, 0, 900])
        + &group("ThreadGroup", "Rare", "10", [0, 0, 900]);
    let rare = |second: i64| {
        let start = START + second * 1_000;
        format!("{start},10,Open Rare,Rare 1-1,true,10,90\n")
    };
    let results = samples("Users", 0..900, |_| 80).replace(",80,80\n", ",80,90\n");
    let results = HEADER.to_owned() + &rare(1) + &rare(301) + &rare(601) + &results;
    for script in [script(&groups), without_shape(&script(&groups))] {
        let found = phases(&script, &results).await;
        assert_eq!(shape(&found), (vec![PhaseKind::Steady], vec![0, 900]));
        assert_eq!(found.phases[0].users, 90);
    }

    // Before the first sample ends, only the script says how many there are.
    let slow = script(&group("ThreadGroup", "Users", "50", [0, 10, 600]));
    let lines = (0..50).map(|thread| {
        let start = START + thread * 200;
        format!("{start},90000,Open Users,Users 1-{thread},true,50,50\n")
    });
    let results = HEADER.to_owned() + &lines.collect::<String>();
    let results = results + &samples("Users", 95..600, |_| 50);
    let found = phases(&slow, &results).await;
    assert_eq!(found.source, PhaseSource::Plan);
    assert_eq!(shape(&found), (vec![PhaseKind::Steady], vec![0, 600]));
}

/// What the script alone says, for groups with a sample each second in these times.
async fn planned(script: &str, groups: &[(&str, std::ops::Range<i64>)]) -> Phases {
    let mut results = "timeStamp,elapsed,label,threadName,success\n".to_owned();
    for (name, seconds) in groups {
        for second in seconds.clone() {
            let start = START + second * 1_000;
            results += &format!("{start},10,Open {name},{name} 1-1,true\n");
        }
    }
    phases(script, &results).await
}

#[tokio::test]
async fn the_script_alone_gives_the_phases() {
    use PhaseKind::{Climb, RampDown, RampUp, Steady, Step};
    let first = group("ThreadGroup", "First", "100", [0, 100, 600]);
    let second = group("ThreadGroup", "Second", "50", [300, 50, 200]);
    let both = first.clone() + &second;
    let run = [("First", 0..600), ("Second", 300..500)];
    let found = planned(&script(&both), &run).await;
    assert_eq!(found.source, PhaseSource::Plan);
    let kinds = vec![RampUp, Step, Climb, Step, Step];
    assert_eq!(shape(&found), (kinds, vec![0, 100, 310, 350, 500, 600]));
    let users: Vec<u64> = found.phases.iter().map(|one| one.users).collect();
    // At the start of the last 10 s of a climb.
    assert_eq!(users, [91, 100, 141, 150, 100]);

    // A group that never ran doesn't say when the test began.
    let late = group("ThreadGroup", "Late", "100", [300, 60, 300]);
    let none = group("ThreadGroup", "None", "0", [0, 0, 300]);
    let found = planned(&script(&(none + &late)), &[("Late", 0..300)]).await;
    assert_eq!(shape(&found), (vec![RampUp, Steady], vec![0, 60, 300]));

    // Nothing in the script says when loops end, but the last sample does.
    let duration = r#"<stringProp name="ThreadGroup.duration">600</stringProp>"#;
    let loops = r#"<elementProp name="ThreadGroup.main_controller" elementType="LoopController">
        <stringProp name="LoopController.loops">20</stringProp></elementProp>"#;
    let looping = first.replace(duration, loops);
    assert_ne!(looping, first);
    let clean = group("PostThreadGroup", "Clean", "1", [0, 0, 100]);
    let looping = script(&(looping + &clean));
    let found = planned(&looping, &[("First", 0..400), ("Clean", 400..500)]).await;
    assert_eq!(found.source, PhaseSource::Plan);
    assert_eq!(
        shape(&found),
        (vec![RampUp, Steady, RampDown], vec![0, 100, 400, 500])
    );
    let results = HEADER.to_owned() + &samples("First", 0..400, |second| (second + 1).min(100));
    let found = phases(&looping, &results).await;
    assert_eq!(found.source, PhaseSource::Threads);

    // One group after the other isn't what their delays say.
    let one_at_a_time = script(&both).replace(
        r#"<TestPlan testname="Plan" enabled="true"/>"#,
        r#"<TestPlan testname="Plan" enabled="true">
             <boolProp name="TestPlan.serialize_threadgroups">true</boolProp>
           </TestPlan>"#,
    );
    let found = planned(&one_at_a_time, &run).await;
    assert_eq!(found.source, PhaseSource::Unknown);
}

#[tokio::test]
async fn set_up_and_tear_down_are_no_part_of_the_plan() {
    let set_up = group("SetupThreadGroup", "Set up", "1", [0, 0, 50]);
    let users = group("ThreadGroup", "Users", "100", [30, 60, 200]);
    let results = HEADER.to_owned()
        + &samples("Set up", 0..50, |_| 1)
        + &samples("Users", 80..280, |second| {
            ((second - 80) * 100 / 60 + 1).min(100)
        })
        + &samples("Clean", 280..400, |_| 1);
    let clean = group("PostThreadGroup", "Clean", "1", [0, 0, 120]);
    let script = script(&(set_up + &users + &clean));
    let found = phases(&script, &results).await;
    assert_eq!(found.source, PhaseSource::Plan);
    let kinds = vec![PhaseKind::RampUp, PhaseKind::Steady, PhaseKind::RampDown];
    assert_eq!(shape(&found), (kinds.clone(), vec![0, 140, 280, 400]));
    let found = phases(&without_shape(&script), &results).await;
    assert_eq!(found.source, PhaseSource::Threads);
    assert_eq!(shape(&found).0, kinds);
}

#[tokio::test]
async fn without_plan_and_threads_a_run_is_one_phase() {
    let script = script(&group("ThreadGroup", "Users", "${__time()}", [0, 0, 100]));
    let results = format!(
        "timeStamp,elapsed,label,threadName,success\n\
         {START},10,Open Users,Users 1-1,true\n{},10,Open Users,Users 1-1,true\n",
        START + 95_000
    );
    let found = phases(&script, &results).await;
    assert_eq!(found.source, PhaseSource::Unknown);
    assert_eq!(shape(&found), (vec![PhaseKind::Steady], vec![0, 100]));
    // Nothing at all, not even a row.
    let found = phases(&script, HEADER).await;
    assert!(found.phases.is_empty());
}

#[tokio::test]
async fn the_default_of_a_property_is_no_plan() {
    // The command line gave 60 users instead of 100.
    let written = group("ThreadGroup", "Users", "${users}", [0, 60, 300]);
    let named = |users: &str| {
        script(&written).replace(
            r#"<TestPlan testname="Plan" enabled="true"/>"#,
            &format!(
                r#"<TestPlan testname="Plan" enabled="true">
                     <elementProp name="TestPlan.user_defined_variables" elementType="Arguments">
                       <collectionProp name="Arguments.arguments">
                         <elementProp name="users" elementType="Argument">
                           <stringProp name="Argument.name">users</stringProp>
                           <stringProp name="Argument.value">{users}</stringProp>
                         </elementProp>
                       </collectionProp>
                     </elementProp>
                   </TestPlan>"#
            ),
        )
    };
    let results = HEADER.to_owned() + &samples("Users", 0..300, |second| (second + 1).min(60));
    let property = named("${__P(users,100)}");
    let found = phases(&property, &results).await;
    assert_eq!(found.source, PhaseSource::Threads);
    assert_eq!(found.phases[1].users, 60);
    let run = [("Users", 0..300)];
    assert_eq!(planned(&property, &run).await.source, PhaseSource::Unknown);
    assert_eq!(planned(&named("100"), &run).await.source, PhaseSource::Plan);
}
