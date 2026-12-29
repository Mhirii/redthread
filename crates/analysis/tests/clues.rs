//! What the analysis notices by itself, and when it stays silent.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::io::Cursor;

use redthread_analysis::{Resources, Run, RunWriter, read_slas};
use redthread_core::{
    AnalysisResult, Capacity, Clue, Confidence, GroupedBy, HowItBroke, MeasuredPhase, PhaseKind,
    Ratio, SampleKind, SampleOf, Seen, SharedBy, TimeWindow, Timestamp,
};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use redthread_testgen::{Scenario, Trouble, Variant, generate, results, troubled};

async fn result(jmx: &[u8], results: &[u8]) -> AnalysisResult {
    result_of(jmx, &[results], None, &[]).await
}

/// Without a script when there is none.
async fn result_of(
    jmx: &[u8],
    results: &[&[u8]],
    slas: Option<&str>,
    left_out: &[TimeWindow],
) -> AnalysisResult {
    let (jmx, grouped_by) = if jmx.is_empty() {
        let nothing: &[u8] = b"<jmeterTestPlan><hashTree/></jmeterTestPlan>";
        (nothing, GroupedBy::Label)
    } else {
        (jmx, GroupedBy::Script)
    };
    let jmx = jmx::read(Cursor::new(jmx), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let folder = tempfile::tempdir().expect("a folder");
    let create = |name: &str| File::create(folder.path().join(name)).expect("a file");
    let dependencies = Dependencies::new(&script);
    let mut writer = RunWriter::new(&script, &dependencies, create("rows"), create("needs"))
        .expect("the files are begun");
    let mut files = Vec::new();
    for one in results {
        let file = writer.add(Cursor::new(one), &Settings::default());
        files.push(file.expect("the results are read"));
    }
    writer.finish().expect("the files are written");
    let (rows, resources) = (folder.path().join("rows"), Resources::default());
    let run = Run::new(&script, &rows, folder.path(), &resources).await;
    let run = run.expect("the run is opened");
    let needs = folder.path().join("needs");
    let cascades = run.cascades(&script, &dependencies, &needs, &files).await;
    let cascades = cascades.expect("the cascades");
    let slas = slas.map(|slas| read_slas(slas).expect("the limits are read"));
    let result = run.result(
        &script,
        grouped_by,
        &cascades,
        slas.as_ref(),
        None,
        left_out,
    );
    result.await.expect("the result")
}

async fn with(trouble: Trouble) -> (AnalysisResult, Vec<u8>) {
    let (script, results) = troubled(trouble, 1).expect("a run");
    (result(&script, &results).await, results)
}

/// Requests per second in the last 6 minutes, counted here once more.
fn last_throughput(results: &[u8]) -> f64 {
    let rows = csv::Reader::from_reader(results).into_deserialize();
    let rows: Vec<BTreeMap<String, String>> = rows.map(|row| row.expect("sound CSV")).collect();
    let starts = rows
        .iter()
        // A user action that was cut off has no message. Every request has one.
        .filter(|row| {
            let message = &row["responseMessage"];
            !message.is_empty() && !message.starts_with("Number of samples")
        })
        .map(|row| row["timeStamp"].parse::<u64>().expect("a time"));
    let starts: Vec<u64> = starts.collect();
    let from = starts.iter().max().expect("a request") - 360_000;
    let last = starts.iter().filter(|start| **start >= from);
    last.count() as f64 / 360.0
}

#[tokio::test]
async fn a_ceiling_is_a_hidden_limit() {
    let (found, results) = with(Trouble::Ceiling).await;
    let [
        Clue {
            seen:
                Seen::HiddenLimit {
                    throughput,
                    users,
                    most_users,
                },
            confidence: Confidence::Medium,
            window: Some(window),
        },
    ] = &found.clues[..]
    else {
        panic!("not one clue: {:?}", found.clues);
    };
    let (seen, simulated) = (*throughput as f64 / 1_000.0, last_throughput(&results));
    assert!(
        (seen / simulated - 1.0).abs() < 0.1,
        "{seen} instead of {simulated}"
    );
    assert_eq!((*users, *most_users), (40, 60));
    // From the second step on.
    let start = found.phases[0].phase.window.start();
    assert!(window.start() > start, "{window:?}");
    let last = found
        .phases
        .iter()
        .rfind(|one| one.phase.kind != PhaseKind::RampDown);
    assert_eq!(Some(window.end()), last.map(|one| one.phase.window.end()));
}

#[tokio::test]
async fn other_runs_stay_silent() {
    for trouble in [
        Trouble::Paced,
        Trouble::LargeAnswers,
        Trouble::UnevenSpikes,
        Trouble::FourSpikes,
        Trouble::RandomFailures,
    ] {
        assert_eq!(with(trouble).await.0.clues, [], "{trouble:?}");
    }
    for scenario in [
        Scenario::CleanRun,
        Scenario::LoadOnly,
        Scenario::ErrorBurst,
        Scenario::GeneralOutage,
        Scenario::PoolSaturation,
    ] {
        let data = generate(scenario, 1).expect("a scenario");
        let results = [data.results.as_slice()];
        let found = result_of(&data.script, &results, Some(data.slas), &[]).await;
        assert_eq!(found.clues, [], "{scenario:?}");
    }
}

/// Where the slow ones came from, and in percent how many of them and of all did.
fn shared(found: &AnalysisResult) -> (&SharedBy, Confidence, u32, u32) {
    let [clue] = &found.clues[..] else {
        panic!("not one clue: {:?}", found.clues);
    };
    let Seen::Shared {
        by,
        among_them,
        among_all,
        failed: false,
        ..
    } = &clue.seen
    else {
        panic!("another clue: {clue:?}");
    };
    let percent = |ratio: &Ratio| ratio.millionths() / 10_000;
    (by, clue.confidence, percent(among_them), percent(among_all))
}

#[tokio::test]
async fn a_slow_load_generator_is_named() {
    let (script, results) = troubled(Trouble::SlowGenerator, 1).expect("a run");
    let found = result(&script, &results).await;
    let (by, confidence, among_them, among_all) = shared(&found);
    let name = "load-a".to_owned();
    assert_eq!(*by, SharedBy::LoadGenerator { name });
    assert_eq!(confidence, Confidence::High);
    assert!(among_them >= 95, "{among_them}%");
    assert!((40..=50).contains(&among_all), "{among_all}%");

    // The same as a file of each, in which nothing says whose it is.
    let text = String::from_utf8(results).expect("a text");
    let (header, rows) = text.split_once('\n').expect("a header");
    let file = |own: &str, other: &str| {
        let own_rows = rows.lines().filter(|row| !row.contains(other));
        let rows: String = own_rows.map(|row| row.replace(own, "") + "\n").collect();
        format!("{header}\n{rows}").into_bytes()
    };
    let (slow, fast) = (file("load-a-", "load-b-"), file("load-b-", "load-a-"));
    let found = result_of(&script, &[&fast, &slow], None, &[]).await;
    let (by, confidence, ..) = shared(&found);
    assert_eq!(*by, SharedBy::File { number: 2 });
    assert_eq!(confidence, Confidence::High);
}

#[tokio::test]
async fn a_few_slow_users_are_named() {
    let (script, results) = troubled(Trouble::SlowUsers, 1).expect("a run");
    // With limits, the same ones also stand out in the time of incidents. That isn't said again.
    let slas = generate(Scenario::CleanRun, 1).expect("a scenario").slas;
    let found = result_of(&script, &[&results], Some(slas), &[]).await;
    let (by, confidence, among_them, among_all) = shared(&found);
    let SharedBy::Users { names } = by else {
        panic!("not users: {by:?}");
    };
    assert_eq!(
        *names,
        [1, 2, 3].map(|user| format!("TG_01 - Shoppers 1-{user}"))
    );
    assert_eq!(confidence, Confidence::Medium);
    assert!(
        among_them >= 60 && among_all <= 10,
        "{among_them}% of {among_all}%"
    );
}

#[tokio::test]
async fn a_slow_pod_is_named_when_the_tester_saves_it() {
    let (script, results) = troubled(Trouble::SlowPod, 1).expect("a run");
    let found = result(&script, &results).await;
    let (by, confidence, among_them, among_all) = shared(&found);
    let (column, value) = ("pod".to_owned(), "app-7f".to_owned());
    assert_eq!(*by, SharedBy::Recorded { column, value });
    assert_eq!(confidence, Confidence::Medium);
    assert!(among_them >= 90, "{among_them}%");
    assert!((30..=37).contains(&among_all), "{among_all}%");
    assert_eq!(found.recorded.as_deref(), Some("pod"));

    // Without the column, nobody can tell.
    let text = String::from_utf8(results).expect("a text");
    let without = |line: &str| Some(line.rsplit_once(',')?.0.to_owned() + "\n");
    let without: String = text.lines().filter_map(without).collect();
    let found = result(&script, without.as_bytes()).await;
    assert_eq!((found.clues, found.recorded), (Vec::new(), None));

    // A value that never comes back is no place.
    let numbered = text.lines().enumerate().filter_map(|(at, line)| {
        let (row, _) = line.rsplit_once(',')?;
        let last = if at == 0 {
            "order".to_owned()
        } else {
            format!("order-{at}")
        };
        Some(format!("{row},{last}\n"))
    });
    let numbered: String = numbered.collect();
    let found = result(&script, numbered.as_bytes()).await;
    assert_eq!((found.clues, found.recorded), (Vec::new(), None));
}

#[tokio::test]
async fn failures_from_every_pod_name_none() {
    let data = generate(Scenario::ErrorBurst, 1).expect("a scenario");
    let pods = Variant {
        pods: true,
        ..Variant::default()
    };
    let results = results(Scenario::ErrorBurst, 1, &pods).expect("a run");
    let found = result_of(&data.script, &[&results], Some(data.slas), &[]).await;
    assert_eq!(found.clues, []);
    assert_eq!(found.recorded.as_deref(), Some("pod"));
}

/// One user more every 10 s up to 50, who then stay for 5 minutes. Each second, `answers` says how
/// many requests end with so many users, and how many milliseconds they take.
fn ramp_up(answers: impl Fn(u64) -> (u64, u64)) -> Vec<u8> {
    let mut results =
        "timeStamp,elapsed,label,responseMessage,threadName,success,allThreads,grpThreads\n"
            .to_owned();
    for second in 0..800_u64 {
        let users = (second / 10 + 1).min(50);
        let (count, elapsed) = answers(users);
        for number in 0..count {
            let start = 1_772_528_400_000 + second * 1_000 + number;
            let thread = number % users + 1;
            writeln!(
                results,
                "{start},{elapsed},Search,OK,Group 1-{thread},true,{users},{users}"
            )
            .expect("a text takes any text");
        }
    }
    results.into_bytes()
}

#[tokio::test]
async fn a_ramp_up_shows_a_hidden_limit_too() {
    // Each user waits a second between requests. The 20 at once are full from about 22 users on.
    let full = result(
        &[],
        &ramp_up(|users| {
            let count = users.min(20);
            (
                count,
                (users * 1_000 / count).saturating_sub(1_000).max(100),
            )
        }),
    )
    .await;
    let [clue] = &full.clues[..] else {
        panic!("not one clue: {:?}", full.clues);
    };
    let Seen::HiddenLimit {
        throughput,
        most_users,
        ..
    } = &clue.seen
    else {
        panic!("another clue: {clue:?}");
    };
    assert!((19_000..=21_000).contains(throughput), "{throughput}");
    assert!(*most_users >= 48, "{most_users}");
    let free = result(&[], &ramp_up(|users| (users, 100))).await;
    assert_eq!(free.clues, []);
}

#[tokio::test]
async fn the_time_of_a_large_answer_is_after_its_first_byte() {
    let (found, _) = with(Trouble::LargeAnswers).await;
    let path = |of: &SampleOf| {
        let named = found.elements.iter();
        let mut named = named.filter(|one| *of == SampleOf::Element(one.id));
        named.next().expect("a named element").names.join(" > ")
    };
    assert_eq!(found.time_split.len(), 5);
    let largest = &found.time_split[0];
    assert!(path(&largest.of).ends_with("T02_Browse catalogue > GET /api/items"));
    assert!(largest.receiving.0 >= 1_000 && largest.waiting.0 < 100);
    for one in &found.time_split {
        assert!(one == largest || one.receiving.0 < 100, "{one:?}");
        let figures = found
            .figures
            .iter()
            .find(|figures| figures.of == one.of && figures.kind == SampleKind::Request)
            .expect("its figures");
        assert_eq!(figures.failures, 0);
        assert_eq!(figures.samples, one.samples);
        let average = figures.average().as_secs_f64() * 1_000.0;
        let parts = one.connecting.0 + one.waiting.0 + one.receiving.0;
        assert_eq!(parts, average.round() as u64, "{}", path(&one.of));
    }
}

#[tokio::test]
async fn without_its_columns_there_is_no_time_split() {
    let data = generate(Scenario::CleanRun, 1).expect("a scenario");
    for missing in ["Latency", "Connect"] {
        let mut rows = csv::Reader::from_reader(data.results.as_slice());
        let headers = rows.headers().expect("a header").clone();
        assert!(headers.iter().any(|name| name == missing));
        let without = |row: &csv::StringRecord| -> csv::StringRecord {
            let cells = row.iter().zip(&headers);
            let cells = cells.filter(|(_, name)| *name != missing);
            cells.map(|(cell, _)| cell).collect()
        };
        let mut file = csv::Writer::from_writer(Vec::new());
        file.write_record(&without(&headers)).expect("the header");
        for row in rows.records() {
            file.write_record(&without(&row.expect("a row")))
                .expect("a row");
        }
        let file = file.into_inner().expect("the file");
        assert_eq!(result(&data.script, &file).await.time_split, []);
    }
}

/// Ten minutes of 20 users, one of whom needs so many milliseconds. The others need 100 to 104.
fn one_user_with(elapsed: u64) -> Vec<u8> {
    let mut results =
        "timeStamp,elapsed,label,responseMessage,threadName,success,allThreads,grpThreads\n"
            .to_owned();
    for number in 0..12_000_u64 {
        let start = 1_772_528_400_000 + number * 50;
        let user = number % 20 + 1;
        let elapsed = if user == 7 {
            elapsed
        } else {
            100 + number / 20 % 5
        };
        writeln!(
            results,
            "{start},{elapsed},Search,OK,Group 1-{user},true,20,20"
        )
        .expect("a text takes any text");
    }
    results.into_bytes()
}

#[tokio::test]
async fn only_users_who_are_really_slower_are_named() {
    let found = result(&[], &one_user_with(300)).await;
    let names = vec!["Group 1-7".to_owned()];
    assert_eq!(*shared(&found).0, SharedBy::Users { names });
    assert_eq!(result(&[], &one_user_with(110)).await.clues, []);
}

#[tokio::test]
async fn spikes_every_two_minutes_are_seen() {
    let (found, _) = with(Trouble::EveryTwoMinutes).await;
    let [clue] = &found.clues[..] else {
        panic!("not one clue: {:?}", found.clues);
    };
    let Seen::Rhythm {
        shortest,
        longest,
        times,
        first,
    } = &clue.seen
    else {
        panic!("another clue: {clue:?}");
    };
    assert!(shortest.0 >= 110_000 && longest.0 <= 130_000, "{clue:?}");
    assert_eq!((*times, clue.confidence), (9, Confidence::Medium));
    let start = found.phases[0].phase.window.start().as_millis();
    let after = first.as_millis() - start;
    assert!((120_000..=140_000).contains(&after), "{after}");
}

#[tokio::test]
async fn logins_that_fail_every_seven_minutes_are_seen() {
    let (found, _) = with(Trouble::RegularFailures).await;
    let [clue] = &found.clues[..] else {
        panic!("not one clue: {:?}", found.clues);
    };
    let Seen::FailureRhythm {
        of: SampleOf::Element(element),
        shortest,
        longest,
        at,
        failures,
        codes,
    } = &clue.seen
    else {
        panic!("another clue: {clue:?}");
    };
    let names = found.elements.iter().find(|one| one.id == *element);
    let name = names.and_then(|one| one.names.last());
    assert_eq!(name.map(String::as_str), Some("POST /api/session"));
    assert!(shortest.0 >= 410_000 && longest.0 <= 430_000, "{clue:?}");
    assert_eq!((at.len(), clue.confidence), (3, Confidence::Low));
    let [code] = &codes[..] else {
        panic!("not one code: {codes:?}");
    };
    assert_eq!((code.code.as_str(), code.failures), ("503", *failures));
}

#[tokio::test]
async fn a_slow_drift_is_seen() {
    let (found, _) = with(Trouble::Drift).await;
    let [clue] = &found.clues[..] else {
        panic!("not one clue: {:?}", found.clues);
    };
    let Seen::Drift {
        from, to, others, ..
    } = &clue.seen
    else {
        panic!("another clue: {clue:?}");
    };
    // It takes 250 ms at the start of the run and 500 ms at its end. The level begins after 2 of
    // the 20 minutes, and each of its six parts has 3.
    let at = |minutes: f64| 250.0 * (1.0 + minutes / 20.0);
    for (seen, simulated) in [(from, at(3.5)), (to, at(18.5))] {
        let off = seen.0 as f64 / simulated - 1.0;
        assert!(off.abs() < 0.1, "{seen:?} instead of {simulated}");
    }
    assert!(*others >= 5, "{others}");
    assert_eq!(clue.confidence, Confidence::Low);

    // A warm-up that is left out belongs to none of the parts.
    let (script, results) = troubled(Trouble::Drift, 1).expect("a run");
    let level = found.phases[1].phase.window;
    let kept = Timestamp::from_millis(level.start().as_millis() + 170_000);
    let warm_up = TimeWindow::new(level.start(), kept).expect("a window");
    let found = result_of(&script, &[&results], None, &[warm_up]).await;
    let [clue] = &found.clues[..] else {
        panic!("not one clue: {:?}", found.clues);
    };
    let Seen::Drift { window, .. } = &clue.seen else {
        panic!("another clue: {clue:?}");
    };
    assert_eq!(window.start(), kept);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_clean_run_stays_silent_with_any_seed() {
    let mut runs = tokio::task::JoinSet::new();
    for seed in 1..=20 {
        runs.spawn(async move {
            let data = generate(Scenario::CleanRun, seed).expect("a scenario");
            (seed, result(&data.script, &data.results).await.clues)
        });
    }
    while let Some(run) = runs.join_next().await {
        let (seed, clues) = run.expect("a result");
        assert_eq!(clues, [], "{seed}");
    }
}

#[tokio::test]
async fn the_load_is_told_beside_the_plan() {
    let load = |result: &AnalysisResult| result.load.expect("the load");
    let share = |result| {
        load(result)
            .without_request
            .expect("the pauses")
            .millionths()
    };
    let (paused, results) = with(Trouble::SlowGenerator).await;
    let (script, _) = troubled(Trouble::SlowGenerator, 1).expect("a run");
    assert_eq!(load(&paused).generators, 2);
    assert!(!load(&paused).counted_once);
    let twice = load(&paused).planned.expect("a plan");

    // The same script on one load generator, which a person stopped after a minute.
    let clean = generate(Scenario::CleanRun, 1).expect("a run");
    assert_eq!(clean.script, script);
    let short: Vec<u8> = {
        let text = String::from_utf8(clean.results.clone()).expect("UTF-8");
        let kept = text.lines().take(100).map(|line| format!("{line}\n"));
        kept.collect::<String>().into_bytes()
    };
    let stopped = result(&script, &short).await;
    let planned = load(&stopped).planned.expect("a plan");
    assert_eq!(twice.users, planned.users * 2);
    assert!(load(&stopped).most_users < planned.users);

    let clean = result(&script, &clean.results).await;
    assert_eq!(load(&clean).planned, Some(planned));
    assert_eq!(load(&clean).most_users, planned.users);
    assert!(!planned.by_property);
    assert!(share(&clean) > 300_000, "{}", share(&clean));
    let (restless, _) = with(Trouble::NoPauses).await;
    assert!(share(&restless) < 50_000, "{}", share(&restless));

    let without_script = result(&[], &results).await;
    assert_eq!(load(&without_script).planned, None);
}

/// One user goes through 3 requests of 100 ms again and again, and waits so long before each one.
fn loops(waits: [i64; 3], code: impl Fn(i64, usize) -> &'static str) -> (String, String) {
    let requests = (0..3)
        .map(|at| format!(r#"<HTTPSamplerProxy testname="A{at}" enabled="true"/><hashTree/>"#));
    let script = format!(
        r#"<jmeterTestPlan><hashTree><TestPlan testname="Plan" enabled="true"/><hashTree>
        <ThreadGroup testname="Users" enabled="true"/><hashTree>{}</hashTree>
        </hashTree></hashTree></jmeterTestPlan>"#,
        requests.collect::<String>()
    );
    let mut rows =
        "timeStamp,elapsed,label,responseCode,threadName,success,grpThreads,allThreads\n"
            .to_owned();
    let mut at = 1_772_528_400_000_i64;
    for round in 0..200 {
        for (request, wait) in waits.into_iter().enumerate() {
            at += wait;
            let code = code(round, request);
            let success = code == "200";
            writeln!(rows, "{at},100,A{request},{code},Users 1-1,{success},1,1").expect("a row");
            at += 100;
        }
    }
    (script, rows)
}

#[tokio::test]
async fn the_wait_before_the_next_round_is_no_pause() {
    let share = async |waits| {
        let (script, rows) = loops(waits, |_, _| "200");
        let result = result(script.as_bytes(), rows.as_bytes()).await;
        result.load.expect("the load").without_request
    };
    // 10 s before the script starts again, and nothing between its requests.
    assert_eq!(share([10_000, 0, 0]).await, Ratio::new(0).ok());
    let paused = share([10_000, 100, 100]).await.expect("the pauses");
    assert!(
        (390_000..410_000).contains(&paused.millionths()),
        "{paused:?}"
    );
}

#[tokio::test]
async fn failures_of_the_load_generator_decide_only_when_nothing_else_breaks_a_limit() {
    const BIND: &str = "Non HTTP response code: java.net.BindException";
    let decide = async |code: fn(i64, usize) -> &'static str, slas| {
        let (script, rows) = loops([0, 0, 0], code);
        let rows = [rows.as_bytes()];
        let result = result_of(script.as_bytes(), &rows, Some(slas), &[]).await;
        (result.own_failures, result.own_failures_decide)
    };
    let own = |round, request| {
        if round % 4 == 0 && request == 1 {
            BIND
        } else {
            "200"
        }
    };
    let both = |round, request| match (round % 4, request) {
        (0, 1) => BIND,
        (1, 1) => "500",
        _ => "200",
    };
    let errors = "default: { error_rate: 0.01 }";
    assert_eq!(decide(own, errors).await, (50, true));
    assert_eq!(decide(both, errors).await, (50, false));
    // A page that came without a part of it, for want of a port. The server's own words don't count.
    let said = async |code: &str| {
        let (script, rows) = loops([0, 0, 0], both);
        let bind = "Non HTTP response message: java.net.BindException";
        let rows = rows
            .replace("responseCode,", "responseCode,responseMessage,")
            .replace(&format!(",{BIND},"), &format!(",{code},{bind},"))
            .replace(",500,Users", ",500,Error,Users")
            .replace(",200,Users", ",200,OK,Users");
        let result = result_of(script.as_bytes(), &[rows.as_bytes()], None, &[]).await;
        result.own_failures
    };
    assert_eq!((said("200").await, said("500").await), (50, 0));
    // The slow ones aren't those that never left.
    let slow = "default: { avg_ms: 50, error_rate: 0.01 }";
    assert_eq!(decide(own, slow).await, (50, false));
    let (_, rows) = loops([0, 0, 0], own);
    let (script, _) = loops([0, 0, 0], both);
    let result = result_of(script.as_bytes(), &[rows.as_bytes()], None, &[]).await;
    assert!(result.own_failures_decide, "all failures, and no limits");
    let (_, rows) = loops([0, 0, 0], |round, _| if round == 0 { BIND } else { "500" });
    let result = result_of(script.as_bytes(), &[rows.as_bytes()], None, &[]).await;
    assert!(!result.own_failures_decide, "a few of many");
    // Without a broken limit there is nothing to change.
    assert_eq!(
        decide(own, "default: { error_rate: 0.5 }").await,
        (50, false)
    );
}

#[tokio::test]
async fn several_of_the_load_generator_in_one_action_are_one_failed_action() {
    const BIND: &str = "Non HTTP response code: java.net.BindException";
    let requests = (0..3)
        .map(|at| format!(r#"<HTTPSamplerProxy testname="A{at}" enabled="true"/><hashTree/>"#));
    let script = format!(
        r#"<jmeterTestPlan><hashTree><TestPlan testname="Plan" enabled="true"/><hashTree>
        <ThreadGroup testname="Users" enabled="true"/><hashTree>
        <TransactionController testname="Buy" enabled="true"/><hashTree>{}</hashTree>
        </hashTree></hashTree></hashTree></jmeterTestPlan>"#,
        requests.collect::<String>()
    );
    let mut rows =
        "timeStamp,elapsed,label,responseCode,threadName,success,grpThreads,allThreads\n"
            .to_owned();
    let mut at = 1_772_528_400_000_i64;
    for round in 0..200 {
        // 4 of the load generator, and 8 of the application.
        let code = match round {
            0..4 => BIND,
            4..12 => "500",
            _ => "200",
        };
        let (begin, success) = (at, code == "200");
        for request in 0..3 {
            writeln!(rows, "{at},100,A{request},{code},Users 1-1,{success},1,1").expect("a row");
            at += 100;
        }
        writeln!(rows, "{begin},300,Buy,,Users 1-1,{success},1,1").expect("a row");
    }
    let slas = Some("default: { error_rate: 0.03 }");
    let result = result_of(script.as_bytes(), &[rows.as_bytes()], slas, &[]).await;
    assert_eq!(
        (result.own_failures, result.own_failures_decide),
        (12, false)
    );
}

#[tokio::test]
async fn steps_say_how_much_the_run_takes() {
    let data = generate(Scenario::LoadOnly, 1).expect("a scenario");
    let without = result(&data.script, &data.results).await;
    let steps = without.phases.iter();
    let steps: Vec<_> = steps
        .filter(|it| it.phase.kind == PhaseKind::Step)
        .collect();
    let [.., before, last] = &steps[..] else {
        panic!("not two steps");
    };
    assert!(matches!(
        &without.capacity,
        Some(Capacity::WithoutLimits { highest }) if highest.users == last.phase.users
    ));
    // Only the last step is over a limit in the middle of the two.
    let checkouts = without.elements.iter().filter_map(|it| {
        let name = it.names.last().filter(|name| name.starts_with("T04_"))?;
        Some((SampleOf::Element(it.id), name))
    });
    let checkouts: Vec<_> = checkouts.collect();
    let (checkout, name) = &checkouts[0];
    let average = |step: &MeasuredPhase| {
        let mut figures = step.figures.iter();
        let figures = figures.find(|it| it.of == *checkout).expect("its figures");
        figures.average().as_millis()
    };
    let limit = u128::midpoint(average(before), average(last));
    let slas = format!("overrides: {{ \"{name}\": {{ avg_ms: {limit} }} }}");
    let found = result_of(&data.script, &[&data.results], Some(&slas), &[]).await;
    let Some(Capacity::UpTo { kept, broke, .. }) = &found.capacity else {
        panic!("another answer: {:?}", found.capacity);
    };
    let requests = before.figures.iter();
    let requests = requests.filter(|it| it.kind == SampleKind::Request);
    let requests: u64 = requests.map(|it| it.samples).sum();
    let window = before.phase.window;
    let lasted = window.end().as_millis() - window.start().as_millis();
    let throughput = requests * 1_000_000 / u64::try_from(lasted).expect("a length");
    assert_eq!(kept.users, before.phase.users);
    assert_eq!(kept.throughput, Some(throughput));
    assert_eq!(
        (broke.users, broke.how),
        (last.phase.users, HowItBroke::OverLimit)
    );
    // Each group has one.
    let is_checkout = |of| checkouts.iter().any(|(one, _)| one == of);
    assert!(!broke.of.is_empty() && broke.of.iter().all(is_checkout));
}
