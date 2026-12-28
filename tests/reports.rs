//! The report of a real analysis as a file, for us and for a client.

use redthread_core::Role;
use redthread_testgen::{Scenario, generate};
use redthread_tests::desk::Desk;
use redthread_tests::{Client, PASSWORD, Reply};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

const POOL: &str = "Every login waits for a connection.";
const INDEX: &str = "Each login reads the whole table of sessions.";

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn node(id: &str) -> Value {
    json!({ "type": "node", "id": id })
}

fn causes(from: &str, to: &str) -> Value {
    let person = json!({ "type": "person" });
    json!({
        "type": "add_link", "id": new_id(), "from": from, "to": to, "level": "internal",
        "content": {
            "kind": "causes", "rationale": "", "rationale_by": person, "side_by": person,
        },
    })
}

fn publish(id: &str) -> [Value; 2] {
    let item = node(id);
    [
        json!({ "type": "verify", "item": item }),
        json!({ "type": "publish", "item": item }),
    ]
}

/// The login cascade, with its incident as a card, and an internal idea between it and its cause.
struct Cascade {
    desk: Desk,
    symptom: String,
    cause: String,
}

impl Cascade {
    async fn new(database: &PgConnectOptions) -> Self {
        let mut desk = Desk::new(database).await;
        let data = generate(Scenario::LoginCascade, 1).unwrap();
        desk.upload("results.jtl", &data.results).await;
        desk.upload("script.jmx", &data.script).await;
        let limits = json!({
            "default": { "average": null, "percentiles": {}, "error_rate": 10_000 },
            "overrides": {},
        });
        let path = format!("{}/sla", desk.campaign);
        let reply = desk.editor.send("PUT", &path, Some(limits)).await;
        assert!(reply.status < 300, "{}", reply.body);
        desk.server.work().await;

        let path = format!("{}/board", desk.run);
        let batch = json!({ "batch": new_id() });
        let reply = desk.editor.send("POST", &path, Some(batch)).await;
        assert_eq!(reply.json(), json!({ "cards": 1 }));
        let path = format!("{}/board", desk.campaign);
        let mut page = desk.editor.follow(&path).await;
        let board = page.soon().await.1["board"].clone();
        let (symptom, card) = board["nodes"].as_object().unwrap().iter().next().unwrap();
        let home = json!({ "problem": card["home"]["problem"], "place": null });

        let run = desk.run.rsplit('/').next().unwrap();
        let card = |id: &str, title: &str, body: &str, kind: Value| {
            json!({
                "type": "add_node", "id": id, "home": home, "level": "internal",
                "content": { "title": title, "body": body, "by_person": [], "kind": kind },
            })
        };
        let idea = json!({
            "type": "hypothesis", "runs": [run], "status": { "type": "open" },
            "would_settle": "", "left_out": null,
        });
        let found = json!({
            "type": "root_cause", "runs": [run], "confirmed": null, "left_out": null,
        });
        let [pool, cause] = [(); 2].map(|()| new_id());
        let ops = json!([
            card(&pool, "The connection pool is exhausted", POOL, idea),
            card(&cause, "The index on sessions is missing", INDEX, found),
            causes(&pool, symptom),
            causes(&cause, &pool),
            { "type": "set_hypothesis", "id": pool, "verdict": { "type": "confirmed" } },
            { "type": "set_cause", "id": cause, "confirmed": true },
        ]);
        let symptom = symptom.clone();
        let mut cascade = Self {
            desk,
            symptom,
            cause,
        };
        cascade.change(ops).await;
        cascade
    }

    async fn change(&mut self, ops: Value) {
        let path = format!("{}/board/changes", self.desk.campaign);
        let body = json!({ "batch": new_id(), "ops": ops });
        let reply = self.desk.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    async fn publish_both(&mut self) {
        let ops = [publish(&self.symptom), publish(&self.cause)].concat();
        self.change(json!(ops)).await;
    }

    async fn file(&mut self, version: &str) -> String {
        let choices = format!("version={version}&runs=every&timezone=Europe%2FZurich");
        let reply = ask(&mut self.desk.editor, &self.desk.campaign, &choices).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        reply.body
    }

    async fn unexplained(&mut self) -> Value {
        let path = format!("{}/report/unexplained", self.desk.campaign);
        self.desk.editor.get(&path).await.json()
    }
}

async fn ask(client: &mut Client, campaign: &str, choices: &str) -> Reply {
    client.get(&format!("{campaign}/report.md?{choices}")).await
}

fn part<'a>(file: &'a str, heading: &str) -> &'a str {
    let (_, rest) = file.split_once(heading).unwrap();
    rest.split("\n## ").next().unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_editor_gets_a_file_with_numbers_and_causes(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let campaign = cascade.desk.campaign.clone();
    let choices = "version=client&runs=what_matters&timezone=Europe%2FZurich";
    let reply = ask(&mut cascade.desk.editor, &campaign, choices).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(
        reply.headers["content-type"],
        "text/markdown; charset=utf-8"
    );
    let disposition = &reply.headers["content-disposition"];
    assert_eq!(disposition, "attachment; filename*=UTF-8''Checkout.md");
    // Nothing is public yet, and nothing in the file says that something is missing.
    let numbers = reply.body;
    for hidden in [POOL, INDEX, "index", "## Findings", "Internal", "We found"] {
        assert!(!numbers.contains(hidden), "{hidden} in {numbers}");
    }
    assert!(numbers.contains("We ran 1 test on "));
    assert!(numbers.contains(" broke an agreed limit: "));
    assert!(numbers.contains("the error rate of POST /api/session reached "));
    assert!(numbers.contains("time zone Europe/Zurich."));
    assert_eq!(cascade.unexplained().await["causes"], 1);
    assert_eq!(cascade.unexplained().await["waiting"], 0);

    let ours = cascade.file("internal").await;
    assert!(ours.contains("Internal version") && ours.contains(INDEX));
    cascade.publish_both().await;
    let theirs = cascade.file("client").await;
    assert!(theirs.contains("### 1. The index on sessions is missing"));
    assert!(theirs.contains(INDEX) && !theirs.contains("pool") && !theirs.contains(POOL));
    assert_eq!(cascade.unexplained().await["causes"], 0);
    for file in [&ours, &theirs] {
        let run = cascade.desk.run.rsplit('/').next().unwrap();
        for id in [run, &cascade.symptom, &cascade.cause, "http"] {
            assert!(!file.contains(id), "{id} in {file}");
        }
    }

    // The client still sees the cause as it was, but it isn't confirmed any more.
    let open = json!([{ "type": "set_cause", "id": cascade.cause, "confirmed": false }]);
    cascade.change(open).await;
    for version in ["internal", "client"] {
        let file = cascade.file(version).await;
        assert!(!file.contains("index"), "{version}: {file}");
    }
}

/// Needs the real threads of a board.
#[sqlx::test(migrations = false)]
async fn a_finding_goes_from_the_symptom_to_the_cause(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let ours = cascade.file("internal").await;
    let found = part(&ours, "\n## Findings");
    let places = ["Login fails: ", POOL, INDEX].map(|text| found.find(text));
    assert!(places[0].is_some() && places.is_sorted(), "{found}");
    assert!(cascade.unexplained().await["limits"].as_u64() > Some(0));

    cascade.publish_both().await;
    let theirs = cascade.file("client").await;
    let found = part(&theirs, "\n## Findings");
    let places = ["Login fails: ", INDEX].map(|text| found.find(text));
    assert!(places[0].is_some() && places.is_sorted(), "{found}");
    assert!(!theirs.contains("pool"));
    let nothing = json!({ "causes": 0, "limits": 0, "waiting": 0 });
    assert_eq!(cascade.unexplained().await, nothing);
}

#[sqlx::test(migrations = false)]
async fn a_viewer_gets_no_report_and_bad_choices_are_refused(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let campaign = desk.campaign.clone();
    let operator = &desk.server.operator;
    operator
        .add_user("client@example.com", PASSWORD)
        .await
        .unwrap();
    let done = operator.set_role("client@example.com", "editor's workspace", Role::View);
    done.await.unwrap();
    let mut viewer = desk.server.client();
    assert_eq!(
        viewer.log_in("client@example.com", PASSWORD).await.status,
        204
    );
    let good = "version=client&runs=every&timezone=UTC";
    let unknown = format!("/api/campaigns/{}", new_id());
    let never = ask(&mut viewer, &unknown, good).await;
    let reply = ask(&mut viewer, &campaign, good).await;
    assert_eq!((reply.status, reply.error()), (404, "not_found".to_owned()));
    assert_eq!(reply.body, never.body);
    let reply = viewer.get(&format!("{campaign}/report/unexplained")).await;
    assert_eq!((reply.status, reply.error()), (404, "not_found".to_owned()));

    // Without a run there is still a file.
    let reply = ask(&mut desk.editor, &campaign, good).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert!(reply.body.starts_with("# Checkout\n"));
    for (choices, status, error) in [
        ("", 400, "bad_request"),
        ("version=all&runs=every&timezone=UTC", 400, "bad_request"),
        (
            "version=client&runs=every&timezone=Here",
            422,
            "unknown_timezone",
        ),
    ] {
        let reply = ask(&mut desk.editor, &campaign, choices).await;
        assert_eq!((reply.status, reply.error()), (status, error.to_owned()));
    }
}
