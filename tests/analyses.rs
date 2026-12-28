//! The analysis of a run, from the upload to the answer of the route. Figures are compared with
//! plain sorting of the generated rows, and phases with the expected files.

use std::collections::BTreeMap;
use std::time::Duration;

use redthread_core::{
    AnalysisResult, ElementId, Figures, FileId, GroupedBy, Percentile, PhaseKind, Role, RunId,
    SampleKind, SampleOf,
};
use redthread_storage::queue::Jobs;
use redthread_storage::{AnalysisId, Bytes, MatchingId, Objects, ReadingId};
use redthread_testgen::expected::{self, Expected};
use redthread_testgen::{Scenario, elements, generate, samples};
use redthread_tests::desk::{Desk, as_it_comes};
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
        for phase in &found.phases {
            let window = phase.phase.window;
            // Figures are of whole buckets.
            let start = window.start().as_millis().div_euclid(BUCKET) * BUCKET;
            let end = -(-window.end().as_millis()).div_euclid(BUCKET) * BUCKET;
            let inside = rows.iter().filter(|row| (start..end).contains(&row.start));
            check_figures(&phase.figures, name, inside);
        }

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
    let nothing = json!({ "state": null, "result": null });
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
    assert_eq!(stored(&desk), (3, 1));

    // Without any, there is nothing to show, and nothing is kept.
    desk.set(&first, as_it_comes(), true).await;
    desk.server.work().await;
    let none = json!({ "state": "refused", "result": null });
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
    let waiting = json!({ "state": "waiting", "result": null });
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
    assert_eq!(stored(&desk), (3, 1));
    let size = objects.size(&dead.keys.rows).await.unwrap().unwrap();
    assert!(size > 1_000, "the rows were written again");

    // It wasn't dead after all, and must not take away what the other one stored.
    let done = Some((&dead.keys, 1));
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
    assert_eq!(stored(&desk), (3, 1));
    assert_eq!(objects.size(&dead.keys.rows).await.unwrap(), None);
    // Now it is too late, and everything it wrote is to be deleted.
    let unused = store.finish_analysis(id, done).await.unwrap();
    assert_eq!(unused.len(), 4);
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
    assert_eq!(stored(&desk), (3, 1));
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
