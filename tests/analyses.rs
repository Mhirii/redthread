//! The analysis of a run, from the upload to the answer of the route. Figures are compared with
//! plain sorting of the generated rows, and phases, broken limits and incidents with the expected
//! files.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use redthread_core::{
    Amount, AnalysisResult, Breaks, Compared, Edges, ElementId, Figures, FileId, GroupedBy, Judged,
    Limit, Measure, MeasuredPhase, Millis, Outcome, Percentile, PhaseKind, Role, RunId, SampleKind,
    SampleOf, Signal,
};
use redthread_storage::queue::Jobs;
use redthread_storage::{
    AnalysisId, AnalysisKeys, Bytes, FinishedAnalysis, MatchingId, Objects, ReadingId,
};
use redthread_testgen::expected::{self, Expected, IncidentKind, Metric};
use redthread_testgen::{Scenario, elements, generate, samples};
use redthread_tests::desk::{Desk, as_it_comes, path_of};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

const SCENARIOS: [Scenario; 7] = [
    Scenario::CleanRun,
    Scenario::LoginCascade,
    Scenario::ErrorBurst,
    Scenario::GeneralOutage,
    Scenario::Regression,
    Scenario::LoadOnly,
    Scenario::PoolSaturation,
];
const BUCKET: i64 = 10_000;

/// A row of the results, with what it is grouped by: its element or its label.
struct Row {
    group: String,
    start: i64,
    elapsed: u64,
    success: bool,
}

/// Without a script, a user action that the end of the test cut off can't be told from a request.
/// So a label can have figures of both.
fn user_action(label: &str) -> String {
    format!("{label}, as a user action")
}

fn rows(results: &[u8], groups: Option<Vec<String>>) -> Vec<Row> {
    let mut reader = csv::Reader::from_reader(results);
    let lines = reader.deserialize::<BTreeMap<String, String>>();
    let mut rows: Vec<Row> = lines
        .map(|line| {
            let line = line.unwrap();
            let message = &line["responseMessage"];
            Row {
                group: match message.starts_with("Number of samples in transaction") {
                    true => user_action(&line["label"]),
                    false => line["label"].clone(),
                },
                start: line["timeStamp"].parse().unwrap(),
                elapsed: line["elapsed"].parse().unwrap(),
                success: line["success"] == "true",
            }
        })
        .collect();
    if let Some(groups) = groups {
        assert_eq!(rows.len(), groups.len());
        for (row, group) in rows.iter_mut().zip(groups) {
            row.group = group;
        }
    }
    rows
}

/// The smallest time that at least so many percent took at most.
fn percentile(times: &mut [u64], percent: usize) -> u64 {
    times.sort_unstable();
    times[(times.len() * percent).div_ceil(100) - 1]
}

fn check_figures<'a>(
    found: &[Figures],
    name: impl Fn(&Figures) -> String,
    rows: impl Iterator<Item = &'a Row>,
) {
    let mut expected: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for row in rows {
        expected.entry(&row.group).or_default().push(row);
    }
    let named: BTreeMap<String, &Figures> = found.iter().map(|one| (name(one), one)).collect();
    assert_eq!(named.len(), found.len(), "one of each");
    assert!(named.keys().eq(expected.keys()), "{:?}", named.keys());
    for (one, rows) in named.values().zip(expected.values()) {
        let mut times: Vec<u64> = rows.iter().map(|row| row.elapsed).collect();
        assert_eq!(one.samples, rows.len() as u64);
        let failures = rows.iter().filter(|row| !row.success).count();
        assert_eq!(one.failures, failures as u64);
        assert_eq!(one.total.0, times.iter().sum::<u64>());
        for (which, percent) in [(Percentile::P90, 90), (Percentile::P95, 95)] {
            assert_eq!(one.percentiles[&which].0, percentile(&mut times, percent));
        }
    }
}

/// Each phase has the figures of what starts in it.
fn check_phases(phases: &[MeasuredPhase], name: impl Fn(&Figures) -> String + Copy, rows: &[Row]) {
    for phase in phases {
        let window = phase.phase.window;
        // Figures are of whole buckets.
        let start = window.start().as_millis().div_euclid(BUCKET) * BUCKET;
        let end = -(-window.end().as_millis()).div_euclid(BUCKET) * BUCKET;
        let inside = rows.iter().filter(|row| (start..end).contains(&row.start));
        check_figures(&phase.figures, name, inside);
    }
}

/// The result of an analysis that is up to date.
async fn result(desk: &mut Desk) -> AnalysisResult {
    let found = desk.analysis().await;
    assert_eq!(found["state"], "read", "{}", found["state"]);
    serde_json::from_value(found["result"].clone()).unwrap()
}

/// The names from the thread group down, by element.
async fn paths(desk: &mut Desk) -> BTreeMap<ElementId, String> {
    let script = desk.editor.get(&format!("{}/script", desk.run)).await;
    let mut paths: BTreeMap<ElementId, String> = BTreeMap::new();
    for one in script.json()["elements"].as_array().unwrap() {
        let element = &one["element"];
        let id = |field: &str| serde_json::from_value::<Option<ElementId>>(element[field].clone());
        let name = element["name"].as_str().unwrap();
        let path = match id("parent").unwrap() {
            Some(parent) => format!("{} > {name}", paths[&parent]),
            None => name.to_owned(),
        };
        paths.insert(id("id").unwrap().unwrap(), path);
    }
    paths
}

fn kind(kind: expected::PhaseKind) -> PhaseKind {
    match kind {
        expected::PhaseKind::RampUp => PhaseKind::RampUp,
        expected::PhaseKind::Steady => PhaseKind::Steady,
        expected::PhaseKind::Step => PhaseKind::Step,
        expected::PhaseKind::Climb => PhaseKind::Climb,
    }
}

fn label(one: &Figures) -> String {
    match &one.of {
        SampleOf::Label(label) if one.kind == SampleKind::UserAction => user_action(label),
        SampleOf::Label(label) => label.clone(),
        SampleOf::Element(id) => panic!("{id} without a script"),
    }
}

fn samples(result: &AnalysisResult) -> u64 {
    result.figures.iter().map(|one| one.samples).sum()
}

fn id_of(path: &str) -> u128 {
    let id: Uuid = path.rsplit('/').next().unwrap().parse().unwrap();
    id.as_u128()
}

/// Reads a file without the queue, so that what it asks for stays there.
async fn read(desk: &Desk, file: &str) {
    let id = ReadingId {
        file: FileId(id_of(file)),
        version: 1,
    };
    desk.server.jobs().read_file(id).await.unwrap();
}

/// The version of the desk's run that is asked for now.
async fn asked(desk: &Desk, pool: &PgPool) -> AnalysisId {
    let version = sqlx::query_scalar("SELECT version FROM analyses WHERE run_id = $1")
        .bind(Uuid::from_u128(id_of(&desk.run)))
        .fetch_one(pool)
        .await
        .unwrap();
    AnalysisId {
        run: RunId(id_of(&desk.run)),
        version,
    }
}

/// What a worker says at the end, when only its keys matter.
fn finished(keys: &AnalysisKeys) -> Option<FinishedAnalysis<'_>> {
    static NOTHING: Value = Value::Null;
    Some(FinishedAnalysis {
        keys,
        calculation: 1,
        summary: &NOTHING,
        guess: &[],
    })
}

/// How many objects hold rows, and how many a result.
fn stored(desk: &Desk) -> (usize, usize) {
    let keys = desk.server.objects.keys();
    let count = |part: &str| keys.iter().filter(|key| key.contains(part)).count();
    (count("/rows/"), count("/analyses/"))
}

#[sqlx::test(migrations = false)]
async fn every_scenario_gives_its_phases_and_figures(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    for scenario in SCENARIOS {
        desk.next_run().await;
        let data = generate(scenario, 1).unwrap();
        desk.upload("results.jtl", &data.results).await;
        desk.upload("script.jmx", &data.script).await;
        desk.server.work().await;

        let found = result(&mut desk).await;
        assert_eq!(found.grouped_by, GroupedBy::Script);
        let expected: Expected = serde_json::from_str(data.expected).unwrap();
        assert_eq!(found.phases.len(), expected.phases.len(), "{scenario:?}");
        for (found, expected) in found.phases.iter().zip(&expected.phases) {
            let (window, off) = (found.phase.window, BUCKET.unsigned_abs());
            assert_eq!(found.phase.kind, kind(expected.kind), "{scenario:?}");
            let near = |one: i64, other: i64| one.abs_diff(other) <= off;
            assert!(near(
                window.start().as_millis(),
                expected.start.as_millisecond()
            ));
            assert!(near(
                window.end().as_millis(),
                expected.end.as_millisecond()
            ));
        }

        let paths = paths(&mut desk).await;
        let name = |one: &Figures| match &one.of {
            SampleOf::Element(id) => paths[id].clone(),
            SampleOf::Label(label) => panic!("{label} is in the script"),
        };
        let rows = rows(&data.results, Some(elements(scenario, 1).unwrap()));
        check_figures(&found.figures, name, rows.iter());
        check_phases(&found.phases, name, &rows);

        let main = found.main.unwrap();
        assert_eq!(main.kind, SampleKind::UserAction);
        let actions = found.figures.iter();
        let mut actions = actions.filter(|one| one.kind == SampleKind::UserAction);
        let most = actions.clone().map(|one| one.samples).max().unwrap();
        let figures = actions.find(|one| one.of == main.of).unwrap();
        assert_eq!(figures.samples, most);
        let main_name = name(figures);
        for pair in main.points.windows(2) {
            assert_eq!(pair[1].at.as_millis() - pair[0].at.as_millis(), BUCKET);
        }
        for point in &main.points {
            let at = point.at.as_millis();
            let inside = rows
                .iter()
                .filter(|row| row.group == main_name && (at..at + BUCKET).contains(&row.start));
            let mut times: Vec<u64> = inside.map(|row| row.elapsed).collect();
            let p90 = (!times.is_empty()).then(|| percentile(&mut times, 90));
            assert_eq!(point.p90.map(|p90| p90.0), p90);
        }
        let users = main.points.iter().filter_map(|point| point.users).max();
        let peak = if matches!(scenario, Scenario::LoadOnly) {
            60
        } else {
            35
        };
        assert_eq!(users, Some(peak), "{scenario:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn results_alone_are_grouped_by_label(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let nothing = json!({ "state": null, "result": null, "edges": null });
    assert_eq!(desk.analysis().await, nothing);
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    assert_eq!(desk.analysis().await["state"], "waiting");
    desk.server.work().await;
    let found = result(&mut desk).await;
    assert_eq!(found.grouped_by, GroupedBy::Label);
    check_figures(&found.figures, label, rows(&data.results, None).iter());
    assert!(!found.phases.is_empty() && found.main.is_some());

    // A script alone has nothing to analyze.
    desk.next_run().await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    assert_eq!(desk.analysis().await, nothing);
}

/// A full memory, as JMeter writes it.
const LOG: &str = "\
2026-03-02 14:00:02,000 INFO o.a.j.e.StandardJMeterEngine: Running the test!
2026-03-02 14:31:07,412 ERROR o.a.j.t.JMeterThread: Uncaught exception in thread Shop 1-12
java.lang.OutOfMemoryError: Java heap space
";

#[sqlx::test(migrations = false)]
async fn a_log_leaves_the_analysis_as_it_is(options: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let pool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let before = versions(&pool).await;

    let log = desk.upload("jmeter.log", LOG.as_bytes()).await;
    // Neither while it waits nor once it is read.
    assert_eq!(desk.analysis().await["state"], "read");
    desk.server.work().await;
    let run = desk.editor.get(&desk.run.clone()).await.json();
    let files = run["files"].as_array().unwrap();
    let found = files.iter().find(|file| file["kind"] == "log").unwrap();
    assert_eq!(found["state"], "read");
    let problem = &found["outcome"]["problems"][0];
    assert_eq!(
        (&problem["problem"], &problem["line"]),
        (&json!("out_of_memory"), &json!(3))
    );

    // Nor with another timezone, or when it is left out.
    let mut settings = as_it_comes();
    settings["timezone"] = json!("Europe/Zurich");
    let body = json!({ "settings": settings, "left_out": true, "main_script": false });
    let path = format!("{log}/settings");
    let reply = desk.editor.send("PUT", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    desk.server.work().await;
    assert_eq!(versions(&pool).await, before);
}

#[sqlx::test(migrations = false)]
async fn files_that_finish_together_give_one_result(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let one = generate(Scenario::CleanRun, 1).unwrap();
    let two = generate(Scenario::CleanRun, 2).unwrap();
    let first = desk.upload("one.jtl", &one.results).await;
    let second = desk.upload("two.jtl", &two.results).await;
    tokio::join!(read(&desk, &first), read(&desk, &second));
    // Two uploads and two readings asked, and only the last one counts.
    assert_eq!(asked(&desk, &pool).await.version, 4);
    desk.server.work().await;
    let both = result(&mut desk).await;
    let expected = rows(&one.results, None).len() + rows(&two.results, None).len();
    assert_eq!(samples(&both), expected as u64);

    desk.set(&second, as_it_comes(), true).await;
    desk.server.work().await;
    let left = result(&mut desk).await;
    assert_eq!(samples(&left), rows(&one.results, None).len() as u64);
    assert_eq!(stored(&desk), (4, 1));

    // Without any, there is nothing to show, and nothing is kept.
    desk.set(&first, as_it_comes(), true).await;
    desk.server.work().await;
    let none = json!({ "state": "refused", "result": null, "edges": null });
    assert_eq!(desk.analysis().await, none);
    assert_eq!(stored(&desk), (0, 0));
}

#[sqlx::test(migrations = false)]
async fn a_script_that_cannot_be_used_leaves_the_labels(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let results = desk.upload("results.jtl", &data.results).await;
    let script = desk.upload("script.jmx", &data.script).await;
    read(&desk, &results).await;
    read(&desk, &script).await;

    // Five workers die while they match it. Until then, the analysis waits.
    let store = desk.server.store.clone();
    let matching = MatchingId {
        run: RunId(id_of(&desk.run)),
        version: 1,
    };
    for _ in 0..5 {
        store.begin_matching(matching, 5).await.unwrap().unwrap();
        let waiting = asked(&desk, &pool).await;
        assert!(store.begin_analysis(waiting, 5).await.unwrap().is_none());
    }
    store.begin_matching(matching, 5).await.unwrap().unwrap();
    desk.server.work().await;
    let run = desk.editor.get(&desk.run).await.json();
    assert_eq!(run["script"]["state"], "failed");
    assert_eq!(result(&mut desk).await.grouped_by, GroupedBy::Label);

    // Saving a file tries again.
    desk.set(&results, as_it_comes(), false).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await.grouped_by, GroupedBy::Script);

    desk.set(&script, as_it_comes(), true).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await.grouped_by, GroupedBy::Label);

    let broken = desk.upload("broken.jmx", b"<html>not a script").await;
    desk.server.work().await;
    assert_eq!(desk.file(&broken).await["state"], "refused");
    assert_eq!(result(&mut desk).await.grouped_by, GroupedBy::Label);
}

#[sqlx::test(migrations = false)]
async fn it_waits_for_the_choice_between_two_scripts(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    let script = desk.upload("one.jmx", &data.script).await;
    desk.upload("two.jmx", samples::SCRIPT).await;
    desk.server.work().await;
    let waiting = json!({ "state": "waiting", "result": null, "edges": null });
    assert_eq!(desk.analysis().await, waiting);
    desk.choose(&script).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await.grouped_by, GroupedBy::Script);
}

#[sqlx::test(migrations = false)]
async fn a_label_goes_where_a_person_put_it(_: PgPoolOptions, database: PgConnectOptions) {
    const SCRIPT: &str = r#"<jmeterTestPlan version="1.2"><hashTree>
        <TestPlan testname="Plan" enabled="true"/><hashTree>
        <ThreadGroup testname="Group" enabled="true"/><hashTree>
        <HTTPSamplerProxy testname="Pay" enabled="true"/><hashTree/>
        </hashTree></hashTree></hashTree></jmeterTestPlan>"#;
    const RESULTS: &str = "timeStamp,elapsed,label,threadName,success\n\
        1772528400000,12,Old name,Group 1-1,true\n";
    let mut desk = Desk::new(&database).await;
    desk.upload("script.jmx", SCRIPT.as_bytes()).await;
    desk.upload("results.jtl", RESULTS.as_bytes()).await;
    desk.server.work().await;
    let before = result(&mut desk).await;
    assert_eq!(before.figures[0].of, SampleOf::Label("Old name".to_owned()));

    let paths = paths(&mut desk).await;
    let (pay, _) = paths
        .iter()
        .find(|(_, path)| *path == "Group > Pay")
        .unwrap();
    let body = json!({ "label": "Old name", "element": pay });
    let path = format!("{}/script/labels", desk.run);
    let reply = desk.editor.send("PUT", &path, Some(body)).await;
    assert_eq!(reply.status, 204);
    desk.server.work().await;
    let after = result(&mut desk).await;
    assert_eq!(after.figures[0].of, SampleOf::Element(*pay));
}

#[sqlx::test(migrations = false)]
async fn a_second_start_leaves_one_set_of_rows(options: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let file = desk.upload("results.jtl", &data.results).await;
    read(&desk, &file).await;
    let store = desk.server.store.clone();
    let id = asked(&desk, &pool).await;

    // A worker dies after it stored its rows.
    let dead = store.begin_analysis(id, 5).await.unwrap().unwrap();
    let objects = desk.server.objects.clone();
    let upload = objects.start(&dead.keys.rows).await.unwrap();
    let part = Bytes::from_static(b"half of it");
    let tag = objects.send_part(&dead.keys.rows, &upload, 1, part);
    let tags = [(1, tag.await.unwrap())];
    let rows = objects.finish(&dead.keys.rows, &upload, &tags);
    rows.await.unwrap();
    // Another file of it was only half sent.
    let half = objects.start(&dead.keys.needs).await.unwrap();
    let noted = store.note_analysis_upload(id, &dead.keys.needs, &half);
    noted.await.unwrap();
    assert_eq!(objects.held().0, 1);
    desk.server.jobs().analyze_run(id).await.unwrap();
    assert_eq!(objects.held().0, 0, "the half that was sent is gone");
    let first = result(&mut desk).await;
    assert_eq!(stored(&desk), (4, 1));
    let size = objects.size(&dead.keys.rows).await.unwrap().unwrap();
    assert!(size > 1_000, "the rows were written again");

    // It wasn't dead after all, and must not take away what the other one stored.
    let done = finished(&dead.keys);
    assert_eq!(
        store.finish_analysis(id, done).await.unwrap(),
        [""; 0],
        "the same version"
    );
    desk.set(&file, as_it_comes(), true).await;
    desk.set(&file, as_it_comes(), false).await;
    let next = asked(&desk, &pool).await;
    assert_eq!(
        store.finish_analysis(id, done).await.unwrap(),
        [""; 0],
        "the last result until there is a newer one"
    );
    desk.server.jobs().analyze_run(next).await.unwrap();
    assert_eq!(result(&mut desk).await, first);
    assert_eq!(stored(&desk), (4, 1));
    assert_eq!(objects.size(&dead.keys.rows).await.unwrap(), None);
    // Now it is too late, and everything it wrote is to be deleted.
    let unused = store.finish_analysis(id, done).await.unwrap();
    assert_eq!(unused.len(), 5);
    assert!(unused.contains(&dead.keys.rows) && unused.contains(&dead.keys.result));
    assert_eq!(result(&mut desk).await, first);
}

#[sqlx::test(migrations = false)]
async fn a_stop_or_another_file_during_an_analysis_leaves_nothing(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let file = desk.upload("results.jtl", &data.results).await;
    let other = generate(Scenario::Regression, 1).unwrap();
    let replacement = desk.upload("results.jtl", &other.results).await;
    read(&desk, &file).await;
    read(&desk, &replacement).await;
    desk.set(&replacement, as_it_comes(), true).await;
    let objects = desk.server.objects.clone();
    for stops in [true, false] {
        let id = asked(&desk, &pool).await;
        let jobs = desk.server.jobs();
        objects.set_waiting(true);
        let work = tokio::spawn(async move { jobs.analyze_run(id).await });
        while objects.held().0 == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        if stops {
            desk.server.stop.send_replace(true);
        } else {
            desk.set(&file, as_it_comes(), true).await;
            desk.set(&replacement, as_it_comes(), false).await;
        }
        objects.set_waiting(false);
        work.await.unwrap().unwrap();
        desk.server.stop.send_replace(false);
        assert_eq!(desk.analysis().await["state"], "waiting", "stops: {stops}");
        assert_eq!(objects.held().0, 0, "stops: {stops}");
        assert_eq!(stored(&desk), (0, 0), "stops: {stops}");
    }
    desk.server.work().await;
    let found = result(&mut desk).await;
    check_figures(&found.figures, label, rows(&other.results, None).iter());
    assert_eq!(stored(&desk), (4, 1));
}

#[sqlx::test(migrations = false)]
async fn a_worker_that_stops_hands_an_analysis_back(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let file = desk.upload("results.jtl", &data.results).await;
    read(&desk, &file).await;
    let id = asked(&desk, &pool).await;
    let jobs = desk.server.jobs();
    desk.server.stop.send_replace(true);
    jobs.analyze_run(id).await.unwrap();
    desk.server.stop.send_replace(false);
    assert_eq!(desk.analysis().await["state"], "waiting");
    let starts: i32 = sqlx::query_scalar("SELECT starts FROM analyses")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(starts, 0);
    desk.server.work().await;
    result(&mut desk).await;

    // The same while it only needs the stored rows.
    let run = id_of(&desk.run);
    let rows = versions(&pool).await[&run].1.clone();
    confirm_average(&mut desk, 5).await;
    let id = asked(&desk, &pool).await;
    desk.server.stop.send_replace(true);
    jobs.analyze_run(id).await.unwrap();
    desk.server.stop.send_replace(false);
    assert_eq!(desk.analysis().await["state"], "waiting");
    desk.server.work().await;
    assert!(result(&mut desk).await.judged.is_some());
    assert_eq!(versions(&pool).await[&run].1, rows);

    // When S3 is down, it is tried again later, and then given up.
    desk.set(&file, as_it_comes(), true).await;
    desk.set(&file, as_it_comes(), false).await;
    let id = asked(&desk, &pool).await;
    desk.server.objects.set_down(true);
    for state in ["waiting", "waiting", "waiting", "waiting", "failed"] {
        jobs.analyze_run(id).await.unwrap();
        desk.server.objects.set_down(false);
        assert_eq!(desk.analysis().await["state"], state);
        desk.server.objects.set_down(true);
    }
    desk.server.objects.set_down(false);
    // Saving the settings tries again.
    desk.set(&file, as_it_comes(), false).await;
    desk.server.work().await;
    result(&mut desk).await;
}

#[sqlx::test(migrations = false)]
async fn a_new_file_is_read_while_ten_analyses_wait(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let results = b"timeStamp,elapsed,label,success\n1772528400000,12,Pay,true\n";
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    for _ in 0..10 {
        desk.next_run().await;
        let file = desk.upload("results.jtl", results).await;
        read(&desk, &file).await;
    }
    // Every analysis that starts now takes until this is over.
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT FROM analyses FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    desk.next_run().await;
    desk.upload("results.jtl", results).await;

    let (mut editor, run) = (desk.editor.clone(), desk.run.clone());
    let reading = async {
        for _ in 0..1_000 {
            let found = editor.get(&run).await.json();
            if found["files"][0]["state"] == "read" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let found: Value = editor.get(&run).await.json();
        let running: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM graphile_worker._private_jobs
             WHERE locked_at IS NOT NULL AND key LIKE 'analyze %'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        held.rollback().await.unwrap();
        (found["files"][0]["state"].clone(), running)
    };
    let (_, found) = tokio::join!(desk.server.work(), reading);
    assert_eq!(found, (json!("read"), 1));
    let done: i64 = sqlx::query_scalar("SELECT count(*) FROM analyses WHERE state = 'read'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(done, 11);
}

#[sqlx::test(migrations = false)]
async fn only_editors_get_the_result(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    desk.upload("results.jtl", samples::RESULTS).await;
    desk.server.work().await;
    result(&mut desk).await;
    let outsider = desk.server.person("outsider").await;
    let viewer = desk.server.person("viewer").await;
    let role =
        desk.server
            .operator
            .set_role("viewer@example.com", "editor's workspace", Role::View);
    role.await.unwrap();
    for mut person in [outsider, viewer] {
        let reply = person.get(&format!("{}/analysis", desk.run)).await;
        assert_eq!((reply.status, reply.error()), (404, "not_found".into()));
    }
}

/// One request, and a result of it whose label nobody knows.
const SMALL_SCRIPT: &str = r#"<jmeterTestPlan version="1.2"><hashTree>
    <TestPlan testname="Plan" enabled="true"/><hashTree>
    <ThreadGroup testname="Group" enabled="true"/><hashTree>
    <HTTPSamplerProxy testname="Pay" enabled="true"/><hashTree/>
    </hashTree></hashTree></hashTree></jmeterTestPlan>"#;
const SMALL_RESULTS: &str = "timeStamp,elapsed,label,threadName,success\n\
    1772528400000,12,Old name,Group 1-1,true\n";

fn average(millis: u64) -> Value {
    json!({ "average": millis, "percentiles": {}, "error_rate": null })
}

/// Confirms limits for the campaign of the desk.
async fn confirm(desk: &mut Desk, rules: Value) {
    let path = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &path, Some(rules)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
}

async fn confirm_average(desk: &mut Desk, millis: u64) {
    let rules = json!({ "default": average(millis), "overrides": {} });
    confirm(desk, rules).await;
}

/// Confirms the limits that the expected files go by.
async fn confirm_yaml(desk: &mut Desk, yaml: &str) {
    let path = format!("{}/sla/read", desk.campaign);
    let body = json!({ "text": yaml });
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    confirm(desk, reply.json()["rules"].clone()).await;
}

/// The version of each analysis, and the folder of its rows.
async fn versions(pool: &PgPool) -> BTreeMap<u128, (i32, Option<String>)> {
    let rows: Vec<(Uuid, i32, Option<String>)> =
        sqlx::query_as("SELECT run_id, version, rows_key FROM analyses")
            .fetch_all(pool)
            .await
            .unwrap();
    let rows = rows.into_iter();
    rows.map(|(run, version, folder)| (run.as_u128(), (version, folder)))
        .collect()
}

/// The runs that are asked for again since `before`.
async fn asked_since(
    pool: &PgPool,
    before: &BTreeMap<u128, (i32, Option<String>)>,
) -> BTreeSet<u128> {
    let now = versions(pool).await.into_iter();
    let version = |run: &u128| before.get(run).map(|(version, _)| *version);
    now.filter(|(run, (now, _))| version(run) != Some(*now))
        .map(|(run, _)| run)
        .collect()
}

/// Takes the results that people uploaded out of S3, so that nothing can read them again.
async fn lose_results(desk: &Desk, pool: &PgPool) {
    let keys: Vec<String> = sqlx::query_scalar("SELECT object_key FROM files WHERE kind = 'jtl'")
        .fetch_all(pool)
        .await
        .unwrap();
    for key in keys {
        desk.server.objects.delete(&key).await.unwrap();
    }
}

/// The only limit of a result, when there is one for the average.
fn limit(judged: Option<Judged>) -> Limit {
    let verdicts = judged.unwrap().verdicts.verdicts;
    assert_eq!(verdicts.len(), 1, "{verdicts:?}");
    verdicts[0].limit
}

#[sqlx::test(migrations = false)]
async fn every_scenario_gives_its_broken_limits_and_incidents(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    // The same ones for every scenario.
    confirm_yaml(&mut desk, generate(Scenario::CleanRun, 1).unwrap().slas).await;
    for scenario in SCENARIOS {
        // They have a test of their own, against the baseline.
        if matches!(scenario, Scenario::Regression | Scenario::LoadOnly) {
            continue;
        }
        desk.next_run().await;
        let data = generate(scenario, 1).unwrap();
        desk.upload("results.jtl", &data.results).await;
        desk.upload("script.jmx", &data.script).await;
        desk.server.work().await;
        let found = result(&mut desk).await;
        let paths = paths(&mut desk).await;
        let expected: Expected = serde_json::from_str(data.expected).unwrap();
        for one in &found.elements {
            assert_eq!(one.names.join(" > "), paths[&one.id]);
        }
        let consequences = |figures: &[Figures]| -> BTreeMap<String, u64> {
            let figures = figures.iter().filter(|one| one.consequences > 0);
            let named = figures.filter_map(|one| match &one.of {
                SampleOf::Element(id) => Some((paths[id].clone(), one.consequences)),
                SampleOf::Label(_) => None,
            });
            named.collect()
        };
        let whole = consequences(&found.figures);
        let mut parts: BTreeMap<String, u64> = BTreeMap::new();
        for phase in &found.phases {
            for (name, failures) in consequences(&phase.figures) {
                *parts.entry(name).or_default() += failures;
            }
        }
        assert_eq!(whole, parts, "{scenario:?}");
        for expected in &expected.incidents {
            for one in &expected.consequences {
                assert!(
                    whole.contains_key(&one.element),
                    "{scenario:?}: {}",
                    one.element
                );
            }
            if expected.symptom.is_some() {
                for one in &expected.failed_containers {
                    assert!(
                        !whole.contains_key(&one.element),
                        "{scenario:?}: {}",
                        one.element
                    );
                }
            }
        }
        let judged = found.judged.unwrap();

        let verdicts = judged.verdicts.verdicts.iter();
        let over = verdicts.filter(|one| one.run.outcome == Outcome::Broken);
        let over: Vec<_> = over.map(|one| (one.element, one.limit)).collect();
        let names = found.scenarios.iter().map(|one| one.name.as_deref());
        let names: Vec<Option<&str>> = names.collect();
        let groups = [Some("TG_01 - Shoppers"), Some("TG_02 - Stock feed")];
        assert_eq!(names, [None, groups[0], groups[1]], "{scenario:?}");
        let mut broke = Vec::new();
        for row in &found.scenarios[0].rows {
            if let SampleOf::Element(element) = row.of {
                broke.extend(row.broke.iter().map(|&limit| (element, limit)));
            }
        }
        assert_eq!(broke, over, "{scenario:?}");

        let verdicts = judged.verdicts.verdicts.iter();
        let broken: BTreeSet<_> = verdicts
            .filter(|one| one.run.outcome == Outcome::Broken)
            .map(|one| {
                let metric = match one.limit {
                    Limit::Average(_) => Metric::AvgMs,
                    Limit::Percentile(..) => Metric::P90Ms,
                    Limit::ErrorRate(_) => Metric::ErrorRate,
                };
                (paths[&one.element].as_str(), metric)
            })
            .collect();
        let limits = expected.broken_limits.iter();
        let limits: BTreeSet<_> = limits
            .map(|one| (one.element.as_str(), one.metric))
            .collect();
        assert_eq!(broken, limits, "{scenario:?}");

        let incidents = judged.detected.incidents;
        assert_eq!(incidents.len(), expected.incidents.len(), "{scenario:?}");
        for (one, expected) in incidents.iter().zip(&expected.incidents) {
            let signal = match expected.kind {
                IncidentKind::Errors => Signal::Errors,
                IncidentKind::Sla => Signal::Sla,
                IncidentKind::Latency => Signal::Latency,
            };
            assert_eq!((one.signal, one.breaks), (signal, Breaks::Run));
            for (found, expected) in [
                (one.window.start(), expected.cause_window.start),
                (one.window.end(), expected.cause_window.end),
            ] {
                let off = found.as_millis().abs_diff(expected.as_millisecond());
                assert!(off <= 60_000, "{scenario:?}: {off} ms");
            }
            let signs = one.signs.iter();
            let signs = signs.filter(|one| one.measure != Measure::Throughput);
            let affected: BTreeSet<&str> = signs
                .map(|one| match &one.of {
                    SampleOf::Element(id) => paths[id].as_str(),
                    SampleOf::Label(label) => panic!("{label} is in the script"),
                })
                .collect();
            let symptom = expected.symptom.iter().map(|one| one.element.as_str());
            let listed = expected.affected.iter().map(|one| one.element.as_str());
            assert_eq!(affected, symptom.chain(listed).collect(), "{scenario:?}");
            let consequences = one.consequences.keys();
            let consequences: BTreeSet<&str> =
                consequences.map(|one| paths[one].as_str()).collect();
            let listed = expected.consequences.iter();
            let listed = listed.chain(&expected.failed_containers);
            let listed: BTreeSet<&str> = listed.map(|one| one.element.as_str()).collect();
            assert_eq!(consequences, listed, "{scenario:?}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_change_of_one_run_reads_its_results_again(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    // Another run of the campaign, which nothing below is about.
    desk.upload("results.jtl", SMALL_RESULTS.as_bytes()).await;
    desk.next_run().await;
    let results = desk.upload("results.jtl", SMALL_RESULTS.as_bytes()).await;
    let script = desk.upload("script.jmx", SMALL_SCRIPT.as_bytes()).await;
    desk.server.work().await;
    let paths = paths(&mut desk).await;
    let pay = paths.iter().find(|(_, path)| *path == "Group > Pay");
    let (pay, _) = pay.unwrap();

    let labels = format!("{}/script/labels", desk.run);
    let dependencies = format!("{}/script/dependencies", desk.run);
    let settings = format!("{results}/settings");
    let main = format!("{script}/settings");
    let mut other_time = as_it_comes();
    other_time["row_time"] = json!("end");
    let set = |settings: Value, main: bool| json!({ "settings": settings, "left_out": false, "main_script": main });
    for (path, body) in [
        (settings, set(other_time, false)),
        (main, set(as_it_comes(), true)),
        (labels, json!({ "label": "Old name", "element": pay })),
        (
            dependencies,
            json!({ "dependency": Uuid::nil(), "holds": true }),
        ),
    ] {
        let before = versions(&pool).await;
        let reply = desk.editor.send("PUT", &path, Some(body)).await;
        assert!([200, 204].contains(&reply.status), "{path}: {}", reply.body);
        let this = id_of(&desk.run);
        assert_eq!(
            asked_since(&pool, &before).await,
            BTreeSet::from([this]),
            "{path}"
        );
        desk.server.work().await;
        result(&mut desk).await;
        let after = versions(&pool).await;
        assert_eq!(after.len(), 2);
        for (run, (_, folder)) in &after {
            assert_eq!(*folder != before[run].1, *run == this, "{path}");
        }
    }
    // A new file, too.
    let before = versions(&pool).await;
    let more = SMALL_RESULTS.replace("Old name", "Pay");
    desk.upload("more.jtl", more.as_bytes()).await;
    desk.server.work().await;
    let this = BTreeSet::from([id_of(&desk.run)]);
    assert_eq!(asked_since(&pool, &before).await, this);
    assert_eq!(samples(&result(&mut desk).await), 2);
}

#[sqlx::test(migrations = false)]
async fn new_limits_analyze_the_campaign_from_the_stored_rows(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    let campaign = desk.campaign.clone();
    let first = desk.run.clone();
    desk.upload("results.jtl", SMALL_RESULTS.as_bytes()).await;
    desk.next_run().await;
    let refused = desk.upload("results.jtl", SMALL_RESULTS.as_bytes()).await;
    desk.set(&refused, as_it_comes(), true).await;
    desk.next_run().await;
    let cascade = desk.run.clone();
    let results = desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    // Without limits, it stops after the figures.
    let figures = result(&mut desk).await;
    assert_eq!(figures.judged, None);

    confirm_yaml(&mut desk, data.slas).await;
    desk.server.work().await;
    let judged = result(&mut desk).await;
    // The same as when the results are read, with all consequences.
    let before = versions(&pool).await;
    for left_out in [true, false] {
        desk.set(&results, as_it_comes(), left_out).await;
        desk.server.work().await;
    }
    let run = id_of(&cascade);
    assert_ne!(versions(&pool).await[&run].1, before[&run].1);
    assert_eq!(result(&mut desk).await, judged);
    let project = desk.editor.get(&campaign).await.json()["project"].clone();
    let path = format!("/api/projects/{}/campaigns", project.as_str().unwrap());
    let body = json!({ "name": "Next" });
    let next = desk.editor.send("POST", &path, Some(body)).await.json();
    assert_eq!(next["sla"]["confirmed"], false);
    desk.campaign = format!("/api/campaigns/{}", next["id"].as_str().unwrap());
    desk.next_run().await;
    desk.upload("results.jtl", SMALL_RESULTS.as_bytes()).await;
    desk.server.work().await;
    assert_eq!(
        result(&mut desk).await.judged,
        None,
        "nobody confirmed them"
    );

    // The results are gone, so only the rows can say anything.
    lose_results(&desk, &pool).await;
    let before = versions(&pool).await;
    desk.campaign = campaign;
    confirm_average(&mut desk, 1).await;
    let runs = BTreeSet::from([id_of(&first), id_of(&cascade)]);
    assert_eq!(asked_since(&pool, &before).await, runs);
    desk.server.work().await;
    let after = versions(&pool).await;
    for (run, (_, folder)) in &after {
        assert_eq!(*folder, before[run].1, "the rows stay");
    }
    assert_eq!(stored(&desk), (12, 3));
    desk.run = cascade;
    let strict = result(&mut desk).await;
    assert_eq!(strict.figures, figures.figures);
    let of = strict.judged.unwrap().verdicts.verdicts;
    assert!(of.iter().all(|one| one.limit == Limit::Average(Millis(1))));

    confirm_yaml(&mut desk, data.slas).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await, judged);
    let incidents = judged.judged.unwrap().detected.incidents;
    assert!(incidents.iter().any(|one| !one.consequences.is_empty()));

    // Without the rows, the results are needed, and they are gone.
    let folder = after[&id_of(&desk.run)].1.clone().unwrap();
    let objects = desk.server.objects.clone();
    objects.delete(&format!("{folder}/rows")).await.unwrap();
    confirm_average(&mut desk, 2).await;
    desk.server.work().await;
    assert_eq!(desk.analysis().await["state"], "waiting");
    // With them, it reads them again.
    desk.set(&results, as_it_comes(), true).await;
    let others = generate(Scenario::LoginCascade, 2).unwrap();
    desk.upload("again.jtl", &others.results).await;
    desk.server.work().await;
    let folder = versions(&pool).await[&id_of(&desk.run)].1.clone().unwrap();
    objects.delete(&format!("{folder}/rows")).await.unwrap();
    confirm_yaml(&mut desk, data.slas).await;
    desk.server.work().await;
    let again = versions(&pool).await[&id_of(&desk.run)].1.clone().unwrap();
    assert_ne!(again, folder);
    assert!(
        objects
            .size(&format!("{again}/rows"))
            .await
            .unwrap()
            .is_some()
    );
    assert!(result(&mut desk).await.judged.is_some());
}

#[sqlx::test(migrations = false)]
async fn limits_changed_twice_give_one_result_with_the_second(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    desk.upload(
        "results.jtl",
        SMALL_RESULTS.replace("Old name", "Pay").as_bytes(),
    )
    .await;
    desk.upload("script.jmx", SMALL_SCRIPT.as_bytes()).await;
    // Nothing is read yet.
    confirm_average(&mut desk, 3).await;
    desk.server.work().await;
    let found = result(&mut desk).await;
    assert_eq!(limit(found.judged), Limit::Average(Millis(3)));

    confirm_average(&mut desk, 5).await;
    let store = desk.server.store.clone();
    let late = asked(&desk, &pool).await;
    let begun = store.begin_analysis(late, 5).await.unwrap().unwrap();
    let limits = begun.slas.unwrap().default;
    assert_eq!(limits.average, Some(Millis(5)));
    confirm_average(&mut desk, 9).await;
    let waiting: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM graphile_worker._private_jobs WHERE key LIKE 'analyze %'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(waiting, 1);

    // The first one is too late, and must not take the rows with it.
    let keys = begun.stored.unwrap().keys;
    let unused = store.finish_analysis(late, finished(&keys)).await.unwrap();
    assert_eq!(unused, std::slice::from_ref(&keys.result));
    desk.server.work().await;
    let found = result(&mut desk).await;
    assert_eq!(limit(found.judged), Limit::Average(Millis(9)));
    assert_eq!(stored(&desk), (4, 1));
    let unused = store.finish_analysis(late, finished(&keys)).await.unwrap();
    assert_eq!(unused, [keys.result]);

    // A file that changed in between: the rows are written again, and the limits still count.
    let file = desk.upload("more.jtl", SMALL_RESULTS.as_bytes()).await;
    desk.server.work().await;
    let before = versions(&pool).await;
    desk.set(&file, as_it_comes(), true).await;
    confirm_average(&mut desk, 7).await;
    desk.server.work().await;
    let found = result(&mut desk).await;
    assert_eq!(samples(&found), 1);
    assert_eq!(limit(found.judged), Limit::Average(Millis(7)));
    let run = id_of(&desk.run);
    assert_ne!(versions(&pool).await[&run].1, before[&run].1);
    assert_eq!(stored(&desk), (4, 1));
}

#[sqlx::test(migrations = false)]
async fn the_hourly_job_finds_old_and_missing_analyses(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let mut runs = Vec::new();
    for _ in 0..4 {
        desk.upload("results.jtl", SMALL_RESULTS.as_bytes()).await;
        runs.push(desk.run.clone());
        desk.next_run().await;
    }
    // The last one has no results.
    desk.upload("script.jmx", SMALL_SCRIPT.as_bytes()).await;
    desk.server.work().await;
    let [old, never, failed, _] = &runs[..] else {
        panic!("{runs:?}");
    };
    for (query, run) in [
        ("UPDATE analyses SET calculation = 1 WHERE run_id = $1", old),
        ("DELETE FROM analyses WHERE run_id = $1", never),
        (
            "UPDATE analyses SET calculation = 1, state = 'failed' WHERE run_id = $1",
            failed,
        ),
    ] {
        let query = sqlx::query(query).bind(Uuid::from_u128(id_of(run)));
        assert_eq!(query.execute(&pool).await.unwrap().rows_affected(), 1);
    }

    let before = versions(&pool).await;
    let wanted = BTreeSet::from([id_of(old), id_of(never)]);
    desk.server.jobs().clean_up().await.unwrap();
    assert_eq!(asked_since(&pool, &before).await, wanted);
    let once = versions(&pool).await;
    desk.server.jobs().clean_up().await.unwrap();
    assert_eq!(versions(&pool).await, once, "they wait for their turn");
    // Unless their jobs are lost.
    sqlx::query("DELETE FROM graphile_worker._private_jobs WHERE key LIKE 'analyze %'")
        .execute(&pool)
        .await
        .unwrap();
    desk.server.jobs().clean_up().await.unwrap();
    assert_eq!(asked_since(&pool, &once).await, wanted);

    desk.server.work().await;
    let folder = &versions(&pool).await[&id_of(old)].1;
    assert_ne!(
        *folder,
        before[&id_of(old)].1,
        "the results were read again"
    );
    for run in [old, never] {
        desk.run.clone_from(run);
        result(&mut desk).await;
    }
    desk.run.clone_from(failed);
    assert_eq!(desk.analysis().await["state"], "failed");
    let done = versions(&pool).await;
    desk.server.jobs().clean_up().await.unwrap();
    assert_eq!(versions(&pool).await, done, "all of them are up to date");
}

#[sqlx::test(migrations = false)]
async fn the_main_action_breaks_its_limit_most(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let before = result(&mut desk).await;
    let usual = before.main.unwrap().of;
    let paths = paths(&mut desk).await;
    let actions = before.figures.iter();
    let mut others: Vec<&Figures> = actions
        .filter(|one| {
            let outermost =
                matches!(&one.of, SampleOf::Element(id) if paths[id].matches(" > ").count() == 1);
            one.kind == SampleKind::UserAction && outermost && one.of != usual
        })
        .collect();
    others.sort_by_key(|one| one.total.0 / one.samples);
    let (fast, slow) = (others[0], others[others.len() - 1]);
    assert_ne!(fast.of, slow.of);

    let name = |one: &Figures| match &one.of {
        SampleOf::Element(id) => paths[id].rsplit(" > ").next().unwrap().to_owned(),
        SampleOf::Label(label) => panic!("{label} is in the script"),
    };
    let none = json!({ "average": null, "percentiles": {}, "error_rate": null });
    let overrides = json!({ name(fast): average(1), name(slow): average(1) });
    confirm(
        &mut desk,
        json!({ "default": none, "overrides": overrides }),
    )
    .await;
    desk.server.work().await;
    let main = result(&mut desk).await.main.unwrap();
    assert_eq!(main.of, slow.of);
    assert!(main.points.iter().any(|point| point.p90.is_some()));

    // When all of them hold, it is the usual one again.
    confirm_average(&mut desk, 600_000).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await.main.unwrap().of, usual);
}

/// Sets the type of the desk's run.
async fn set_kind(desk: &mut Desk, kind: Option<&str>) {
    let body = json!({ "name": null, "kind": kind });
    let path = desk.run.clone();
    let reply = desk.editor.send("PUT", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
}

/// The desk's run next to the baseline of its campaign.
async fn against(desk: &mut Desk, run: &str) -> Option<Compared> {
    run.clone_into(&mut desk.run);
    result(desk).await.judged.unwrap().against
}

/// 300 requests that all take so long.
fn steady(millis: u64) -> String {
    let mut results = "timeStamp,elapsed,label,threadName,success\n".to_owned();
    for number in 0..300_i64 {
        let start = 1_772_528_400_000 + number * 1_000;
        results += &format!("{start},{millis},Pay,Group 1-1,true\n");
    }
    results
}

/// The median before and now, and whether it is better.
type Differs = Option<(u64, u64, bool)>;

/// The baseline of a run, and how the only request differs.
fn medians(compared: Option<Compared>) -> Option<(u128, Differs)> {
    let compared = compared?;
    let comparison = compared.comparison;
    assert_eq!((comparison.compared, comparison.elements), (1, 1));
    assert!(compared.same_scripts && compared.same_load);
    let worse = comparison.differences.iter().filter(|one| !one.is_better);
    assert_eq!(comparison.incidents.len(), worse.count());
    let millis = |amount| match amount {
        Amount::Time { millis } => millis.0,
        other => panic!("{other:?} is no time"),
    };
    let differs = match &comparison.differences[..] {
        [] => None,
        [one] => Some((millis(one.before), millis(one.now), one.is_better)),
        more => panic!("{more:?}"),
    };
    Some((compared.baseline.0, differs))
}

/// Three analyzed runs of a campaign with limits that hold. Their request takes 100, 200 and 400 ms.
async fn three_runs(desk: &mut Desk) -> [String; 3] {
    confirm_average(desk, 600_000).await;
    let mut runs = Vec::new();
    for millis in [100, 200, 400] {
        if millis > 100 {
            desk.next_run().await;
        }
        desk.upload("results.jtl", steady(millis).as_bytes()).await;
        desk.upload("script.jmx", SMALL_SCRIPT.as_bytes()).await;
        runs.push(desk.run.clone());
    }
    desk.server.work().await;
    runs.try_into().unwrap()
}

/// Every run was analyzed so many times since `before`, from the rows it had.
async fn analyzed_from_the_rows(
    pool: &PgPool,
    before: &BTreeMap<u128, (i32, Option<String>)>,
    times: i32,
) {
    let after = versions(pool).await;
    assert_eq!(after.len(), before.len());
    for (run, (version, folder)) in &after {
        assert_eq!(*version, before[run].0 + times);
        assert_eq!(*folder, before[run].1, "the rows stay");
    }
}

#[sqlx::test(migrations = false)]
async fn a_regression_only_shows_against_the_baseline(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let clean = desk.run.clone();
    set_kind(&mut desk, Some("baseline")).await;
    let mut runs = Vec::new();
    for scenario in [Scenario::CleanRun, Scenario::Regression, Scenario::LoadOnly] {
        if scenario != Scenario::CleanRun {
            desk.next_run().await;
        }
        let data = generate(scenario, 1).unwrap();
        desk.upload("results.jtl", &data.results).await;
        desk.upload("script.jmx", &data.script).await;
        if scenario == Scenario::LoadOnly {
            // One injector alone has no request with 200 samples in a step.
            let second = generate(scenario, 2).unwrap();
            desk.upload("second.jtl", &second.results).await;
        }
        runs.push((desk.run.clone(), data));
    }
    let [_, (regression, data), (load_only, _)] = &runs[..] else {
        panic!("{} runs", runs.len());
    };
    desk.server.work().await;
    desk.run.clone_from(regression);
    assert_eq!(result(&mut desk).await.judged, None, "nobody set limits");
    confirm_yaml(&mut desk, data.slas).await;
    desk.server.work().await;

    assert_eq!(against(&mut desk, &clean).await, None, "with itself");
    desk.run.clone_from(regression);
    let paths = paths(&mut desk).await;
    let judged = result(&mut desk).await.judged.unwrap();
    assert_eq!(judged.detected.incidents, [], "alone");
    let compared = judged.against.unwrap();
    assert_eq!(compared.baseline, RunId(id_of(&clean)));
    assert!(compared.same_scripts && compared.same_load);
    let comparison = compared.comparison;
    let [incident] = &comparison.incidents[..] else {
        panic!("{:#?}", comparison.incidents);
    };
    assert_eq!(incident.signal, Signal::Latency);
    let expected: Expected = serde_json::from_str(data.expected).unwrap();
    let expected = expected.against_baseline.unwrap().incidents;
    let expected = &expected[0];
    for (found, expected) in [
        (incident.window.start(), expected.cause_window.start),
        (incident.window.end(), expected.cause_window.end),
    ] {
        let off = found.as_millis().abs_diff(expected.as_millisecond());
        assert!(off <= 60_000, "{off} ms");
    }
    let name = |of: &SampleOf| match of {
        SampleOf::Element(id) => paths[id].as_str(),
        SampleOf::Label(label) => panic!("{label} is in the script"),
    };
    let listed = expected.affected.iter().map(|one| one.element.as_str());
    let listed: BTreeSet<&str> = listed.collect();
    let signs = incident.signs.iter().map(|one| name(&one.of));
    assert_eq!(signs.collect::<BTreeSet<_>>(), listed);
    // The page lists the same without the incident.
    let differences = comparison.differences.iter();
    let differing = differences.clone().map(|one| name(&one.of));
    assert_eq!(differing.collect::<BTreeSet<_>>(), listed);
    for one in differences {
        assert!(!one.is_better);
        assert_eq!(one.phase, incident.phases[0]);
    }

    // Other scripts and more users, and still no incident.
    desk.run.clone_from(load_only);
    let judged = result(&mut desk).await.judged.unwrap();
    assert_eq!(judged.detected.incidents, []);
    let compared = judged.against.unwrap();
    assert_eq!(compared.comparison.incidents, []);
    assert!(!compared.same_scripts && !compared.same_load);
    let users = (
        compared.comparison.users,
        compared.comparison.baseline_users,
    );
    assert_eq!(users, (120, 35));
    let comparison = compared.comparison;
    assert!(comparison.compared > 0);
    assert_eq!(comparison.phases, [1], "the clean run has only one level");
    assert_eq!(comparison.differences, []);
}

#[sqlx::test(migrations = false)]
async fn another_baseline_compares_every_run_again(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let runs = three_runs(&mut desk).await;
    let [first, second, third] = &runs;
    for run in &runs {
        assert_eq!(against(&mut desk, run).await, None, "there is no baseline");
    }
    // Only the stored rows can say anything from here on.
    lose_results(&desk, &pool).await;

    let before = versions(&pool).await;
    desk.run.clone_from(first);
    set_kind(&mut desk, Some("baseline")).await;
    desk.server.work().await;
    analyzed_from_the_rows(&pool, &before, 1).await;
    let baseline = id_of(first);
    assert_eq!(against(&mut desk, first).await, None);
    for (run, now) in [(second, 200), (third, 400)] {
        let found = medians(against(&mut desk, run).await);
        assert_eq!(found, Some((baseline, Some((100, now, false)))));
    }

    // The lowest number counts, so neither a second one nor a name changes anything.
    let before = versions(&pool).await;
    desk.run.clone_from(third);
    set_kind(&mut desk, Some("baseline")).await;
    let body = json!({ "name": "Monday", "kind": "baseline" });
    let reply = desk.editor.send("PUT", first, Some(body)).await;
    assert_eq!(reply.status, 200);
    assert_eq!(versions(&pool).await, before);

    desk.run.clone_from(first);
    set_kind(&mut desk, Some("load")).await;
    desk.server.work().await;
    analyzed_from_the_rows(&pool, &before, 1).await;
    let baseline = id_of(third);
    assert_eq!(against(&mut desk, third).await, None);
    for (run, now) in [(first, 100), (second, 200)] {
        let found = medians(against(&mut desk, run).await);
        assert_eq!(found, Some((baseline, Some((400, now, true)))));
    }

    // One that began with the old baseline comes too late.
    confirm_average(&mut desk, 500_000).await;
    let store = desk.server.store.clone();
    desk.run.clone_from(second);
    let late = asked(&desk, &pool).await;
    let begun = store.begin_analysis(late, 5).await.unwrap().unwrap();
    assert_eq!(begun.baseline.unwrap().run, RunId(baseline));
    desk.run.clone_from(third);
    set_kind(&mut desk, None).await;
    let keys = begun.stored.unwrap().keys;
    let unused = store.finish_analysis(late, finished(&keys)).await.unwrap();
    assert_eq!(unused, [keys.result]);
    desk.server.work().await;
    for run in &runs {
        assert_eq!(against(&mut desk, run).await, None, "there is none again");
    }
}

#[sqlx::test(migrations = false)]
async fn new_limits_analyze_the_baseline_and_the_others_once(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let runs = three_runs(&mut desk).await;
    // Not the first run, so that one is analyzed before the baseline and one after it.
    desk.run.clone_from(&runs[1]);
    set_kind(&mut desk, Some("baseline")).await;
    desk.server.work().await;
    let before = versions(&pool).await;
    confirm_average(&mut desk, 500_000).await;
    desk.server.work().await;
    analyzed_from_the_rows(&pool, &before, 1).await;
    let baseline = id_of(&runs[1]);
    for (run, differs) in [(&runs[0], (200, 100, true)), (&runs[2], (200, 400, false))] {
        let found = medians(against(&mut desk, run).await);
        assert_eq!(found, Some((baseline, Some(differs))));
        let judged = result(&mut desk).await.judged;
        assert_eq!(limit(judged), Limit::Average(Millis(500_000)));
    }
}

#[sqlx::test(migrations = false)]
async fn new_figures_of_the_baseline_compare_the_others_again(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let [first, second, third] = three_runs(&mut desk).await;
    desk.run.clone_from(&first);
    set_kind(&mut desk, Some("baseline")).await;
    desk.server.work().await;
    let old = path_of_results(&mut desk).await;

    // The same figures again concern nobody else.
    let before = versions(&pool).await;
    desk.set(&old, as_it_comes(), true).await;
    desk.set(&old, as_it_comes(), false).await;
    desk.server.work().await;
    let own = BTreeSet::from([id_of(&first)]);
    assert_eq!(asked_since(&pool, &before).await, own);

    let before = versions(&pool).await;
    desk.set(&old, as_it_comes(), true).await;
    let new = desk.upload("new.jtl", steady(300).as_bytes()).await;
    assert_eq!(asked_since(&pool, &before).await, own);
    desk.server.work().await;
    let after = versions(&pool).await;
    assert_ne!(after[&id_of(&first)].1, before[&id_of(&first)].1);
    let baseline = id_of(&first);
    for (run, differs) in [(&second, (300, 200, true)), (&third, (300, 400, false))] {
        let (version, folder) = &after[&id_of(run)];
        let (version_before, folder_before) = &before[&id_of(run)];
        assert_eq!(*version, version_before + 1);
        assert_eq!(folder, folder_before, "the rows stay");
        let found = medians(against(&mut desk, run).await);
        assert_eq!(found, Some((baseline, Some(differs))));
    }

    // Without any figures there is nothing to compare with.
    desk.run.clone_from(&first);
    desk.set(&new, as_it_comes(), true).await;
    desk.server.work().await;
    assert_eq!(desk.analysis().await["state"], "refused");
    for run in [&second, &third] {
        assert_eq!(against(&mut desk, run).await, None);
    }
}

/// The results of the desk's run, as a path.
async fn path_of_results(desk: &mut Desk) -> String {
    let files = desk.files().await;
    let mut files = files.as_array().unwrap().iter();
    let results = files.find(|file| file["name"] == "results.jtl").unwrap();
    path_of(results)
}

/// Where the phases of a result begin and end, in milliseconds.
fn edges_of(found: &AnalysisResult) -> Vec<i64> {
    let mut windows = found.phases.iter().map(|one| one.phase.window);
    let starts = windows.clone().map(|one| one.start().as_millis());
    let end = windows.next_back().unwrap().end().as_millis();
    starts.chain([end]).collect()
}

/// Asks for other edges between the phases of the desk's run, and returns the status and the code.
async fn move_to(desk: &mut Desk, guess: &Value, edges: &[i64]) -> (u16, String) {
    let body = json!({ "edges": edges, "guess": guess });
    let path = format!("{}/phases", desk.run);
    let reply = desk.editor.send("PUT", &path, Some(body)).await;
    let code = if reply.status == 204 {
        String::new()
    } else {
        reply.error()
    };
    (reply.status, code)
}

/// Moves one edge between the phases of the desk's run, counted from 0, as the page does with the
/// result that it shows. Returns where it is then.
async fn move_edge(desk: &mut Desk, which: usize, by: Duration) -> i64 {
    let shown = desk.analysis().await["result"].clone();
    let result: AnalysisResult = serde_json::from_value(shown.clone()).unwrap();
    let mut all = edges_of(&result);
    let [_, edges @ .., _] = &mut all[..] else {
        panic!("{:?}", result.guess);
    };
    edges[which] += i64::try_from(by.as_millis()).unwrap();
    let moved = move_to(desk, &shown["guess"], edges).await;
    assert_eq!(moved, (204, String::new()));
    edges[which]
}

async fn back_to_the_guess(desk: &mut Desk) {
    let path = format!("{}/phases", desk.run);
    let reply = desk.editor.send("DELETE", &path, None).await;
    assert_eq!(reply.status, 204, "{}", reply.body);
}

const MINUTE: Duration = Duration::from_secs(60);

#[sqlx::test(migrations = false)]
async fn a_moved_edge_changes_the_figures_per_phase(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::CleanRun, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let guessed = result(&mut desk).await;
    assert_eq!(guessed.edges, Edges::Guessed);
    let phases: Vec<_> = guessed.phases.iter().map(|one| one.phase).collect();
    assert_eq!(guessed.guess, phases);
    // Only the stored rows can say anything from here on.
    lose_results(&desk, &pool).await;

    let before = versions(&pool).await;
    let edge = move_edge(&mut desk, 0, 5 * MINUTE).await;
    // The last result stays, and says where the edge is going.
    let waiting = desk.analysis().await;
    assert_eq!(waiting["state"], "waiting");
    assert_eq!(waiting["result"]["edges"], "guessed");
    assert_eq!(waiting["edges"], json!([edge]));
    desk.server.work().await;
    analyzed_from_the_rows(&pool, &before, 1).await;
    let moved = result(&mut desk).await;
    assert_eq!(moved.edges, Edges::Moved);
    assert_eq!(moved.guess, guessed.guess);
    let [start, _, end] = edges_of(&guessed)[..] else {
        panic!("{phases:?}");
    };
    assert_eq!(edges_of(&moved), [start, edge, end]);
    for (moved, guessed) in moved.phases.iter().zip(&phases) {
        assert_eq!(moved.phase.kind, guessed.kind);
        assert_eq!(moved.phase.users, 35, "everyone is there in both now");
    }
    let paths = paths(&mut desk).await;
    let name = |one: &Figures| match &one.of {
        SampleOf::Element(id) => paths[id].clone(),
        SampleOf::Label(label) => panic!("{label} is in the script"),
    };
    let elements = elements(Scenario::CleanRun, 1).unwrap();
    check_phases(&moved.phases, name, &rows(&data.results, Some(elements)));
    assert_eq!(moved.figures, guessed.figures);

    // New limits don't take them back.
    confirm_yaml(&mut desk, data.slas).await;
    desk.server.work().await;
    let judged = result(&mut desk).await;
    assert_eq!(
        (judged.edges, &judged.phases),
        (Edges::Moved, &moved.phases)
    );
    assert!(judged.judged.is_some());

    back_to_the_guess(&mut desk).await;
    assert_eq!(desk.analysis().await["edges"], Value::Null);
    desk.server.work().await;
    let back = result(&mut desk).await;
    assert_eq!((back.edges, back.phases), (Edges::Guessed, guessed.phases));
    // Once more has nothing to do.
    let before = versions(&pool).await;
    back_to_the_guess(&mut desk).await;
    assert_eq!(versions(&pool).await, before);
}

#[sqlx::test(migrations = false)]
async fn the_login_incident_names_its_new_phase(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    confirm_yaml(&mut desk, data.slas).await;
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let guessed = result(&mut desk).await.judged.unwrap();
    // Login fails from the 10th to the 13th minute, and now the ramp-up lasts for 16.
    move_edge(&mut desk, 0, 14 * MINUTE).await;
    desk.server.work().await;
    let found = result(&mut desk).await;
    assert_eq!(found.edges, Edges::Moved);
    let moved = found.judged.unwrap();

    let ([before], [after]) = (
        &guessed.detected.incidents[..],
        &moved.detected.incidents[..],
    ) else {
        panic!("{:#?}", moved.detected.incidents);
    };
    assert_eq!(
        (&before.phases[..], &after.phases[..]),
        (&[1][..], &[0][..])
    );
    assert_eq!(after.signal, before.signal);
    assert_eq!(after.breaks, before.breaks);
    assert_eq!(after.course, before.course);
    assert_eq!(after.window, before.window);
    // It is over while the ramp-up still lasts, so it now counts as a warm-up.
    assert_eq!(
        (before.ramp, after.ramp),
        (None, Some(redthread_core::Ramp::WarmUp))
    );
    assert_eq!(after.samples, before.samples);
    assert_eq!(after.consequences, before.consequences);
    // Requests per thread are only looked at on a level, so these can go.
    let signs = |incident: &redthread_core::Incident| {
        let signs = incident.signs.iter().cloned();
        let signs = signs.filter(|one| one.measure != Measure::Throughput);
        signs.collect::<Vec<_>>()
    };
    assert_eq!(signs(after), signs(before));

    // The verdict of the run is the same, and the limits break in the other phase.
    let (before, after) = (&guessed.verdicts.verdicts, &moved.verdicts.verdicts);
    assert_eq!(before.len(), after.len());
    let outcome = |phase: &Option<redthread_core::LimitCheck>| phase.map(|one| one.outcome);
    let mut broken = 0;
    for (before, after) in before.iter().zip(after) {
        assert_eq!((before.element, before.run), (after.element, after.run));
        if before.run.outcome == Outcome::Broken {
            broken += 1;
            assert_eq!(outcome(&before.phases[1]), Some(Outcome::Broken));
            assert_eq!(outcome(&after.phases[0]), Some(Outcome::Broken));
            assert_ne!(outcome(&after.phases[1]), Some(Outcome::Broken));
        }
    }
    assert_eq!(broken, 3);
}

#[sqlx::test(migrations = false)]
async fn edges_that_do_not_fit_are_refused(options: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let changed = (409, "phases_changed".to_owned());
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let file = desk.upload("results.jtl", &data.results).await;
    desk.server.work().await;
    let found = result(&mut desk).await;
    let guess = json!(found.guess);
    let [start, edge, end] = edges_of(&found)[..] else {
        panic!("{:?}", found.guess);
    };
    let before = versions(&pool).await;
    for wrong in [
        &[][..],
        &[edge, edge + BUCKET],
        &[start],
        &[end],
        &[start - BUCKET],
        &[end + BUCKET],
        &[edge + 1],
        &[i64::MIN],
        &[i64::MAX],
    ] {
        let refused = move_to(&mut desk, &guess, wrong).await;
        assert_eq!(refused, (422, "bad_edges".to_owned()), "{wrong:?}");
    }
    // They fit the guess that they come with, but that isn't the one of the run.
    let mut other = guess.clone();
    other[0]["users"] = json!(1);
    assert_eq!(move_to(&mut desk, &other, &[edge]).await, changed);
    let path = format!("{}/phases", desk.run);
    let body = json!({ "edges": [edge] });
    let reply = desk.editor.send("PUT", &path, Some(body)).await;
    assert_eq!((reply.status, reply.error()), (400, "bad_request".into()));

    // Whoever may not know the run gets nothing from it.
    let outsider = desk.server.person("outsider").await;
    let viewer = desk.server.person("viewer").await;
    let operator = &desk.server.operator;
    let role = operator.set_role("viewer@example.com", "editor's workspace", Role::View);
    role.await.unwrap();
    for mut person in [outsider, viewer] {
        let body = json!({ "edges": [edge], "guess": guess });
        for (method, body) in [("PUT", Some(body)), ("DELETE", None)] {
            let reply = person.send(method, &path, body).await;
            assert_eq!((reply.status, reply.error()), (404, "not_found".into()));
        }
    }
    assert_eq!(versions(&pool).await, before, "nothing was asked for");

    // Another file is on its way, so the guess is about to change.
    desk.upload("more.jtl", SMALL_RESULTS.as_bytes()).await;
    assert_eq!(move_to(&mut desk, &guess, &[edge]).await, changed);
    // A run without results has no phases.
    desk.set(&file, as_it_comes(), true).await;
    desk.next_run().await;
    assert_eq!(move_to(&mut desk, &guess, &[edge]).await, changed);
}

#[sqlx::test(migrations = false)]
async fn moved_edges_only_count_for_their_files(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    let script = desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let edge = move_edge(&mut desk, 0, MINUTE).await;
    desk.server.work().await;
    let moved = result(&mut desk).await;
    assert_eq!(moved.edges, Edges::Moved);

    // A correction is no other file.
    let labels = format!("{}/script/labels", desk.run);
    let body = json!({ "label": "Nothing has it", "element": null });
    let reply = desk.editor.send("PUT", &labels, Some(body)).await;
    assert_eq!(reply.status, 204);
    desk.server.work().await;
    assert_eq!(result(&mut desk).await, moved);

    desk.set(&script, as_it_comes(), true).await;
    desk.server.work().await;
    let other = result(&mut desk).await;
    assert_eq!(other.edges, Edges::SetAside);
    let phases: Vec<_> = other.phases.iter().map(|one| one.phase).collect();
    assert_eq!(other.guess, phases);
    assert_eq!(desk.analysis().await["edges"], Value::Null);

    // The same files again, so they count again.
    desk.set(&script, as_it_comes(), false).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await, moved);
    assert_eq!(desk.analysis().await["edges"], json!([edge]));

    // Moved for the other files, they take the place of the first ones.
    desk.set(&script, as_it_comes(), true).await;
    desk.server.work().await;
    move_edge(&mut desk, 0, 2 * MINUTE).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await.edges, Edges::Moved);
    desk.set(&script, as_it_comes(), false).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await.edges, Edges::SetAside);
    back_to_the_guess(&mut desk).await;
    desk.server.work().await;
    let guessed = result(&mut desk).await;
    assert_eq!(guessed.edges, Edges::Guessed);
    assert_eq!(guessed.guess, moved.guess);
}

#[sqlx::test(migrations = false)]
async fn moved_edges_of_the_baseline_compare_the_others_again(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let baseline = desk.run.clone();
    set_kind(&mut desk, Some("baseline")).await;
    for scenario in [Scenario::CleanRun, Scenario::Regression] {
        if scenario != Scenario::CleanRun {
            desk.next_run().await;
        }
        let data = generate(scenario, 1).unwrap();
        desk.upload("results.jtl", &data.results).await;
        desk.upload("script.jmx", &data.script).await;
    }
    let other = desk.run.clone();
    confirm_average(&mut desk, 600_000).await;
    desk.server.work().await;

    // An analysis that began before the edge moved comes too late.
    desk.run.clone_from(&baseline);
    confirm_average(&mut desk, 500_000).await;
    let store = desk.server.store.clone();
    let late = asked(&desk, &pool).await;
    let begun = store.begin_analysis(late, 5).await.unwrap().unwrap();
    assert!(begun.edges.is_none());
    // While it waits, the guess on the page is still the right one.
    let edge = move_edge(&mut desk, 0, MINUTE).await;
    let keys = begun.stored.unwrap().keys;
    let unused = store.finish_analysis(late, finished(&keys)).await.unwrap();
    assert_eq!(unused, [keys.result]);
    desk.server.work().await;
    let found = result(&mut desk).await;
    assert_eq!((found.edges, edges_of(&found)[1]), (Edges::Moved, edge));
    let paths = paths(&mut desk).await;
    let name = |one: &Figures| match &one.of {
        SampleOf::Element(id) => paths[id].clone(),
        SampleOf::Label(label) => panic!("{label} is in the script"),
    };
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let elements = elements(Scenario::CleanRun, 1).unwrap();
    check_phases(&found.phases, name, &rows(&data.results, Some(elements)));

    let before = versions(&pool).await;
    move_edge(&mut desk, 0, MINUTE).await;
    let own = BTreeSet::from([id_of(&baseline)]);
    assert_eq!(asked_since(&pool, &before).await, own, "it comes first");
    desk.server.work().await;
    analyzed_from_the_rows(&pool, &before, 1).await;
    let compared = against(&mut desk, &other).await.unwrap();
    assert_eq!(compared.baseline, RunId(id_of(&baseline)));
    assert!(compared.comparison.phases.contains(&1));
    assert!(!compared.comparison.incidents.is_empty());

    // Its own edges count too. Now its last phase is too short to be compared.
    move_edge(&mut desk, 0, 17 * MINUTE).await;
    desk.server.work().await;
    let comparison = against(&mut desk, &other).await.unwrap().comparison;
    assert!(!comparison.phases.contains(&1));
    assert!(comparison.differences.iter().all(|one| one.phase == 0));
}

/// Changes the board of the desk's campaign.
async fn on_board(desk: &mut Desk, what: &str, mut body: Value) {
    body["batch"] = json!(Uuid::new_v4());
    let path = format!("{}/board/{what}", desk.campaign);
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
}

/// Puts an open card on the board that leaves this time out of the desk's run, in minutes since the
/// test began. Returns the change that confirms it.
async fn card_without(desk: &mut Desk, level: &str, minutes: [i64; 2]) -> Value {
    let start = result(desk).await.guess[0].window.start().as_millis();
    let [start, end] = minutes.map(|minutes| start + minutes * 60_000);
    let (problem, card) = (Uuid::new_v4(), Uuid::new_v4());
    let run = desk.run.rsplit('/').next().unwrap().to_owned();
    let ops = json!([
        { "type": "add_problem", "id": problem, "name": "The network", "place": null },
        {
            "type": "add_node", "id": card, "home": { "problem": problem, "place": null },
            "level": level,
            "content": { "title": "Our own proxy", "body": "", "by_person": [], "kind": {
                "type": "hypothesis", "runs": [run], "status": { "type": "open" },
                "would_settle": "",
                "left_out": { "run": run, "window": { "start": start, "end": end } },
            } },
        },
    ]);
    on_board(desk, "changes", json!({ "ops": ops })).await;
    let verdict = json!({ "type": "confirmed" });
    json!({ "ops": [{ "type": "set_hypothesis", "id": card, "verdict": verdict }] })
}

fn broken(result: &AnalysisResult) -> usize {
    let verdicts = result.judged.as_ref().unwrap().verdicts.verdicts.iter();
    verdicts
        .filter(|one| one.run.outcome == Outcome::Broken)
        .count()
}

#[sqlx::test(migrations = false)]
async fn a_confirmed_card_leaves_time_out_until_it_is_undone(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::ErrorBurst, 1).unwrap();
    confirm_yaml(&mut desk, data.slas).await;
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let whole = result(&mut desk).await;
    assert_eq!((broken(&whole), &whole.left_out[..]), (1, &[][..]));

    // Products fail from the 8th to the 11th minute.
    let before = versions(&pool).await;
    let confirm = card_without(&mut desk, "internal", [7, 12]).await;
    assert_eq!(versions(&pool).await, before, "it isn't confirmed yet");
    on_board(&mut desk, "changes", confirm).await;
    let store = desk.server.store.clone();
    let late = asked(&desk, &pool).await;
    let begun = store.begin_analysis(late, 5).await.unwrap().unwrap();
    assert_eq!(begun.left_out.len(), 1);
    // It is undone before that one ends, which then comes too late.
    on_board(&mut desk, "undo", json!({})).await;
    let keys = begun.stored.unwrap().keys;
    let unused = store.finish_analysis(late, finished(&keys)).await.unwrap();
    assert_eq!(unused, [keys.result]);
    on_board(&mut desk, "redo", json!({})).await;
    desk.server.work().await;
    analyzed_from_the_rows(&pool, &before, 3).await;

    let without = result(&mut desk).await;
    assert_eq!(broken(&without), 0);
    let start = whole.guess[0].window.start().as_millis();
    let [window] = without.left_out[..] else {
        panic!("{:?}", without.left_out);
    };
    let window = window.start().as_millis()..window.end().as_millis();
    assert_eq!(window, start + 7 * 60_000..start + 12 * 60_000);
    let paths = paths(&mut desk).await;
    let name = |one: &Figures| match &one.of {
        SampleOf::Element(id) => paths[id].clone(),
        SampleOf::Label(label) => panic!("{label} is in the script"),
    };
    let elements = elements(Scenario::ErrorBurst, 1).unwrap();
    let mut rows = rows(&data.results, Some(elements));
    rows.retain(|row| !window.contains(&row.start));
    check_figures(&without.figures, name, rows.iter());
    check_phases(&without.phases, name, &rows);
    let length = |result: &AnalysisResult| result.figures[0].length.0;
    assert_eq!(length(&without) + 5 * 60_000, length(&whole));
    // What is detected and what the chart shows stay.
    let detected = |result: &AnalysisResult| result.judged.clone().unwrap().detected;
    assert_eq!(detected(&whole).incidents.len(), 1);
    assert_eq!(detected(&without), detected(&whole));
    assert_eq!(without.elements, whole.elements);

    on_board(&mut desk, "undo", json!({})).await;
    desk.server.work().await;
    assert_eq!(result(&mut desk).await, whole);
}

#[sqlx::test(migrations = false)]
async fn time_left_out_of_the_baseline_changes_no_incident(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let baseline = desk.run.clone();
    set_kind(&mut desk, Some("baseline")).await;
    for scenario in [Scenario::CleanRun, Scenario::Regression] {
        if scenario != Scenario::CleanRun {
            desk.next_run().await;
        }
        let data = generate(scenario, 1).unwrap();
        desk.upload("results.jtl", &data.results).await;
        desk.upload("script.jmx", &data.script).await;
    }
    let other = desk.run.clone();
    confirm_yaml(&mut desk, generate(Scenario::CleanRun, 1).unwrap().slas).await;
    desk.server.work().await;
    let whole = against(&mut desk, &other).await.unwrap().comparison;
    assert!(whole.incidents.len() == 1 && whole.phases.contains(&1));

    desk.run.clone_from(&baseline);
    let before = versions(&pool).await;
    let confirm = card_without(&mut desk, "private", [0, 30]).await;
    on_board(&mut desk, "changes", confirm).await;
    assert_eq!(versions(&pool).await, before, "nobody else could see why");

    let of_baseline = result(&mut desk).await;
    let confirm = card_without(&mut desk, "internal", [0, 30]).await;
    on_board(&mut desk, "changes", confirm).await;
    let own = BTreeSet::from([id_of(&baseline)]);
    assert_eq!(asked_since(&pool, &before).await, own, "it comes first");
    desk.server.work().await;
    analyzed_from_the_rows(&pool, &before, 1).await;
    // Only what comes after the ramp-up, which still counts as before.
    let found = result(&mut desk).await;
    let [ramp_up, steady] = &found.phases[..] else {
        panic!("{:?}", found.guess);
    };
    assert_eq!(found.left_out, [steady.phase.window]);
    assert_eq!(steady.figures, []);
    assert_eq!(*ramp_up, of_baseline.phases[0]);

    let compared = against(&mut desk, &other).await.unwrap().comparison;
    assert!(!compared.phases.contains(&1));
    assert!(compared.differences.iter().all(|one| one.phase != 1));
    assert_eq!(compared.incidents, whole.incidents);
}
