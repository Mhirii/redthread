//! Bringing new results to a board, from files to what a person or an agent hears about them.

use redthread_testgen::{Scenario, generate};
use redthread_tests::Client;
use redthread_tests::desk::Desk;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

/// Reads a run into the campaign.
async fn measure(desk: &mut Desk, scenario: Scenario, seed: u64) {
    let data = generate(scenario, seed).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
}

/// The login cascade, with a limit on errors.
async fn new(database: &PgConnectOptions) -> Desk {
    let mut desk = Desk::new(database).await;
    let limits = json!({
        "default": { "average": null, "percentiles": {}, "error_rate": 10_000 }, "overrides": {},
    });
    let path = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &path, Some(limits)).await;
    assert!(reply.status < 300, "{}", reply.body);
    measure(&mut desk, Scenario::LoginCascade, 1).await;
    desk
}

async fn reconcile(desk: &mut Desk) -> Value {
    let path = format!("{}/board/reconcile", desk.campaign);
    let body = json!({ "batch": Uuid::new_v4() });
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()
}

async fn board(desk: &Desk) -> Value {
    let mut page = desk
        .editor
        .follow(&format!("{}/board", desk.campaign))
        .await;
    page.soon().await.1["board"].clone()
}

fn facts<'a>(done: &'a Value, kind: &str) -> Vec<&'a Value> {
    let facts = done["facts"].as_array().unwrap().iter();
    facts.filter(|fact| fact["type"] == kind).collect()
}

#[sqlx::test(migrations = false)]
async fn a_clean_run_after_the_cascade_is_inside_the_limit(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = new(&database).await;
    let first = reconcile(&mut desk).await;
    assert_eq!(first["is_new"], true);
    let new = facts(&first, "new");
    assert_eq!(new.len(), 1, "{first}");
    let card = new[0]["card"].clone();
    let before = board(&desk).await;

    desk.next_run().await;
    measure(&mut desk, Scenario::CleanRun, 1).await;
    let (_, token) = desk.editor.create_token("Laptop", false).await;
    let mut agent = Client::agent(desk.server.address, &token);
    let campaign = desk.campaign.rsplit('/').next().unwrap().to_owned();
    let asked = json!({ "campaign": campaign });
    let done = agent.tool("reconcile", asked).await.unwrap();
    assert_eq!(done["new"], true);
    let gone = facts(&done, "gone");
    assert_eq!(gone.len(), 1, "{done}");
    assert_eq!(gone[0]["card"], card);
    assert_eq!(gone[0]["run"], desk.run.rsplit('/').next().unwrap());
    let after = board(&desk).await;
    assert_eq!(after["nodes"], before["nodes"]);
    assert_eq!(after["proposals"], before["proposals"]);

    // The request that is left for the agent has the same facts.
    let asked = json!({ "request": done["request"] });
    let claimed = agent.tool("claim_request", asked).await.unwrap();
    assert!(facts(&claimed, "gone").contains(&gone[0]), "{claimed}");
}

#[sqlx::test(migrations = false)]
async fn the_same_problem_in_a_second_run_is_suggested_once(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = new(&database).await;
    let first = reconcile(&mut desk).await;
    desk.next_run().await;
    measure(&mut desk, Scenario::LoginCascade, 2).await;
    // Its card can be there already.
    let path = format!("{}/board", desk.run);
    let batch = json!({ "batch": Uuid::new_v4() });
    let put = desk.editor.send("POST", &path, Some(batch)).await;
    assert_eq!(put.json(), json!({ "cards": 1 }));
    let done = reconcile(&mut desk).await;
    let again = facts(&done, "again");
    assert_eq!(again.len(), 1, "{done}");
    assert_eq!(again[0]["earlier"], facts(&first, "new")[0]["card"]);
    let suggested = done["proposals"].as_array().unwrap();
    assert_eq!(suggested.len(), 1, "{done}");
    let suggested = suggested[0].as_str().unwrap();
    let ops = &board(&desk).await["proposals"][suggested]["ops"];
    assert_eq!(ops.as_array().unwrap().len(), 1);
    assert_eq!(ops[0]["type"], "add_link");
    assert_eq!(ops[0]["content"]["kind"], "recurs");
}

#[sqlx::test(migrations = false)]
async fn without_new_results_nothing_is_written(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = new(&database).await;
    let first = reconcile(&mut desk).await;
    let before = board(&desk).await;
    let second = reconcile(&mut desk).await;
    let nothing = json!([]);
    assert_eq!(second["is_new"], false);
    assert_eq!([&second["facts"], &second["proposals"]], [&nothing; 2]);
    assert_eq!(second["request"], first["request"]);
    assert_eq!(board(&desk).await, before);
}
