//! A script whose code hides what it sets, and what one answer about it changes.

use std::collections::BTreeSet;

use redthread_testgen::{Scenario, generate};
use redthread_tests::Client;
use redthread_tests::desk::Desk;
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

const LOGIN: &str = "TG_01 - Shoppers > T01_Login > POST /api/session";

async fn upload(desk: &mut Desk) -> String {
    let data = generate(Scenario::HiddenLogin, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    desk.run.rsplit('/').next().unwrap().to_owned()
}

async fn incidents(agent: &mut Client, run: &str) -> Vec<Value> {
    let answer = agent.tool("list_incidents", json!({ "run": run })).await;
    answer.unwrap()["incidents"].as_array().unwrap().clone()
}

#[sqlx::test(migrations = false)]
async fn one_answer_explains_the_failures_in_this_run_and_the_next(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let limits = json!({ "default": { "average": null, "percentiles": {}, "error_rate": 10_000 }, "overrides": {} });
    let path = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &path, Some(limits)).await;
    assert!(reply.status < 300, "{}", reply.body);
    let run = upload(&mut desk).await;
    let (_, token) = desk.editor.create_token("Laptop", false).await;
    let mut agent = Client::agent(desk.server.address, &token);

    // They fail at the same time.
    let steps = |incident: &Value| -> BTreeSet<String> {
        let signs = incident["signs"].as_array().unwrap().iter();
        signs
            .map(|sign| sign["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let before = incidents(&mut agent, &run).await;
    let blamed: BTreeSet<String> = before.iter().flat_map(steps).collect();
    // Its requests only failed for want of the token.
    let later = "TG_01 - Shoppers > T03_My account > GET /api/me";
    assert!(
        blamed.contains(LOGIN) && blamed.contains(later),
        "{blamed:?}"
    );
    let explains = |incident: &Value| {
        let led_to = incident["consequences"].as_array().unwrap();
        led_to.iter().any(|it| it["name"] == later)
    };
    assert!(!before.iter().any(explains), "{before:?}");
    let answer = agent.tool("list_script_gaps", json!({ "run": run })).await;
    let answer = answer.unwrap();
    let [gap] = answer["gaps"].as_array().unwrap().as_slice() else {
        panic!("not one gap: {answer}");
    };
    assert_eq!(gap["steps"].as_array().unwrap().len(), 1);
    assert_eq!(gap["steps"][0]["name"], LOGIN);
    assert!(gap["code"].as_str().unwrap().contains("fields.each"));
    assert_eq!(answer["without_source"][0]["variable"], "token");

    let wrong = json!({ "run": run, "content_hash": "0", "reads": [], "sets": ["token"] });
    assert!(agent.tool("resolve_script_gap", wrong).await.is_err());
    let said = json!({
        "run": run, "content_hash": gap["content_hash"], "reads": [], "sets": ["token"],
    });
    let done = agent.tool("resolve_script_gap", said).await.unwrap();
    assert_eq!(done["runs_matched_again"], 1);
    desk.server.work().await;
    let one_with_the_login = |found: Vec<Value>| {
        let [incident] = found.as_slice() else {
            panic!("not one incident: {found:?}");
        };
        let blamed = steps(incident);
        assert!(blamed.contains(LOGIN), "{blamed:?}");
        assert!(
            blamed.iter().all(|step| LOGIN.starts_with(step)),
            "{blamed:?}"
        );
        assert!(explains(incident), "{incident}");
    };
    one_with_the_login(incidents(&mut agent, &run).await);

    desk.next_run().await;
    let next = upload(&mut desk).await;
    let answer = agent.tool("list_script_gaps", json!({ "run": next })).await;
    assert_eq!(answer.unwrap()["gaps"], json!([]));
    one_with_the_login(incidents(&mut agent, &next).await);
}
