//! The script of a run and its results together, from the upload to the answer of the route.
//! Expected values are the truth that `testgen` keeps for each row, or written by hand.

use std::collections::BTreeMap;

use redthread_core::{FileId, Role, RunId};
use redthread_storage::{MatchingId, ReadingId};
use redthread_testgen::{Scenario, elements, generate, samples};
use redthread_tests::desk::{Desk, as_it_comes};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

async fn answer(desk: &mut Desk) -> Value {
    let reply = desk.editor.get(&format!("{}/script", desk.run)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()
}

/// The names from the thread group down, by element.
fn paths(answer: &Value) -> BTreeMap<String, String> {
    let mut paths = BTreeMap::new();
    for one in answer["elements"].as_array().unwrap() {
        let element = &one["element"];
        let name = element["name"].as_str().unwrap();
        let path = match element["parent"].as_str() {
            Some(parent) => format!("{} > {name}", paths[parent]),
            None => name.to_owned(),
        };
        paths.insert(element["id"].as_str().unwrap().to_owned(), path);
    }
    paths
}

/// Rows per element, for those that have some.
fn rows(answer: &Value) -> BTreeMap<String, u64> {
    let paths = paths(answer);
    let mut rows = BTreeMap::new();
    for one in answer["elements"].as_array().unwrap() {
        let count = one["matched"].as_u64().unwrap() + one["guessed"].as_u64().unwrap();
        if count > 0 {
            let path = &paths[one["element"]["id"].as_str().unwrap()];
            *rows.entry(path.clone()).or_default() += count;
        }
    }
    rows
}

fn truth(scenario: Scenario) -> BTreeMap<String, u64> {
    let mut rows = BTreeMap::new();
    for element in elements(scenario, 1).unwrap() {
        *rows.entry(element.clone()).or_default() += 1;
    }
    rows
}

/// `from -> to variable: check`, with a `~` for a guess, sorted.
fn dependencies(answer: &Value) -> Vec<String> {
    let paths = paths(answer);
    let last = |id: &Value| paths[id.as_str().unwrap()].rsplit(" > ").next().unwrap();
    let mut found: Vec<String> = answer["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            let (from, to) = (&one["dependency"]["from"], &one["dependency"]["to"]);
            format!(
                "{}{} -> {} {}: {}",
                if one["guess"] == true { "~" } else { "" },
                last(from),
                last(to),
                one["dependency"]["variable"].as_str().unwrap(),
                one["check"].as_str().unwrap()
            )
        })
        .collect();
    found.sort();
    found
}

#[sqlx::test(migrations = false)]
async fn both_scenarios_give_what_happened(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    for scenario in [Scenario::CleanRun, Scenario::LoginCascade] {
        desk.next_run().await;
        let data = generate(scenario, 1).unwrap();
        desk.upload("results.jtl", &data.results).await;
        desk.upload("script.jmx", &data.script).await;
        desk.server.work().await;
        let run = desk.editor.get(&desk.run).await.json();
        assert_eq!(run["script"], json!({ "state": "read", "refusal": null }));

        let found = answer(&mut desk).await;
        assert_eq!(rows(&found), truth(scenario));
        assert_eq!(
            (&found["unmatched"], &found["unlisted"]),
            (&json!([]), &json!(0))
        );
        assert_eq!(
            (&found["hidden"], &found["problems"]),
            (&json!([]), &json!([]))
        );
        assert!(!found["load"].as_array().unwrap().is_empty());

        let cascade = matches!(scenario, Scenario::LoginCascade);
        let token = if cascade { "consistent" } else { "not_tested" };
        // The same as in the tests of `redthread-script`, written by hand there.
        let mut expected: Vec<String> = [
            "GET /api/me",
            "GET /api/orders?status=open&page=1",
            "GET /api/items",
            "POST /api/cart/items",
            "POST /api/orders/${orderId}/confirm",
        ]
        .iter()
        .map(|to| format!("POST /api/session -> {to} token: {token}"))
        .collect();
        expected.sort();
        let needs = dependencies(&found);
        let (on_token, others): (Vec<_>, Vec<_>) =
            needs.into_iter().partition(|one| one.contains(" token: "));
        assert_eq!(on_token, expected);
        assert_eq!(others.len(), 2, "{others:?}");
        assert!(
            others[0]
                .starts_with("POST /api/cart/items -> POST /api/orders/${orderId}/confirm orderId")
        );
        assert!(others[1].starts_with("~Set cart reference -> POST /api/cart/items cartRef"));
    }
}

#[sqlx::test(migrations = false)]
async fn the_order_of_the_uploads_changes_nothing(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    let mut answers = Vec::new();
    for order in [["results.jtl", "script.jmx"], ["script.jmx", "results.jtl"]] {
        desk.next_run().await;
        for name in order {
            let jtl = name == "results.jtl";
            let content = if jtl { &data.results } else { &data.script };
            desk.upload(name, content).await;
            desk.server.work().await;
        }
        let mut found = answer(&mut desk).await;
        found["script"] = Value::Null;
        answers.push(found);
    }
    assert_eq!(answers[0], answers[1]);
}

#[sqlx::test(migrations = false)]
async fn several_results_add_up(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    let other = generate(Scenario::LoginCascade, 2).unwrap();
    desk.upload("script.jmx", &data.script).await;
    let first = desk.upload("one.jtl", &data.results).await;
    desk.server.work().await;
    let one = answer(&mut desk).await;
    let second = desk.upload("two.jtl", &other.results).await;
    desk.server.work().await;
    let both = answer(&mut desk).await;
    desk.set(&first, as_it_comes(), true).await;
    desk.server.work().await;
    let two = answer(&mut desk).await;

    let mut sum = rows(&one);
    for (element, count) in rows(&two) {
        *sum.entry(element).or_default() += count;
    }
    assert_eq!(rows(&both), sum);
    let counts = |answer: &Value| -> Vec<u64> {
        let list = answer["dependencies"].as_array().unwrap();
        let runs = |one: &Value| one["counts"]["after_failure"]["runs"].as_u64().unwrap();
        list.iter().map(runs).collect()
    };
    let expected: Vec<u64> = counts(&one)
        .iter()
        .zip(counts(&two))
        .map(|(a, b)| a + b)
        .collect();
    assert_eq!(counts(&both), expected);

    // With both left out, the script is still there, without any row.
    desk.set(&second, as_it_comes(), true).await;
    desk.server.work().await;
    let none = answer(&mut desk).await;
    assert_eq!(rows(&none), BTreeMap::new());
    assert_eq!(
        none["elements"].as_array().unwrap().len(),
        one["elements"].as_array().unwrap().len()
    );
    // Each answer replaced the one before, and nothing is left of an analysis without results.
    assert_eq!(desk.server.objects.held(), (0, 4));
}

#[sqlx::test(migrations = false)]
async fn included_files_come_from_the_run(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let main = desk.upload("structure.jmx", samples::SCRIPT).await;
    desk.upload("results.jtl", samples::RESULTS).await;
    desk.server.work().await;
    let without = answer(&mut desk).await;
    let problems = without["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0]["kind"], "missing_file");
    assert_eq!(problems[0]["file"], samples::INCLUDED.0);
    assert!(paths(&without).contains_key(problems[0]["element"].as_str().unwrap()));

    let (name, included) = samples::INCLUDED;
    let part = desk.upload(name, included).await;
    desk.server.work().await;
    let with = answer(&mut desk).await;
    assert_eq!(with["problems"], json!([]));
    assert_eq!(with["script"], main.rsplit('/').next().unwrap());
    let count = |answer: &Value| answer["elements"].as_array().unwrap().len();
    assert!(count(&with) > count(&without));
    assert_eq!(with["unmatched"], json!([]));
    let assertions = with["assertions"].as_array().unwrap().iter();
    let names: Vec<_> = assertions
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["No error page", "Is JSON", "Logged in", "Fast enough"]
    );

    // A corrected file replaces the one before it.
    let text = String::from_utf8(included.to_vec()).unwrap();
    let text = text.replace("GET /ping", "GET /health");
    let corrected = desk.upload(name, text.as_bytes()).await;
    desk.server.work().await;
    let again = paths(&answer(&mut desk).await);
    let has = |step: &str| again.values().any(|path| path.ends_with(step));
    assert!(
        has("T15_Search > GET /health") && !has("T15_Search > GET /ping"),
        "{again:?}"
    );
    desk.set(&corrected, as_it_comes(), true).await;

    // Without the main one, the other is a script of its own. Without any, nothing is left.
    desk.set(&main, as_it_comes(), true).await;
    desk.server.work().await;
    assert_eq!(
        answer(&mut desk).await["script"],
        part.rsplit('/').next().unwrap()
    );
    desk.set(&part, as_it_comes(), true).await;
    desk.server.work().await;
    assert_eq!(
        desk.editor.get(&desk.run).await.json()["script"],
        Value::Null
    );
    let reply = desk.editor.get(&format!("{}/script", desk.run)).await;
    assert_eq!((reply.status, reply.error()), (404, "not_found".into()));
    // Four files, and the five of the analysis, which goes by labels now: the rows with their needs,
    // counts and cascades, and the result.
    assert_eq!(desk.server.objects.held(), (0, 4 + 5));
}

#[sqlx::test(migrations = false)]
async fn only_editors_get_the_answer(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    desk.upload("script.jmx", samples::SCRIPT).await;
    desk.server.work().await;
    answer(&mut desk).await;
    let outsider = desk.server.person("outsider").await;
    let viewer = desk.server.person("viewer").await;
    let operator = &desk.server.operator;
    let email = "viewer@example.com";
    let role = operator.set_role(email, "editor's workspace", Role::View);
    role.await.unwrap();
    for mut person in [outsider, viewer] {
        let reply = person.get(&format!("{}/script", desk.run)).await;
        assert_eq!((reply.status, reply.error()), (404, "not_found".into()));
    }
}

#[sqlx::test(migrations = false)]
async fn a_person_chooses_between_two_scripts(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let one = generate(Scenario::CleanRun, 1).unwrap().script;
    let first = desk.upload("one.jmx", &one).await;
    let second = desk.upload("two.jmx", samples::SCRIPT).await;
    desk.server.work().await;
    let ids: Vec<&str> = [&first, &second]
        .map(|file| file.rsplit('/').next().unwrap())
        .into();
    let run = desk.editor.get(&desk.run).await.json();
    let expected =
        json!({ "state": "refused", "refusal": { "code": "choose_main", "scripts": ids } });
    assert_eq!(run["script"], expected);

    for (file, id) in [(&second, ids[1]), (&first, ids[0])] {
        desk.choose(file).await;
        desk.server.work().await;
        assert_eq!(answer(&mut desk).await["script"], id);
    }
    assert_eq!(desk.file(&second).await["main_script"], false);

    let results = desk.upload("results.jtl", samples::RESULTS).await;
    let body = json!({ "settings": as_it_comes(), "left_out": false, "main_script": true });
    let path = format!("{results}/settings");
    let reply = desk.editor.send("PUT", &path, Some(body)).await;
    assert_eq!((reply.status, reply.error()), (400, "bad_request".into()));

    // Two people at the same moment: the later one wins, and neither gets an error.
    let mut other = desk.editor.clone();
    let body = json!({ "settings": as_it_comes(), "left_out": false, "main_script": true });
    for _ in 0..10 {
        let [one, two] = [&first, &second].map(|file| format!("{file}/settings"));
        let (one, two) = tokio::join!(
            desk.editor.send("PUT", &one, Some(body.clone())),
            other.send("PUT", &two, Some(body.clone()))
        );
        assert_eq!((one.status, two.status), (200, 200));
        let files = desk.files().await;
        let chosen = files.as_array().unwrap().iter();
        assert_eq!(chosen.filter(|file| file["main_script"] == true).count(), 1);
    }
}

/// The others wait for a file until the workers gave up on it.
#[sqlx::test(migrations = false)]
async fn a_file_that_fails_leaves_the_others(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    // The first answer is asked for when the script was read, the second by the new file.
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let bad = desk.upload("results.jtl", &data.results).await;
    let run: uuid::Uuid = desk.run.rsplit('/').next().unwrap().parse().unwrap();
    let matching = |version| MatchingId {
        run: RunId(run.as_u128()),
        version,
    };
    let store = desk.server.store.clone();
    let id: uuid::Uuid = bad.rsplit('/').next().unwrap().parse().unwrap();
    let id = ReadingId {
        file: FileId(id.as_u128()),
        version: 1,
    };
    for _ in 0..5 {
        store.begin_reading(id, 5).await.unwrap().unwrap();
    }
    let second = store.begin_matching(matching(2), 5).await.unwrap();
    assert!(second.is_none(), "{second:?}");
    store.begin_reading(id, 5).await.unwrap().unwrap();
    let third = store.begin_matching(matching(3), 5).await.unwrap();
    assert_eq!(third.unwrap().files.len(), 1);
    desk.server.work().await;
    assert_eq!(desk.file(&bad).await["state"], "failed");
    assert_eq!(rows(&answer(&mut desk).await), BTreeMap::new());

    // Saving its settings reads it, and the answer follows.
    desk.set(&bad, as_it_comes(), false).await;
    assert_eq!(
        desk.editor.get(&desk.run).await.json()["script"]["state"],
        "waiting"
    );
    desk.server.work().await;
    let rows_now = rows(&answer(&mut desk).await);
    assert_eq!(rows_now, truth(Scenario::CleanRun));

    // Each change asked again, so far five times. An answer for the one before comes too late.
    desk.set(&bad, as_it_comes(), true).await;
    let sixth = store.begin_matching(matching(6), 5).await.unwrap();
    assert_eq!(sixth.unwrap().files.len(), 1);
    desk.set(&bad, as_it_comes(), false).await;
    let unused = store.finish_matching(matching(6), Ok("late")).await;
    assert_eq!(unused.unwrap().as_deref(), Some("late"));
    desk.server.work().await;
    assert_eq!(rows(&answer(&mut desk).await), rows_now);
}

#[sqlx::test(migrations = false)]
async fn labels_are_stored_without_their_tokens(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let script = generate(Scenario::CleanRun, 1).unwrap().script;
    desk.upload("script.jmx", &script).await;
    let mut results = String::from("timeStamp,elapsed,label,threadName,success\n");
    for token in ["marked-a1", "marked-b2", "marked-b2"] {
        results += &format!("1772528400000,12,/x?token={token},TG_01 - Shoppers 1-1,true\n");
    }
    desk.upload("results.jtl", results.as_bytes()).await;
    desk.server.work().await;
    let found = answer(&mut desk).await;
    let expected = json!([{ "label": "/x?token=«removed»", "reason": "unknown_name", "rows": 3 }]);
    assert_eq!(found["unmatched"], expected);
    assert!(!found.to_string().contains("marked-"));
}

/// Two requests with the same name in the same group, and one with a name of its own.
const TWINS: &str = r#"<jmeterTestPlan version="1.2" properties="5.0" jmeter="5.6.3"><hashTree>
<TestPlan testname="Plan"/><hashTree>
<ThreadGroup testname="Group"/><hashTree>
<HTTPSamplerProxy testname="Twin"/><hashTree/>
<HTTPSamplerProxy testname="Twin"/><hashTree/>
<HTTPSamplerProxy testname="Alone"/><hashTree/>
</hashTree></hashTree></hashTree></jmeterTestPlan>"#;

#[sqlx::test(migrations = false)]
async fn a_guess_is_not_a_match(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    desk.upload("script.jmx", TWINS.as_bytes()).await;
    let mut results = String::from("timeStamp,elapsed,label,threadName,success\n");
    for label in ["Twin", "Alone", "Twin", "Alone", "Alone"] {
        results += &format!("1772528400000,12,{label},Group 1-1,true\n");
    }
    desk.upload("results.jtl", results.as_bytes()).await;
    desk.server.work().await;
    let found = answer(&mut desk).await;
    let elements = found["elements"].as_array().unwrap().iter();
    let mut counted = BTreeMap::new();
    for one in elements {
        let (matched, guessed) = counted
            .entry(one["element"]["name"].as_str().unwrap())
            .or_insert((0, 0));
        *matched += one["matched"].as_u64().unwrap();
        *guessed += one["guessed"].as_u64().unwrap();
    }
    assert_eq!((counted["Twin"], counted["Alone"]), ((0, 2), (3, 0)));
}

/// Rows per element with this name, in the order of the script: matched, guessed.
fn counts(answer: &Value, name: &str) -> Vec<(u64, u64)> {
    let count = |one: &Value, key: &str| one[key].as_u64().unwrap();
    let elements = answer["elements"].as_array().unwrap().iter();
    elements
        .filter(|one| one["element"]["name"] == name)
        .map(|one| (count(one, "matched"), count(one, "guessed")))
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_person_says_where_a_label_belongs(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    desk.upload("script.jmx", TWINS.as_bytes()).await;
    let mut results = String::from("timeStamp,elapsed,label,threadName,success\n");
    for label in ["Twin", "Alone", "/x?token=marked"] {
        results += &format!("1772528400000,12,{label},Group 1-1,true\n");
    }
    desk.upload("results.jtl", results.as_bytes()).await;
    let other = results
        .replace("Alone", "Twin")
        .replace("marked", "another");
    desk.upload("other.jtl", other.as_bytes()).await;
    desk.server.work().await;
    let before = answer(&mut desk).await;
    assert_eq!(before["chosen"], json!([]));
    let guesses = before["guesses"].as_array().unwrap().iter();
    let rows: Vec<_> = guesses
        .map(|one| (one["label"].as_str(), one["rows"].as_u64()))
        .collect();
    assert_eq!(rows.iter().map(|(_, rows)| rows.unwrap()).sum::<u64>(), 3);
    assert!(rows.iter().all(|(label, _)| *label == Some("Twin")));
    let old = "/x?token=«removed»";
    assert_eq!(before["unmatched"][0]["label"], old);
    let ids: Vec<Value> = before["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| one["element"]["name"] == "Twin" || one["element"]["name"] == "Alone")
        .map(|one| one["element"]["id"].clone())
        .collect();
    let (second, alone) = (&ids[1], &ids[2]);

    let path = format!("{}/script/labels", desk.run);
    // A certain label stays where it is.
    for (label, element) in [("Twin", second), (old, alone), ("Alone", second)] {
        let body = json!({ "label": label, "element": element });
        assert_eq!(desk.editor.send("PUT", &path, Some(body)).await.status, 204);
    }
    desk.server.work().await;
    let after = answer(&mut desk).await;
    assert_eq!(counts(&after, "Twin"), [(0, 0), (3, 0)]);
    assert_eq!(counts(&after, "Alone"), [(3, 0)]);
    assert_eq!(
        (&after["guesses"], &after["unmatched"]),
        (&json!([]), &json!([]))
    );
    assert_eq!(after["chosen"].as_array().unwrap().len(), 3);

    for label in ["Twin", old, "Alone"] {
        let body = json!({ "label": label, "element": null });
        assert_eq!(desk.editor.send("PUT", &path, Some(body)).await.status, 204);
    }
    desk.server.work().await;
    assert_eq!(answer(&mut desk).await, before);

    let body = json!({ "label": "x".repeat(1_001), "element": alone });
    let reply = desk.editor.send("PUT", &path, Some(body)).await;
    assert_eq!((reply.status, reply.error()), (400, "bad_request".into()));
}

#[sqlx::test(migrations = false)]
async fn a_person_says_whether_a_dependency_is_real(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let guess = |answer: &Value| {
        let mut found = answer["dependencies"].as_array().unwrap().iter();
        let one = found
            .find(|one| one["dependency"]["variable"] == "cartRef")
            .unwrap();
        (
            one["dependency"]["id"].clone(),
            one["guess"].clone(),
            one["said"].clone(),
        )
    };
    let before = answer(&mut desk).await;
    let (id, guessed, said) = guess(&before);
    assert_eq!((guessed, said), (json!(true), Value::Null));

    let path = format!("{}/script/dependencies", desk.run);
    for holds in [json!(true), json!(false), Value::Null] {
        let body = json!({ "dependency": id, "holds": holds });
        assert_eq!(desk.editor.send("PUT", &path, Some(body)).await.status, 204);
        desk.server.work().await;
        let after = answer(&mut desk).await;
        assert_eq!(guess(&after), (id.clone(), json!(holds.is_null()), holds));
    }
    assert_eq!(answer(&mut desk).await, before);
}

#[sqlx::test(migrations = false)]
async fn only_editors_correct_the_script(_: PgPoolOptions, database: PgConnectOptions) {
    let desk = Desk::new(&database).await;
    let mut viewer = desk.server.person("viewer").await;
    let role =
        desk.server
            .operator
            .set_role("viewer@example.com", "editor's workspace", Role::View);
    role.await.unwrap();
    let id = uuid::Uuid::nil();
    for (what, body) in [
        ("labels", json!({ "label": "Pay", "element": id })),
        ("dependencies", json!({ "dependency": id, "holds": true })),
    ] {
        let path = format!("{}/script/{what}", desk.run);
        let reply = viewer.send("PUT", &path, Some(body)).await;
        assert_eq!((reply.status, reply.error()), (404, "not_found".into()));
    }
}

/// Makes a request of the desk's run the place of a label.
async fn choose(desk: &mut Desk, label: &str, element: &Value) {
    let path = format!("{}/script/labels", desk.run);
    let body = json!({ "label": label, "element": element });
    assert_eq!(desk.editor.send("PUT", &path, Some(body)).await.status, 204);
    desk.server.work().await;
}

fn ids(answer: &Value, name: &str) -> Vec<Value> {
    let elements = answer["elements"].as_array().unwrap().iter();
    elements
        .filter(|one| one["element"]["name"] == name)
        .map(|one| one["element"]["id"].clone())
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_choice_stays_in_its_thread_group(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let group =
        &TWINS[TWINS.find("<ThreadGroup").unwrap()..TWINS.find("</hashTree></hashTree>").unwrap()];
    let other = group.replace("\"Group\"", "\"Other\"");
    let script = TWINS.replace(group, &format!("{group}</hashTree>{other}"));
    desk.upload("script.jmx", script.as_bytes()).await;
    let mut results = String::from("timeStamp,elapsed,label,threadName,success\n");
    for thread in ["Group 1-1", "Other 2-1", "Gone 3-1"] {
        results += &format!("1772528400000,12,Twin,{thread},true\n");
    }
    desk.upload("results.jtl", results.as_bytes()).await;
    desk.server.work().await;
    let before = answer(&mut desk).await;
    assert_eq!(counts(&before, "Twin"), [(0, 1), (0, 0), (0, 1), (0, 0)]);
    let second = ids(&before, "Twin")[1].clone();
    choose(&mut desk, "Twin", &second).await;
    let after = answer(&mut desk).await;
    // The row whose group is gone fitted nothing, so it goes along.
    assert_eq!(counts(&after, "Twin"), [(0, 0), (2, 0), (0, 1), (0, 0)]);
}

#[sqlx::test(migrations = false)]
async fn a_choice_belongs_to_one_version_of_the_script(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let old = desk.upload("script.jmx", TWINS.as_bytes()).await;
    let results = "timeStamp,elapsed,label,threadName,success\n\
                   1772528400000,12,Twin,Group 1-1,true\n";
    desk.upload("one.jtl", results.as_bytes()).await;
    desk.server.work().await;
    let second = ids(&answer(&mut desk).await, "Twin")[1].clone();
    choose(&mut desk, "Twin", &second).await;

    let more = format!("{results}1772528401000,12,Twin,Group 1-2,true\n");
    desk.upload("two.jtl", more.as_bytes()).await;
    desk.server.work().await;
    assert_eq!(counts(&answer(&mut desk).await, "Twin"), [(0, 0), (3, 0)]);

    desk.set(&old, as_it_comes(), true).await;
    let changed = TWINS.replace("Alone", "Changed");
    desk.upload("script.jmx", changed.as_bytes()).await;
    desk.server.work().await;
    let after = answer(&mut desk).await;
    assert_eq!(after["chosen"], json!([]));
    let rows = counts(&after, "Twin");
    assert_eq!(rows.iter().map(|(_, guessed)| guessed).sum::<u64>(), 3);
}
