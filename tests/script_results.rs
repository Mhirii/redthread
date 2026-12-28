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
    // Each answer replaced the one before.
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
    assert_eq!(desk.server.objects.held(), (0, 4));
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
