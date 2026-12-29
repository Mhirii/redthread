//! The report of a real analysis on the board and as a file, for us and for a client.

use crate::setup::Laptop;
use std::collections::BTreeSet;
use std::io::{Cursor, Read};

use redthread_core::{
    Action, Actor, Amount, Batch, BatchId, CampaignId, Measured, NodeId, NodeKind, Op, Ratio, Role,
    Timestamp, change,
};
use redthread_testgen::{Scenario, generate};
use redthread_tests::desk::{Desk, path_of, send};
use redthread_tests::{Client, PASSWORD, Reply};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::task::JoinSet;
use uuid::Uuid;
use zip::ZipArchive;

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

    async fn board(&mut self) -> Value {
        let path = format!("{}/board", self.desk.campaign);
        self.desk.editor.follow(&path).await.soon().await.1["board"].clone()
    }

    async fn paragraphs(&mut self) -> Value {
        paragraphs(&self.desk.editor, &self.desk.campaign).await
    }

    /// Brings one version up to date, and gives the position of the board.
    async fn update(&mut self, version: &str) -> u64 {
        let zone = "Europe/Zurich";
        let reply = update(&mut self.desk.editor, &self.desk.campaign, version, zone).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        reply.json()["seq"].as_u64().unwrap()
    }

    /// The internal version, sentence by sentence.
    async fn page(&mut self) -> Vec<Value> {
        let path = format!("{}/report?version=internal", self.desk.campaign);
        let reply = self.desk.editor.get(&path).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        let sections = reply.json()["sections"].as_array().unwrap().clone();
        let sentences = sections.iter().map(|it| it["sentences"].as_array());
        sentences.flat_map(|it| it.unwrap().clone()).collect()
    }

    /// The sentences that the writer would write differently now.
    async fn marked(&mut self) -> Vec<Value> {
        let mut all = self.page().await;
        all.retain(|it| !it["instead"].is_null());
        all
    }

    async fn word(&mut self, text: &str, wording: Value) {
        let all = self.page().await;
        let one = all.iter().find(|it| it["text"] == text).unwrap();
        let id = one["id"].as_str().unwrap();
        let path = format!("{}/report/sentences/{id}", self.desk.campaign);
        let body = json!({ "batch": new_id(), "version": "internal", "wording": wording });
        let reply = self.desk.editor.send("PUT", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    async fn edit(&mut self, text: &str, new: &str) {
        self.word(text, json!({ "type": "own", "text": new })).await;
    }

    /// Another value for the symptom, as a new analysis would give it.
    async fn measure_again(&mut self) {
        let campaign = CampaignId(id(self.desk.campaign.rsplit('/').next().unwrap()));
        let open = self.desk.server.store.open_board(campaign).await.unwrap();
        let open = open.unwrap();
        let symptom = NodeId(id(&self.symptom));
        let kind = &open.board.nodes()[&symptom].content.kind;
        let NodeKind::Symptom {
            measured: Some(measured),
            consequences,
            ..
        } = kind.clone()
        else {
            panic!("{kind:?}")
        };
        let op = Op::SetFindings {
            id: symptom,
            measured: Some(Measured {
                value: Amount::Share {
                    ratio: Ratio::new(123_000).unwrap(),
                },
                ..measured
            }),
            consequences,
            time: None,
            phases: None,
            affected: None,
        };
        let batch = Batch {
            id: BatchId(Uuid::new_v4().as_u128()),
            campaign,
            actor: Actor::Algorithm {
                name: "incidents".to_owned(),
                version: "1".to_owned(),
                started_by: None,
            },
            at: Timestamp::from_millis(1_772_528_400_000),
        };
        let (board, records) = change(&open.board, &batch, Action::Do(vec![op])).unwrap();
        open.save(&board, &records).await.unwrap();
    }

    async fn publish_both(&mut self) {
        let ops = [publish(&self.symptom), publish(&self.cause)].concat();
        self.change(json!(ops)).await;
    }

    async fn file(&mut self, version: &str) -> String {
        let choices = format!("version={version}&timezone=Europe%2FZurich");
        let reply = ask(&mut self.desk.editor, &self.desk.campaign, &choices).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        reply.body
    }

    async fn unexplained(&mut self) -> Value {
        let path = format!("{}/report/unexplained", self.desk.campaign);
        self.desk.editor.get(&path).await.json()
    }
}

fn id(text: &str) -> u128 {
    text.parse::<Uuid>().unwrap().as_u128()
}

async fn update(client: &mut Client, campaign: &str, version: &str, zone: &str) -> Reply {
    let body = json!({ "batch": new_id(), "version": version, "timezone": zone });
    let path = format!("{campaign}/report");
    client.send("POST", &path, Some(body)).await
}

/// As this person's page has them.
async fn paragraphs(client: &Client, campaign: &str) -> Value {
    let mut page = client.follow(&format!("{campaign}/board")).await;
    page.soon().await.1["board"]["paragraphs"].clone()
}

fn texts(paragraphs: &Value) -> Vec<&str> {
    let all = paragraphs.as_object().unwrap().values();
    all.map(|it| it["text"].as_str().unwrap()).collect()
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
    let facts = cascade.unexplained().await;
    let run = &facts["runs"][0];
    assert_eq!(run["matters_to"], json!(["internal", "client"]), "{facts}");
    let one = run["id"].as_str().unwrap();
    let choices = format!("version=client&runs={one}&timezone=Europe%2FZurich");
    let reply = ask(&mut cascade.desk.editor, &campaign, &choices).await;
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
    assert!(numbers.contains("the error rate of T01\\_Login (one of its requests) reached "));
    assert!(!numbers.contains("POST /api/session"));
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
    let facts = cascade.unexplained().await;
    for nothing in ["causes", "limits", "waiting"] {
        assert_eq!(facts[nothing], 0, "{facts}");
    }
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
    let good = "version=client&timezone=UTC";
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
        ("version=all&timezone=UTC", 400, "bad_request"),
        ("version=client&runs=1&timezone=UTC", 400, "bad_request"),
        ("version=client&timezone=Here", 422, "unknown_timezone"),
    ] {
        let reply = ask(&mut desk.editor, &campaign, choices).await;
        assert_eq!((reply.status, reply.error()), (status, error.to_owned()));
    }
}

#[sqlx::test(migrations = false)]
async fn an_update_writes_what_is_new_and_keeps_what_a_person_wrote(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let first = cascade.update("internal").await;
    let written = cascade.paragraphs().await;
    let all = texts(&written);
    assert!(all.contains(&POOL) && all.contains(&INDEX), "{all:?}");
    assert!(all.iter().any(|it| it.starts_with("We ran 1 test on ")));
    // A second time there is nothing to write, so the board stays where it is.
    assert_eq!(cascade.update("internal").await, first);

    cascade.edit(POOL, "The pool was too small.").await;
    assert_eq!(cascade.update("internal").await, first + 1);
    let (cause, symptom) = (cascade.cause.clone(), cascade.symptom.clone());
    let body = |id: &str, text: &str| json!({ "type": "edit_node", "id": id, "title": null, "body": text });
    cascade
        .change(json!([body(&cause, "The table has no index.")]))
        .await;
    // Both sentences of the edited card and the new one of the cause would be different.
    let nodes = cascade.board().await["nodes"].clone();
    let mut ideas = nodes.as_object().unwrap().iter();
    let idea = ideas.find(|(id, node)| {
        let is_other = **id != cause && **id != symptom;
        is_other && node["content"]["body"] == POOL
    });
    let idea = idea.unwrap().0.clone();
    cascade.change(json!([body(&idea, "Other facts.")])).await;
    assert_eq!(cascade.update("internal").await, first + 4);
    let written = cascade.paragraphs().await;
    let all = texts(&written);
    assert!(all.contains(&"The pool was too small."), "{all:?}");
    assert!(all.contains(&"The table has no index."), "{all:?}");
    assert!(!all.contains(&INDEX) && !all.contains(&"Other facts."));

    // The other version is its own, and rests only on what is public.
    cascade.publish_both().await;
    cascade.update("client").await;
    let written = cascade.paragraphs().await;
    let theirs = written.as_object().unwrap().values();
    let theirs: Vec<_> = theirs.filter(|it| it["version"] == "client").collect();
    assert!(theirs.len() > 5);
    for paragraph in theirs {
        let text = paragraph["text"].as_str().unwrap();
        assert!(!text.contains("pool") && text != "Other facts.", "{text}");
        for card in paragraph["rests_on"].as_array().unwrap() {
            assert!(
                [&cascade.cause, &cascade.symptom]
                    .iter()
                    .any(|it| card == *it)
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn updates_at_once_on_two_servers_write_each_sentence_once(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let start = cascade.board().await["seq"].as_u64().unwrap();
    let mut ben = cascade.desk.member("ben", Role::Edit).await;
    let second = cascade.desk.server.start_another(&database).await;
    ben.server = second.address;
    let mut clicks = JoinSet::new();
    for number in 0..8 {
        let (person, zone) = match number % 2 {
            0 => (&cascade.desk.editor, "Europe/Zurich"),
            _ => (&ben, "America/New_York"),
        };
        let (mut client, campaign) = (person.clone(), cascade.desk.campaign.clone());
        clicks.spawn(async move { update(&mut client, &campaign, "internal", zone).await });
    }
    let mut ends = BTreeSet::new();
    for reply in clicks.join_all().await {
        assert_eq!(reply.status, 200, "{}", reply.body);
        ends.insert(reply.json()["seq"].as_u64().unwrap());
    }
    // One wrote everything, in one timezone, and the others found nothing to do.
    let written = cascade.paragraphs().await;
    let count = written.as_object().unwrap().len() as u64;
    assert_eq!(ends, BTreeSet::from([start + count]));
    let all = texts(&written);
    let zones = all.iter().filter(|it| it.contains("time zone "));
    assert_eq!(zones.count(), 1, "{all:?}");
}

#[sqlx::test(migrations = false)]
async fn one_undo_takes_a_whole_update_back(_: PgPoolOptions, database: PgConnectOptions) {
    let mut cascade = Cascade::new(&database).await;
    let campaign = cascade.desk.campaign.clone();
    let mut ben = cascade.desk.member("ben", Role::Edit).await;
    let path = |step: &str| format!("{campaign}/board/{step}");
    cascade.update("internal").await;
    let before = cascade.paragraphs().await;
    let new = json!([{
        "type": "edit_node", "id": cascade.cause, "title": "No index", "body": "It is gone.",
    }]);
    cascade.change(new).await;
    let batch = new_id();
    let body = json!({ "batch": batch, "version": "internal", "timezone": "UTC" });
    let report = format!("{campaign}/report");
    let first = ben.send("POST", &report, Some(body.clone())).await.json();
    let after = cascade.paragraphs().await;
    assert!(texts(&after).contains(&"It is gone."));
    // A second try after a lost answer.
    let again = ben.send("POST", &report, Some(body)).await.json();
    assert_eq!(first, again);

    // It is Ben's step, because he asked for it.
    let step = json!({ "batch": new_id() });
    let reply = ben.send("POST", &path("undo"), Some(step)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let undone = reply.json()["changes"].clone();
    // The page can say that it was the report: nothing else is different.
    assert!(undone["paragraphs"].as_object().unwrap().len() > 1);
    assert_eq!(undone["nodes"], json!({}));
    let now = cascade.paragraphs().await;
    assert_eq!(without_positions(&now), without_positions(&before));
    let step = json!({ "batch": new_id() });
    let reply = ben.send("POST", &path("undo"), Some(step)).await;
    assert_eq!(reply.error(), "nothing_to_undo");
    let step = json!({ "batch": new_id() });
    let reply = ben.send("POST", &path("redo"), Some(step)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let now = cascade.paragraphs().await;
    assert_eq!(without_positions(&now), without_positions(&after));
}

/// An undo is a change of its own, with a position of its own.
fn without_positions(paragraphs: &Value) -> Value {
    let mut paragraphs = paragraphs.clone();
    for paragraph in paragraphs.as_object_mut().unwrap().values_mut() {
        paragraph.as_object_mut().unwrap().remove("content_seq");
    }
    paragraphs
}

#[sqlx::test(migrations = false)]
async fn the_report_keeps_the_timezone_of_the_first_time(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let campaign = cascade.desk.campaign.clone();
    let editor = &mut cascade.desk.editor;
    // One that is refused isn't the first.
    let reply = update(editor, &campaign, "internal", "Here").await;
    assert_eq!(
        (reply.status, reply.error()),
        (422, "unknown_timezone".to_owned())
    );
    let first = update(editor, &campaign, "internal", "Asia/Tokyo").await;
    let mut ben = cascade.desk.member("ben", Role::Edit).await;
    let second = update(&mut ben, &campaign, "internal", "Europe/Zurich").await;
    assert_eq!(first.body, second.body);
    update(&mut ben, &campaign, "client", "Europe/Zurich").await;
    let written = cascade.paragraphs().await;
    let all = texts(&written);
    let zones = all.iter().filter(|it| it.contains("time zone Asia/Tokyo"));
    assert_eq!(zones.count(), 2, "{all:?}");
}

#[sqlx::test(migrations = false)]
async fn only_an_editor_writes_and_no_private_card_is_in_it(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let campaign = cascade.desk.campaign.clone();
    let mut viewer = cascade.desk.member("client", Role::View).await;
    let unknown = format!("/api/campaigns/{}", new_id());
    let never = update(&mut viewer, &unknown, "client", "UTC").await;
    let reply = update(&mut viewer, &campaign, "client", "UTC").await;
    assert_eq!((reply.status, &reply.body), (404, &never.body));
    let (_, token) = cascade.desk.editor.create_token("agent", false).await;
    let mut agent = Client::agent(cascade.desk.server.address, &token);
    let reply = update(&mut agent, &campaign, "internal", "UTC").await;
    assert_eq!(reply.status, 403, "{}", reply.body);
    let bad = json!({ "batch": new_id(), "version": "both", "timezone": "UTC" });
    let path = format!("{campaign}/report");
    let reply = cascade.desk.editor.send("POST", &path, Some(bad)).await;
    assert_eq!(reply.status, 400, "{}", reply.body);
    assert_eq!(cascade.paragraphs().await, json!({}));

    // A confirmed cause that only its owner sees, who is the one who writes the report.
    let nodes = cascade.board().await["nodes"].clone();
    let home = &nodes[&cascade.symptom]["home"];
    let run = cascade.desk.run.rsplit('/').next().unwrap();
    let own = new_id();
    let mut link = causes(&own, &cascade.symptom);
    link["level"] = json!("private");
    let ops = json!([
        { "type": "add_node", "id": own, "level": "private",
          "home": { "problem": home["problem"], "place": null },
          "content": { "title": "My giraffe", "body": "A giraffe did it.", "by_person": [],
              "kind": { "type": "root_cause", "runs": [run], "confirmed": null, "left_out": null } } },
        link,
        { "type": "set_cause", "id": own, "confirmed": true },
    ]);
    cascade.change(ops).await;
    for version in ["internal", "client"] {
        cascade.update(version).await;
    }
    let written = cascade.paragraphs().await;
    assert!(written.as_object().unwrap().len() > 10);
    assert!(!written.to_string().contains("giraffe"), "{written}");
    assert!(!written.to_string().contains(&own), "{written}");
    assert_eq!(paragraphs(&viewer, &campaign).await, json!({}));
}

#[sqlx::test(migrations = false)]
async fn a_sentence_in_someones_own_words_is_in_the_file(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    // Nothing is stored, so there is nothing to change.
    assert!(cascade.page().await.is_empty());
    cascade.update("internal").await;
    cascade.edit(POOL, "The pool was too small.").await;
    let file = cascade.file("internal").await;
    assert!(file.contains("The pool was too small.") && !file.contains(POOL));
    let mine = "The pool was too small.";
    cascade.word(mine, json!({ "type": "written" })).await;
    let file = cascade.file("internal").await;
    assert!(file.contains(POOL) && !file.contains(mine));
    assert!(cascade.page().await.iter().all(|it| it["edited"] == false));

    let path = format!("{}/report/sentences/{}", cascade.desk.campaign, new_id());
    let body =
        json!({ "batch": new_id(), "version": "internal", "wording": { "type": "written" } });
    let reply = cascade.desk.editor.send("PUT", &path, Some(body)).await;
    assert_eq!((reply.status, reply.error()), (404, "not_found".to_owned()));
}

#[sqlx::test(migrations = false)]
async fn a_changed_value_marks_the_sentence_that_names_it_and_no_other(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    cascade.update("internal").await;
    assert!(cascade.marked().await.is_empty());
    cascade.measure_again().await;
    let marked = cascade.marked().await;
    assert_eq!(marked.len(), 1, "{marked:?}");
    let was = marked[0]["text"].as_str().unwrap().to_owned();
    assert!(was.starts_with("Login fails: ") && !was.contains("12.3%"));
    let now = marked[0]["instead"].as_str().unwrap();
    assert!(now.contains("12.3%"), "{now}");
    // The file says what the page says.
    assert!(cascade.file("internal").await.contains(&was));

    cascade.word(&was, json!({ "type": "still_true" })).await;
    assert!(cascade.marked().await.is_empty());
    cascade.update("internal").await;
    let page = cascade.page().await;
    let kept = page.iter().find(|it| it["text"] == *was).unwrap();
    assert_eq!(kept["edited"], true);
}

#[sqlx::test(migrations = false)]
async fn a_reopened_cause_is_not_in_the_file_without_an_update(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let nodes = cascade.board().await["nodes"].clone();
    let home = &nodes[&cascade.symptom]["home"]["problem"];
    let run = cascade.desk.run.rsplit('/').next().unwrap();
    let other = new_id();
    let ops = json!([
        { "type": "add_node", "id": other, "level": "internal",
          "home": { "problem": home, "place": null },
          "content": { "title": "The disk is full", "body": "Nobody empties it.", "by_person": [],
              "kind": { "type": "root_cause", "runs": [run], "confirmed": null,
                  "left_out": null } } },
        causes(&other, &cascade.symptom),
        { "type": "set_cause", "id": other, "confirmed": true },
    ]);
    cascade.change(ops).await;
    cascade.update("internal").await;
    cascade.edit(INDEX, "The index was never there.").await;
    let file = cascade.file("internal").await;
    assert!(
        part(&file, "\n## Summary").contains("The index on sessions is missing"),
        "{file}"
    );

    let reopen = |id: &str| json!([{ "type": "set_cause", "id": id, "confirmed": false }]);
    // The other one stays, and nothing in the file names this one any more.
    cascade.change(reopen(&cascade.cause.clone())).await;
    let file = cascade.file("internal").await;
    assert!(file.contains("The disk is full"), "{file}");
    assert!(!file.contains("The index on sessions is missing"), "{file}");
    assert!(!file.contains("The index was never there."), "{file}");

    cascade.change(reopen(&other)).await;
    let file = cascade.file("internal").await;
    assert!(!file.contains("## Findings") && !file.contains("The disk is full"));
    let page = cascade.page().await;
    assert!(
        !page
            .iter()
            .any(|it| it["text"] == "The index was never there.")
    );
}

#[sqlx::test(migrations = false)]
async fn a_new_card_before_an_edited_sentence_leaves_it_at_its_own_card(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    cascade.update("internal").await;
    cascade.edit(INDEX, "The index was never there.").await;
    let nodes = cascade.board().await["nodes"].clone();
    let home = &nodes[&cascade.symptom]["home"]["problem"];
    let run = cascade.desk.run.rsplit('/').next().unwrap();
    let between = new_id();
    let ops = json!([
        { "type": "add_node", "id": between, "level": "internal",
          "home": { "problem": home, "place": null },
          "content": { "title": "The queue is full", "body": "Nobody empties it.", "by_person": [],
              "kind": { "type": "hypothesis", "runs": [run], "status": { "type": "open" },
                  "would_settle": "", "left_out": null } } },
        causes(&between, &cascade.symptom),
        causes(&cascade.cause, &between),
        { "type": "set_hypothesis", "id": between, "verdict": { "type": "confirmed" } },
    ]);
    cascade.change(ops).await;
    let file = cascade.file("internal").await;
    let found = part(&file, "\n## Findings");
    let places = ["Nobody empties it.", "The index was never there."].map(|it| found.find(it));
    assert!(places[0].is_some() && places.is_sorted(), "{found}");
    assert!(!found.contains(INDEX));
    let page = cascade.page().await;
    let mine = page.iter().find(|it| it["edited"] == true).unwrap();
    assert_eq!(mine["text"], "The index was never there.");
    assert_eq!(mine["rests_on"], json!([cascade.cause]));
}

/// The paragraphs that a tool gives.
fn told(context: &Value) -> Vec<Value> {
    let sections = context["sections"].as_array().unwrap().iter();
    let all = sections.flat_map(|it| it["paragraphs"].as_array().unwrap());
    all.cloned().collect()
}

#[sqlx::test(migrations = false)]
async fn an_agent_writes_the_report_and_rewords_it(_: PgPoolOptions, database: PgConnectOptions) {
    let mut cascade = Cascade::new(&database).await;
    let campaign = cascade.desk.campaign.rsplit('/').next().unwrap().to_owned();
    let campaign = campaign.as_str();
    let (_, token) = cascade.desk.editor.create_token("Laptop", false).await;
    let mut agent = Client::agent(cascade.desk.server.address, &token);
    let asked = json!({ "campaign": campaign });
    let empty = agent.tool("get_report_context", asked.clone()).await;
    assert_eq!(told(&empty.unwrap()), Vec::<Value>::new());

    let first = json!({ "campaign": campaign, "timezone": "Europe/Zurich" });
    let saved = agent.tool("save_report", first).await.unwrap();
    assert_ne!(saved["paragraphs"], 0);
    let context = agent.tool("get_report_context", asked.clone()).await;
    let paragraphs = told(&context.unwrap());
    let is_index = |it: &&Value| it["text"].as_str().unwrap().contains(INDEX);
    let index = paragraphs.iter().find(is_index).unwrap();
    assert!(
        index["rests_on"]
            .as_array()
            .unwrap()
            .contains(&json!(cascade.cause))
    );

    let better = "Without an index, each login reads the whole table of sessions.";
    let reword = |text: &str| {
        json!({
            "campaign": campaign, "model": "Model 1",
            "wording": [{ "paragraph": index["id"], "text": text }],
        })
    };
    agent.tool("save_report", reword(better)).await.unwrap();
    assert!(cascade.file("internal").await.contains(better));
    // Its facts are the same, so an update leaves it.
    cascade.update("internal").await;
    assert!(cascade.file("internal").await.contains(better));

    // What was tested on is empty until someone says it, and an agent may.
    let blank = paragraphs.iter().find(|it| it["text"] == "").unwrap();
    let environment = "Four pods with 2 GB each.";
    let filled = json!({
        "campaign": campaign,
        "wording": [{ "paragraph": blank["id"], "text": environment }],
    });
    agent.tool("save_report", filled).await.unwrap();
    assert!(cascade.file("internal").await.contains(environment));

    // What a person says about it stays.
    cascade
        .edit(better, "The table of sessions has no index.")
        .await;
    let refused = agent.tool("save_report", reword("Another one.")).await;
    let refused = refused.unwrap_err();
    assert!(refused.contains("A person edited"), "{refused}");
    let file = cascade.file("internal").await;
    assert!(file.contains("The table of sessions has no index."));

    let (_, token) = cascade.desk.editor.create_token("Client", true).await;
    let mut agent = Client::agent(cascade.desk.server.address, &token);
    for tool in ["get_report_context", "save_report"] {
        agent.tool(tool, asked.clone()).await.unwrap_err();
    }
}

/// The parts of a PowerPoint file.
async fn slides(cascade: &mut Cascade, version: &str) -> Vec<(String, Vec<u8>)> {
    let choices = format!("version={version}&timezone=Europe%2FZurich");
    let path = format!("{}/report.pptx?{choices}", cascade.desk.campaign);
    let (reply, file) = cascade.desk.editor.download(&path).await;
    assert_eq!(reply.status, 200);
    assert!(reply.headers["content-type"].ends_with("presentationml.presentation"));
    // Ours can't be taken for the one of the client.
    let name = match version {
        "internal" => "Checkout%20%28internal%29.pptx",
        _ => "Checkout.pptx",
    };
    assert!(reply.headers["content-disposition"].ends_with(&format!("''{name}")));
    let mut zip = ZipArchive::new(Cursor::new(file)).unwrap();
    let all = (0..zip.len()).map(|at| {
        let mut part = zip.by_index(at).unwrap();
        let mut content = Vec::new();
        part.read_to_end(&mut content).unwrap();
        (part.name().unwrap().into_owned(), content)
    });
    all.collect()
}

#[sqlx::test(migrations = false)]
async fn slides_show_the_run_and_the_screenshot_of_a_finding(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let start = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice();
    let picture = [start, &800_u32.to_be_bytes(), &600_u32.to_be_bytes()].concat();
    let file = path_of(&cascade.desk.announce("plan.png", picture.len()).await);
    send(&mut cascade.desk.editor, &file, 1, &picture).await;
    let reply = cascade.desk.editor.post(&format!("{file}/complete")).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let run = cascade.desk.run.rsplit('/').next().unwrap().to_owned();
    let (card, id) = (new_id(), file.rsplit('/').next().unwrap());
    let person = json!({ "type": "person" });
    let ops = json!([
        { "type": "add_node", "id": card, "home": null, "level": null, "content": {
            "title": "The plan of the query", "body": "", "by_person": [], "kind": {
                "type": "evidence", "run": run, "time": null, "strokes": [],
                "content": { "type": "file", "file": id }, "body_by": person,
            },
        } },
        { "type": "add_link", "id": new_id(), "from": card, "to": cascade.cause,
          "level": "internal", "content": {
            "kind": "supports", "rationale": "", "rationale_by": person, "side_by": person,
        } },
    ]);
    cascade.change(ops).await;
    cascade.publish_both().await;

    let ours = slides(&mut cascade, "internal").await;
    assert!(ours.iter().any(|(_, content)| *content == picture));
    assert!(ours.iter().any(|(name, _)| name.starts_with("ppt/charts/")));
    let text = |parts: &[(String, Vec<u8>)]| -> String {
        let slides = parts
            .iter()
            .filter(|(name, _)| name.starts_with("ppt/slides/slide"));
        slides
            .map(|(_, content)| String::from_utf8_lossy(content).into_owned())
            .collect()
    };
    for said in [POOL, INDEX, "Internal version"] {
        assert!(text(&ours).contains(said), "{said}");
    }

    let theirs = slides(&mut cascade, "client").await;
    assert!(theirs.iter().all(|(name, _)| !name.contains("media")));
    let theirs = text(&theirs);
    assert!(theirs.contains(INDEX));
    for hidden in [POOL, "Internal version", "The plan of the query"] {
        assert!(!theirs.contains(hidden), "{hidden}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_agent_adds_a_screenshot_and_takes_the_report_along(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let campaign = cascade.desk.campaign.rsplit('/').next().unwrap().to_owned();
    let run = cascade.desk.run.rsplit('/').next().unwrap().to_owned();
    let (token_id, token) = cascade.desk.editor.create_token("Laptop", false).await;
    let path = format!("/api/tokens/{token_id}");
    let allowed = json!({ "approve": true });
    let reply = cascade.desk.editor.send("PUT", &path, Some(allowed)).await;
    assert!(reply.status < 300, "{}", reply.body);
    let mut agent = Client::agent(cascade.desk.server.address, &token);
    let laptop = Laptop::new(&cascade.desk.server, &token);

    let start = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice();
    let picture = [start, &800_u32.to_be_bytes(), &600_u32.to_be_bytes()].concat();
    let shot = laptop.write("pool.png", &picture);
    let file = laptop.upload(&mut agent, &json!(run), &shot).await;
    let ours = json!({ "run": run });
    let status = agent.tool("get_job_status", ours.clone()).await.unwrap();
    assert_eq!(status["pictures"][0]["file"], file);
    assert_eq!(status["pictures"][0]["size"], picture.len());
    // Nobody else sees it yet, although they may edit here.
    let mut ben = cascade.desk.member("ben", Role::Edit).await;
    let (_, other) = ben.create_token("Laptop", false).await;
    let mut other = Client::agent(cascade.desk.server.address, &other);
    let status = other.tool("get_job_status", ours.clone()).await.unwrap();
    assert_eq!(status["pictures"], json!([]));
    let download = format!("/api/files/{}/download", file.as_str().unwrap());
    assert_eq!(ben.get(&download).await.status, 404);

    let position = agent
        .tool("get_board", json!({ "campaign": campaign }))
        .await;
    let ops = json!([
        { "type": "add_node", "id": "new:shot", "home": null, "content": {
            "title": "The pool was full", "body": "", "kind": {
                "type": "evidence", "run": run,
                "time": { "window": { "start": 1_772_528_400_000_i64, "end": 1_772_528_460_000_i64 } },
                "content": { "type": "file", "file": file },
            },
        } },
        { "type": "add_link", "id": "new:link", "from": "new:shot", "to": cascade.cause,
          "content": { "kind": "supports", "rationale": "It is full." } },
    ]);
    let asked = json!({
        "campaign": campaign, "position": position.unwrap()["position"], "ops": ops,
        "reason": "The dashboard shows it.", "how_sure": "high", "rests_on": [cascade.cause],
    });
    let answer = agent.tool("propose_ops", asked.clone()).await.unwrap();
    if answer["outcome"] == "waits_for_a_decision" {
        let yes = json!({
            "campaign": campaign, "proposal": answer["suggestion"], "accept": true,
        });
        agent.tool("resolve_proposal", yes).await.unwrap();
    }
    let status = other.tool("get_job_status", ours).await.unwrap();
    assert_eq!(status["pictures"][0]["file"], file);
    // One that never arrived can't be shown.
    let mut lost = asked;
    lost["ops"][0]["content"]["kind"]["content"]["file"] = json!(new_id());
    agent.tool("propose_ops", lost).await.unwrap_err();

    for (version, format, name) in [
        ("internal", "powerpoint", "team's own.pptx"),
        ("client", "markdown", "client.md"),
    ] {
        let path = laptop.write(name, b"old");
        let asked = json!({
            "campaign": campaign, "version": version, "format": format, "path": path,
            "timezone": "Europe/Zurich",
        });
        let answer = agent.tool("download_report", asked).await.unwrap();
        laptop.finish(laptop.start(&answer)).await;
        let file = std::fs::read(path).unwrap();
        if format == "markdown" {
            let app = cascade.file(version).await;
            assert_eq!(String::from_utf8(file).unwrap(), app);
            continue;
        }
        let mut zip = ZipArchive::new(Cursor::new(file)).unwrap();
        let mut parts = Vec::new();
        for at in 0..zip.len() {
            let mut content = Vec::new();
            zip.by_index(at).unwrap().read_to_end(&mut content).unwrap();
            parts.push(content);
        }
        assert!(parts.contains(&picture));
    }

    let (_, public) = cascade.desk.editor.create_token("Client", true).await;
    let mut public = Client::agent(cascade.desk.server.address, &public);
    let asked = json!({
        "campaign": campaign, "version": "client", "format": "markdown", "path": "/tmp/x.md",
    });
    public.tool("download_report", asked).await.unwrap_err();
    let upload = json!({ "run": run, "path": "/tmp/x.png", "size": 20 });
    public.tool("upload_file", upload).await.unwrap_err();
}

#[sqlx::test(migrations = false)]
async fn an_agent_says_what_a_run_was_and_replaces_nothing(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut cascade = Cascade::new(&database).await;
    let (_, token) = cascade.desk.editor.create_token("Laptop", false).await;
    let mut agent = Client::agent(cascade.desk.server.address, &token);
    let campaign = cascade.desk.campaign.rsplit('/').next().unwrap().to_owned();
    let first = cascade.desk.run.rsplit('/').next().unwrap().to_owned();
    let kind = |run: &str, kind: &str| json!({ "run": run, "kind": kind });
    let set = agent.tool("update_run", kind(&first, "baseline")).await;
    assert_eq!(set.unwrap()["changed"], true);
    let again = agent
        .tool("update_run", kind(&first, "load"))
        .await
        .unwrap();
    assert_eq!(
        (&again["changed"], &again["kind"]),
        (&json!(false), &json!("baseline"))
    );

    let new = json!({ "campaign": campaign });
    let second = agent.tool("create_run", new).await.unwrap()["run"].clone();
    let second = second.as_str().unwrap().to_owned();
    // There is one baseline already.
    let other = agent.tool("update_run", kind(&second, "baseline")).await;
    assert_eq!(other.unwrap()["changed"], false);
    let set = agent.tool("update_run", kind(&second, "load")).await;
    assert_eq!(set.unwrap()["changed"], true);
    let data = generate(Scenario::LoginCascade, 2).unwrap();
    let path = std::mem::replace(&mut cascade.desk.run, format!("/api/runs/{second}"));
    cascade.desk.upload("results.jtl", &data.results).await;
    cascade.desk.upload("script.jmx", &data.script).await;
    cascade.desk.server.work().await;
    let asked = json!({ "run": second });
    let compared = agent.tool("compare_runs", asked).await.unwrap();
    assert!(compared.to_string().contains(&first), "{compared}");

    let result = cascade
        .desk
        .editor
        .get(&format!("{path}/analysis"))
        .await
        .json();
    let phases = result["result"]["phases"].as_array().unwrap();
    let starts = phases
        .iter()
        .skip(1)
        .map(|it| it["phase"]["window"]["start"].as_i64().unwrap());
    let edges: Vec<i64> = starts.map(|at| at + 10_000).collect();
    let bad = json!({ "run": first, "edges": [1] });
    agent.tool("set_phases", bad).await.unwrap_err();
    let moved = json!({ "run": first, "edges": edges });
    let answer = agent.tool("set_phases", moved.clone()).await.unwrap();
    assert_eq!(answer["changed"], true);
    let answer = agent.tool("set_phases", moved).await.unwrap();
    assert_eq!(answer["changed"], false);

    let project = cascade.desk.project().await;
    let project = project.rsplit('/').next().unwrap();
    let words = json!({ "project": project, "words": "index sessions" });
    let found = agent.tool("search", words).await.unwrap();
    assert_eq!(found["cards"][0]["id"], cascade.cause);

    let (_, public) = cascade.desk.editor.create_token("Client", true).await;
    let mut public = Client::agent(cascade.desk.server.address, &public);
    public
        .tool("update_run", kind(&second, "load"))
        .await
        .unwrap_err();
    let edges = json!({ "run": first, "edges": [1, 2] });
    public.tool("set_phases", edges).await.unwrap_err();
}
