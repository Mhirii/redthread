//! Metrics beside the results of a run, and their curves on a card.

use redthread_core::Role;
use redthread_testgen::{Dataset, Scenario, generate};
use redthread_tests::Client;
use redthread_tests::desk::{Desk, as_it_comes, path_of, send};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

/// Full from the middle of the scenario to its end.
const POOL: &str = "db_pool_active";

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

async fn board_of(client: &Client, campaign: &str) -> Value {
    let mut page = client.follow(&format!("{campaign}/board")).await;
    page.soon().await.1["board"].clone()
}

/// As the browser of someone whose clock agrees with the tool sends it.
async fn send_metrics(desk: &mut Desk, data: &Dataset) -> String {
    let file = path_of(&desk.announce("metrics.csv", data.metrics.len()).await);
    let mut settings = as_it_comes();
    settings["timezone"] = json!("Etc/GMT-1");
    desk.set(&file, settings, false).await;
    send(&mut desk.editor, &file, 1, &data.metrics).await;
    let reply = desk.editor.post(&format!("{file}/complete")).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    desk.server.work().await;
    file
}

async fn versions(pool: &PgPool) -> Vec<i32> {
    let found = sqlx::query_scalar("SELECT version FROM analyses");
    found.fetch_all(pool).await.unwrap()
}

async fn change(client: &mut Client, campaign: &str, ops: Value) {
    let body = json!({ "batch": new_id(), "ops": ops });
    let path = format!("{campaign}/board/changes");
    let reply = client.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
}

fn curve(id: &str, run: &str, file: &str, column: &str, window: &Value) -> Value {
    json!({ "type": "add_node", "id": id, "home": null, "level": null, "content": {
        "title": column, "body": "", "by_person": [], "kind": {
            "type": "evidence", "run": last(run), "time": null, "strokes": [],
            "body_by": { "type": "open" },
            "content": { "type": "drawing", "kind": "curve", "source": {
                "type": "file", "file": last(file), "lines": [], "columns": [column],
                "window": window, "highlight": [],
            } },
        },
    } })
}

#[sqlx::test(migrations = false)]
async fn metrics_lie_beside_the_results(options: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let pool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::PoolSaturation, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.server.work().await;
    let before = (versions(&pool).await, desk.analysis().await);

    let file = send_metrics(&mut desk, &data).await;
    let read = desk.file(&file).await;
    assert_eq!(
        (&read["kind"], &read["state"], &read["outcome"]["columns"]),
        (
            &json!("metrics"),
            &json!("read"),
            &json!(["app_cpu_percent", "app_heap_mb", POOL])
        )
    );
    // Neither the upload nor another way to read it starts the analysis again.
    desk.set(&file, as_it_comes(), true).await;
    desk.server.work().await;
    let mut settings = as_it_comes();
    settings["timezone"] = json!("Etc/GMT-1");
    desk.set(&file, settings, false).await;
    desk.server.work().await;
    assert_eq!((versions(&pool).await, desk.analysis().await), before);

    let phases = &before.1["result"]["phases"];
    let start = phases[0]["phase"]["window"]["start"].as_i64().unwrap();
    let path = format!(
        "{}/metrics?start={start}&end={}",
        desk.run,
        start + 1_200_000
    );
    let curves = desk.editor.get(&path).await.json();
    let names: Vec<_> = curves
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["app_cpu_percent", "app_heap_mb", POOL]);
    let points = curves[2]["points"].as_array().unwrap();
    assert!((115..=121).contains(&points.len()), "{}", points.len());
    assert_eq!(points.last().unwrap()[1], 20.0);

    let mut viewer = desk.member("viewer", Role::View).await;
    assert_eq!(viewer.get(&path).await.status, 404);
    let backwards = format!("{}/metrics?start=2&end=1", desk.run);
    assert_eq!(desk.editor.get(&backwards).await.status, 400);
}

#[sqlx::test(migrations = false)]
async fn a_curve_on_a_card_holds_only_its_time(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::PoolSaturation, 1).unwrap();
    let file = send_metrics(&mut desk, &data).await;
    let first = desk.file(&file).await["outcome"]["first"].as_i64().unwrap();
    let window = json!({ "start": first + 60_000, "end": first + 120_000 });
    let (campaign, run) = (desk.campaign.clone(), desk.run.clone());

    let mut read = async |column: &str, window: &Value| {
        let card = new_id();
        let ops = json!([curve(&card, &run, &file, column, window)]);
        change(&mut desk.editor, &campaign, ops).await;
        let path = format!("{campaign}/board/cards/{card}/reading");
        desk.editor.get(&path).await
    };
    let shown = read(POOL, &window).await.json();
    let points = shown["drawing"]["points"].as_array().unwrap().clone();
    let times: Vec<i64> = points
        .iter()
        .map(|one| one[0].as_i64().unwrap() - first)
        .collect();
    assert_eq!(times, [60, 70, 80, 90, 100, 110, 120].map(|at| at * 1000));
    // Without a time, all of it.
    let whole = read(POOL, &Value::Null).await.json();
    assert_eq!(whole["drawing"]["points"].as_array().unwrap().len(), 121);
    let before = json!({ "start": 1, "end": 2 });
    assert_eq!(
        read(POOL, &before).await.json(),
        json!({ "type": "missing" })
    );
    assert_eq!(read("cpu", &window).await.error(), "no_drawing");
}

#[sqlx::test(migrations = false)]
async fn an_agent_suggests_a_curve(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::PoolSaturation, 1).unwrap();
    let file = send_metrics(&mut desk, &data).await;
    let (_, token) = desk.editor.create_token("Agent", false).await;
    let mut agent = Client::agent(desk.server.address, &token);
    let campaign = last(&desk.campaign).to_owned();

    // Whoever looks at the files of a run finds the names.
    let asked = json!({ "run": last(&desk.run) });
    let setup = agent.tool("get_job_status", asked).await.unwrap();
    assert!(setup.to_string().contains(POOL), "{setup}");

    let position = agent
        .tool("get_board", json!({ "campaign": campaign }))
        .await
        .unwrap()["position"]
        .clone();
    let suggest = |column: &str| {
        let mut card = curve("new:pool", &desk.run, &file, column, &Value::Null);
        let kind = &mut card["content"]["kind"];
        for not_asked in ["strokes", "body_by"] {
            kind.as_object_mut().unwrap().remove(not_asked);
        }
        json!({
            "campaign": campaign, "position": position, "ops": [card],
            "reason": "All connections were in use.", "how_sure": "high", "rests_on": [],
        })
    };
    let why = agent
        .tool("propose_ops", suggest("pool"))
        .await
        .unwrap_err();
    assert!(why.contains("app_heap_mb, db_pool_active"), "{why}");
    let answer = agent.tool("propose_ops", suggest(POOL)).await.unwrap();
    let card = answer["new"]["new:pool"].as_str().unwrap().to_owned();

    let body = json!({ "batch": new_id(), "accept": [answer["suggestion"]] });
    let path = format!("{}/board/changes", desk.campaign);
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let path = format!("{}/board/cards/{card}/reading", desk.campaign);
    let shown = desk.editor.get(&path).await.json();
    assert_eq!(shown["drawing"]["kind"], "curve");
    assert_eq!(shown["drawing"]["points"].as_array().unwrap().len(), 121);
}

#[sqlx::test(migrations = false)]
async fn a_metric_that_is_full_is_suggested_as_the_cause(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::PoolSaturation, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    let limits = json!({ "default": { "average": null, "percentiles": { "95": 1000 },
        "error_rate": 10_000 }, "overrides": {} });
    let path = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &path, Some(limits)).await;
    assert!(reply.status < 300, "{}", reply.body);
    desk.server.work().await;
    let board = format!("{}/board", desk.run);
    let click = json!({ "batch": new_id() });
    let reply = desk.editor.send("POST", &board, Some(click)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let campaign = desk.campaign.clone();
    let before = board_of(&desk.editor, &campaign).await;
    assert_eq!(before["proposals"], json!({}));

    // They come after the cards.
    send_metrics(&mut desk, &data).await;
    let click = json!({ "batch": new_id() });
    let reply = desk.editor.send("POST", &board, Some(click)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let after = board_of(&desk.editor, &campaign).await;
    let proposals: Vec<_> = after["proposals"].as_object().unwrap().values().collect();
    // Not the CPU nor the memory.
    let [suggestion] = proposals[..] else {
        panic!("not one suggestion: {proposals:?}");
    };
    let said = suggestion.to_string();
    assert!(said.contains(&format!("{POOL} was at its limit")), "{said}");
}

#[sqlx::test(migrations = false)]
async fn an_agent_finds_the_curve_that_was_full_when_it_began(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::PoolSaturation, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    let limits = json!({ "default": { "average": null, "percentiles": { "95": 1000 },
        "error_rate": 10_000 }, "overrides": {} });
    let path = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &path, Some(limits)).await;
    assert!(reply.status < 300, "{}", reply.body);
    let (_, token) = desk.editor.create_token("Agent", false).await;
    let mut agent = Client::agent(desk.server.address, &token);
    let run = last(&desk.run).to_owned();

    let none = agent.tool("get_metrics", json!({ "run": run })).await;
    let none = none.unwrap();
    assert_eq!(none["curves"], json!([]));
    assert!(none["hint"].as_str().unwrap().contains("upload_file"));

    let file = send_metrics(&mut desk, &data).await;
    let found = agent.tool("list_incidents", json!({ "run": run })).await;
    let window = &found.unwrap()["incidents"][0]["window"];
    let began = window["start"].as_i64().unwrap();
    let all = agent.tool("get_metrics", json!({ "run": run })).await;
    let all = all.unwrap();
    let curves = all["curves"].as_array().unwrap();
    assert_eq!(curves.len(), 3);
    let pool = curves.iter().find(|one| one["name"] == POOL).unwrap();
    assert_eq!(pool["file"], last(&file));
    assert_eq!(pool["file_name"], "metrics.csv");
    assert_eq!(pool["highest"], 20.0);
    let [lowest, average] = ["lowest", "average"].map(|it| pool[it].as_f64().unwrap());
    assert!(lowest < average && average < 20.0, "{pool}");
    assert!(pool["points"].is_null());

    let asked = json!({
        "run": run, "curves": [POOL], "from": began, "to": began + 120_000,
    });
    let near = agent.tool("get_metrics", asked).await.unwrap();
    let points = near["curves"][0]["points"].as_array().unwrap();
    assert!((12..=13).contains(&points.len()), "{near}");
    assert!(
        points.iter().filter(|one| one[1] == 20.0).count() > 6,
        "{near}"
    );

    // What there is, when something else was asked for.
    let refused = async |agent: &mut Client, asked: Value| {
        agent.tool("get_metrics", asked).await.unwrap_err()
    };
    let why = refused(&mut agent, json!({ "run": run, "curves": ["pool"] })).await;
    assert!(why.contains("no curve pool") && why.contains(POOL), "{why}");
    let why = refused(&mut agent, json!({ "run": run, "from": 1, "to": 2 })).await;
    let first = desk.file(&file).await["outcome"]["first"].to_string();
    assert!(why.contains(&first), "{why}");
    let why = refused(&mut agent, json!({ "run": run, "from": 1 })).await;
    assert!(why.contains("both"), "{why}");

    // Without a timezone they are read as UTC, and someone is told.
    desk.set(&file, as_it_comes(), false).await;
    desk.server.work().await;
    let status = agent.tool("get_job_status", json!({ "run": run })).await;
    let notes = status.unwrap()["notes"].to_string();
    assert!(
        notes.contains(last(&file)) && notes.contains("timezone"),
        "{notes}"
    );

    let (_, public) = desk.editor.create_token("Public", true).await;
    let mut public = Client::agent(desk.server.address, &public);
    refused(&mut public, json!({ "run": run })).await;
}
