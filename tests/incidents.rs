//! Putting the incidents of a run on the board. One test has them from a real analysis, the others
//! store what they need themselves.

use std::collections::BTreeMap;

use redthread_core::{
    Amount, AnalysisResult, Beside, Breaks, Course, Detected, Edges, ElementId, FailureCode,
    Findings, GroupedBy, Incident, Judged, Measure, MeasuredPhase, Phase, PhaseKind, PhaseSource,
    Ratio, Role, RunFigures, RunId, SampleOf, ScriptResults, Sign, Signal, SlaVerdicts, TimeWindow,
    Timestamp,
};
use redthread_testgen::expected::Expected;
use redthread_testgen::{Scenario, generate};
use redthread_tests::desk::Desk;
use redthread_tests::{Client, PASSWORD, Reply};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::task::JoinSet;
use uuid::Uuid;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

async fn click_with(client: &mut Client, run: &str, batch: &str) -> Reply {
    let body = json!({ "batch": batch });
    client
        .send("POST", &format!("{run}/board"), Some(body))
        .await
}

/// Gives how many cards are new.
async fn click(client: &mut Client, run: &str) -> u64 {
    let reply = click_with(client, run, &new_id()).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()["cards"].as_u64().unwrap()
}

async fn board(client: &Client, campaign: &str) -> Value {
    let mut page = client.follow(&format!("{campaign}/board")).await;
    page.soon().await.1["board"].clone()
}

async fn count(pool: &PgPool, table: &'static str) -> i64 {
    let query = match table {
        "board_records" => "SELECT count(*) FROM board_records",
        _ => "SELECT count(*) FROM incident_cards",
    };
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

/// Stores what the analysis would say about the run of this desk.
async fn analyzed(desk: &Desk, pool: &PgPool, findings: &Findings) {
    let [own] = findings.runs.as_slice() else {
        panic!("not one run");
    };
    let phases = findings.phases.iter().map(|&phase| MeasuredPhase {
        phase,
        figures: Vec::new(),
    });
    let result = AnalysisResult {
        grouped_by: GroupedBy::Label,
        source: PhaseSource::Unknown,
        phases: phases.collect(),
        edges: Edges::Guessed,
        guess: Vec::new(),
        left_out: Vec::new(),
        figures: own.figures.clone(),
        own_failures: 0,
        own_failures_decide: false,
        main: None,
        judged: Some(Judged {
            verdicts: SlaVerdicts {
                verdicts: Vec::new(),
                without_samples: Vec::new(),
                unknown: Vec::new(),
            },
            detected: Detected {
                incidents: findings.incidents.clone(),
                notes: Vec::new(),
            },
            against: None,
        }),
        elements: Vec::new(),
        scenarios: Vec::new(),
        clues: Vec::new(),
        time_split: Vec::new(),
        recorded: None,
        load: None,
        capacity: None,
    };
    let run = Uuid::from_u128(findings.run.0);
    let key = format!("analyses/{run}");
    let text = serde_json::to_vec(&result).unwrap();
    desk.server.objects.put(&key, text);
    sqlx::query(
        "INSERT INTO analyses (run_id, workspace_id, state, object_key)
         SELECT id, workspace_id, 'read', $2 FROM runs WHERE id = $1",
    )
    .bind(run)
    .bind(key)
    .execute(pool)
    .await
    .unwrap();
}

fn share(percent: u32) -> Amount {
    Amount::Share {
        ratio: Ratio::new(percent * 10_000).unwrap(),
    }
}

fn failing(of: SampleOf, window: TimeWindow) -> Incident {
    let sign = Sign {
        of,
        measure: Measure::Errors,
        window,
        normal: share(0),
        worst: share(40),
        whole_level: false,
        whole_test: false,
    };
    Incident {
        signal: Signal::Errors,
        course: Course::Burst,
        breaks: Breaks::Nothing,
        window,
        ramp: None,
        phases: vec![0],
        signs: vec![sign],
        consequences: BTreeMap::new(),
        began: None,
        samples: 12,
        timeouts: Vec::new(),
        codes: Vec::new(),
    }
}

fn window(start: i64, end: i64) -> TimeWindow {
    TimeWindow::new(Timestamp::from_millis(start), Timestamp::from_millis(end)).unwrap()
}

fn findings(run: &str, incidents: Vec<Incident>) -> Findings {
    let run: RunId = serde_json::from_value(json!(run.rsplit('/').next().unwrap())).unwrap();
    Findings {
        run,
        phases: vec![Phase {
            kind: PhaseKind::Steady,
            window: window(0, 2_000_000_000_000),
            users: 30,
        }],
        incidents,
        skipped: Vec::new(),
        runs: vec![RunFigures {
            run,
            elements: Vec::new(),
            figures: Vec::new(),
        }],
        beside: Beside::default(),
    }
}

/// Three incidents without a script.
fn three(run: &str) -> Findings {
    let labels = ["Pay", "Search", "Log in"];
    let incidents = labels.map(|label| {
        let label = SampleOf::Label(label.to_owned());
        failing(label, window(10_000, 40_000))
    });
    findings(run, incidents.into())
}

async fn colleague(desk: &Desk, name: &str, role: Role) -> Client {
    let email = format!("{name}@example.com");
    let operator = &desk.server.operator;
    operator.add_user(&email, PASSWORD).await.unwrap();
    let done = operator.set_role(&email, "editor's workspace", role);
    done.await.unwrap();
    let mut client = desk.server.client();
    assert_eq!(client.log_in(&email, PASSWORD).await.status, 204);
    client
}

#[sqlx::test(migrations = false)]
async fn the_login_cascade_is_one_card_with_what_it_explains(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let run = desk.run.clone();
    let reply = click_with(&mut desk.editor, &run, &new_id()).await;
    assert_eq!(
        (reply.status, reply.error()),
        (409, "not_analyzed".to_owned())
    );

    let limits = json!({ "default": { "average": null, "percentiles": {}, "error_rate": 10_000 }, "overrides": {} });
    let path = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &path, Some(limits)).await;
    assert!(reply.status < 300, "{}", reply.body);
    desk.server.work().await;

    let script = desk.editor.get(&format!("{run}/script")).await.json();
    let script: ScriptResults = serde_json::from_value(script).unwrap();
    let mut paths: BTreeMap<ElementId, String> = BTreeMap::new();
    for one in script.elements {
        let name = &one.element.name;
        let around = one.element.parent.map(|id| &paths[&id]);
        let path = around.map_or(name.clone(), |around| format!("{around} > {name}"));
        paths.insert(one.element.id, path);
    }
    let expected: Expected = serde_json::from_str(data.expected).unwrap();
    let [cascade] = expected.incidents.as_slice() else {
        panic!("not one incident");
    };
    let explained = cascade.consequences.iter();
    let explained = explained.chain(&cascade.failed_containers);
    let mut explained: Vec<&str> = explained.map(|it| it.element.as_str()).collect();

    let batch = new_id();
    let reply = click_with(&mut desk.editor, &run, &batch).await;
    assert_eq!((reply.status, reply.json()), (200, json!({ "cards": 1 })));
    let shown = board(&desk.editor, &desk.campaign).await;
    let [card] = shown["nodes"]
        .as_object()
        .unwrap()
        .values()
        .collect::<Vec<_>>()[..]
    else {
        panic!("not one card: {}", shown["nodes"]);
    };
    assert_eq!(card["content"]["title"], "Login fails");
    assert_eq!(card["visibility"]["level"], "internal");
    assert_eq!(card["added"]["by"]["type"], "algorithm");
    let kind = &card["content"]["kind"];
    assert_eq!(kind["affected"], json!(["POST /api/session"]));
    let consequences = kind["consequences"].as_array().unwrap().iter();
    let mut names: Vec<&str> = consequences
        .map(|it| {
            let id: ElementId = serde_json::from_value(it["element"].clone()).unwrap();
            assert!(paths[&id].ends_with(it["name"].as_str().unwrap()));
            paths[&id].as_str()
        })
        .collect();
    names.sort_unstable();
    explained.sort_unstable();
    assert_eq!(names, explained);
    assert_eq!(shown["links"], json!({}));

    // A second click writes nothing. The same one after a lost answer counts the same card.
    let pool = options.connect_with(database).await.unwrap();
    let records = count(&pool, "board_records").await;
    assert_eq!(click(&mut desk.editor, &run).await, 0);
    let reply = click_with(&mut desk.editor, &run, &batch).await;
    assert_eq!(reply.json(), json!({ "cards": 1 }));
    assert_eq!(count(&pool, "board_records").await, records);
    assert_eq!(board(&desk.editor, &desk.campaign).await, shown);
}

#[sqlx::test(migrations = false)]
async fn one_undo_takes_the_cards_back_and_a_click_brings_them_again(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let (run, campaign) = (desk.run.clone(), desk.campaign.clone());
    let pool = options.connect_with(database.clone()).await.unwrap();
    analyzed(&desk, &pool, &three(&run)).await;
    assert_eq!(click(&mut desk.editor, &run).await, 3);
    let undo = json!({ "batch": new_id() });
    let path = format!("{campaign}/board/undo");
    let reply = desk.editor.send("POST", &path, Some(undo)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let shown = board(&desk.editor, &campaign).await;
    assert_eq!(
        (&shown["nodes"], &shown["problems"]),
        (&json!({}), &json!({}))
    );
    assert_eq!(click(&mut desk.editor, &run).await, 3);

    // One that a person removed doesn't come back.
    let shown = board(&desk.editor, &campaign).await;
    let id = shown["nodes"].as_object().unwrap().keys().next().unwrap();
    let ops = json!([{ "type": "remove_node", "id": id }]);
    let body = json!({ "batch": new_id(), "ops": ops });
    let path = format!("{campaign}/board/changes");
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(click(&mut desk.editor, &run).await, 0);
}

#[sqlx::test(migrations = false)]
async fn clicks_at_once_on_two_servers_give_each_incident_once(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let desk = Desk::new(&database).await;
    let run = desk.run.clone();
    let pool = options.connect_with(database.clone()).await.unwrap();
    analyzed(&desk, &pool, &three(&run)).await;
    let mut ben = colleague(&desk, "ben", Role::Edit).await;
    let second = desk.server.start_another(&database).await;
    ben.server = second.address;
    let mut clicks = JoinSet::new();
    for number in 0..10 {
        let person = if number % 2 == 0 { &desk.editor } else { &ben };
        let (mut client, run) = (person.clone(), run.clone());
        clicks.spawn(async move { click(&mut client, &run).await });
    }
    let mut new = clicks.join_all().await;
    new.sort_unstable();
    assert_eq!(new, [0, 0, 0, 0, 0, 0, 0, 0, 0, 3]);
    let shown = board(&ben, &desk.campaign).await;
    assert_eq!(shown["nodes"].as_object().unwrap().len(), 3);
    assert_eq!(count(&pool, "incident_cards").await, 3);
}

#[sqlx::test(migrations = false)]
async fn only_editors_may_and_a_hidden_card_is_never_counted(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let (run, campaign) = (desk.run.clone(), desk.campaign.clone());
    let pool = options.connect_with(database.clone()).await.unwrap();
    analyzed(&desk, &pool, &three(&run)).await;
    let mut client = colleague(&desk, "client", Role::View).await;
    let reply = click_with(&mut client, &run, &new_id()).await;
    assert_eq!((reply.status, reply.error()), (404, "not_found".to_owned()));

    let batch = new_id();
    click_with(&mut desk.editor, &run, &batch).await;
    let shown = board(&desk.editor, &campaign).await;
    let id = shown["nodes"].as_object().unwrap().keys().next().unwrap();
    let item = json!({ "type": "node", "id": id });
    let ops = json!([{ "type": "set_level", "item": item, "level": "private" }]);
    let body = json!({ "batch": new_id(), "ops": ops });
    let path = format!("{campaign}/board/changes");
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);

    let mut ben = colleague(&desk, "ben", Role::Edit).await;
    assert_eq!(click(&mut ben, &run).await, 0);
    let seen = board(&ben, &campaign).await;
    assert_eq!(seen["nodes"].as_object().unwrap().len(), 2);
    // Someone else's batch says nothing about what it did.
    let reply = click_with(&mut ben, &run, &batch).await;
    assert_eq!((reply.status, reply.error()), (422, "id_in_use".to_owned()));
}

#[sqlx::test(migrations = false)]
async fn a_problem_of_the_load_generator_gets_one_card_with_its_lines(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    let log = "2026-03-03 09:00:00,000 INFO o.a.j.e.StandardJMeterEngine: Running the test!\n\
               2026-03-03 09:10:00,000 ERROR o.a.j.JMeter: Uncaught exception in thread 1-12\n\
               java.lang.OutOfMemoryError: Java heap space\n\
               2026-03-03 09:11:00,000 INFO o.a.j.r.Summariser: Tidying up\n";
    desk.upload("jmeter.log", log.as_bytes()).await;
    let limits = json!({ "default": { "average": null, "percentiles": {}, "error_rate": 10_000 }, "overrides": {} });
    let path = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &path, Some(limits)).await;
    assert!(reply.status < 300, "{}", reply.body);
    desk.server.work().await;

    let (run, batch) = (desk.run.clone(), new_id());
    let reply = click_with(&mut desk.editor, &run, &batch).await;
    assert_eq!((reply.status, reply.json()), (200, json!({ "cards": 2 })));
    let shown = board(&desk.editor, &desk.campaign).await;
    let nodes = shown["nodes"].as_object().unwrap();
    let titled = |title: &str| {
        let mut all = nodes.values();
        all.find(|it| it["content"]["title"] == title).unwrap()
    };
    let card = titled("The load generator ran out of memory");
    assert_eq!(card["visibility"]["level"], "internal");
    assert_ne!(
        card["home"]["problem"],
        titled("Login fails")["home"]["problem"]
    );
    let links: Vec<&Value> = shown["links"].as_object().unwrap().values().collect();
    let [link] = links.as_slice() else {
        panic!("not one link: {links:?}");
    };
    assert_eq!(link["to"], card["id"]);

    let path = format!(
        "{}/board/cards/{}/reading",
        desk.campaign,
        link["from"].as_str().unwrap()
    );
    let evidence = desk.editor.get(&path).await.json();
    let lines = evidence["drawing"]["lines"].as_array().unwrap();
    let red: Vec<bool> = lines.iter().map(|it| it["red"] == true).collect();
    assert_eq!(red, [false, false, true, false], "{evidence}");
    assert_eq!(
        lines[2]["words"],
        "java.lang.OutOfMemoryError: Java heap space"
    );

    // The same click after a lost answer counts the same cards, and another one adds nothing.
    let reply = click_with(&mut desk.editor, &run, &batch).await;
    assert_eq!(reply.json(), json!({ "cards": 2 }));
    assert_eq!(click(&mut desk.editor, &run).await, 0);
    assert_eq!(board(&desk.editor, &desk.campaign).await, shown);
}

#[sqlx::test(migrations = false)]
async fn a_rule_suggests_a_cause_that_one_undo_takes_away_and_a_no_settles(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let (run, campaign) = (desk.run.clone(), desk.campaign.clone());
    let pool = options.connect_with(database.clone()).await.unwrap();
    let mut incident = failing(SampleOf::Label("Pay".to_owned()), window(10_000, 40_000));
    incident.codes = vec![FailureCode {
        code: "504".to_owned(),
        message: "Gateway Timeout".to_owned(),
        failures: 12,
        is_consequence: false,
    }];
    analyzed(&desk, &pool, &findings(&run, vec![incident])).await;
    // The symptom, and what is suggested about it.
    assert_eq!(click(&mut desk.editor, &run).await, 2);

    let shown = board(&desk.editor, &campaign).await;
    let proposals = shown["proposals"].as_object().unwrap();
    let [suggestion] = proposals.keys().collect::<Vec<_>>()[..] else {
        panic!("not one suggestion: {proposals:?}");
    };
    let changes = format!("{campaign}/board/changes");
    let body = json!({ "batch": new_id(), "accept": [suggestion] });
    let reply = desk.editor.send("POST", &changes, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let shown = board(&desk.editor, &campaign).await;
    assert_eq!(shown["nodes"].as_object().unwrap().len(), 2);
    let links: Vec<_> = shown["links"].as_object().unwrap().values().collect();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["content"]["kind"], "causes");

    let undo = json!({ "batch": new_id() });
    let path = format!("{campaign}/board/undo");
    let reply = desk.editor.send("POST", &path, Some(undo)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let shown = board(&desk.editor, &campaign).await;
    assert_eq!(shown["nodes"].as_object().unwrap().len(), 1);
    assert_eq!(shown["links"], json!({}));

    let deny = json!([{ "type": "decide_proposal", "id": suggestion, "accepted": false }]);
    let body = json!({ "batch": new_id(), "ops": deny });
    let reply = desk.editor.send("POST", &changes, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(click(&mut desk.editor, &run).await, 0);
    let shown = board(&desk.editor, &campaign).await;
    assert_eq!(shown["proposals"].as_object().unwrap().len(), 1);
}
