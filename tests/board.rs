//! The board of a campaign: who may change it, and that nothing is lost or stored twice.

use std::collections::BTreeMap;
use std::time::Duration;

use opentelemetry::global;
use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData};
use opentelemetry_sdk::metrics::{InMemoryMetricExporter, PeriodicReader, SdkMeterProvider};
use redthread_core::{Board, Role, apply, read_record};
use redthread_tests::desk::{Desk, as_it_comes};
use redthread_tests::{Client, PASSWORD, Reply};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::task::JoinSet;
use uuid::Uuid;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

async fn send(client: &mut Client, campaign: &str, body: Value) -> Reply {
    let path = format!("{campaign}/board/changes");
    client.send("POST", &path, Some(body)).await
}

/// Does all of it in one batch, and gives the new position.
async fn change(client: &mut Client, campaign: &str, ops: Value) -> u64 {
    let reply = send(client, campaign, json!({ "batch": new_id(), "ops": ops })).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()["seq"].as_u64().unwrap()
}

fn problem(id: &str) -> Value {
    json!({ "type": "add_problem", "id": id, "name": "Slow checkout", "place": null })
}

fn card(id: &str, problem: &str, kind: Value) -> Value {
    json!({
        "type": "add_node", "id": id, "home": { "problem": problem, "place": null }, "level": "internal",
        "content": { "title": "A card", "body": "", "kind": kind, "by_person": [] },
    })
}

fn hypothesis(run: &str) -> Value {
    json!({
        "type": "hypothesis", "runs": [run], "status": { "type": "open" },
        "would_settle": "", "left_out": null,
    })
}

fn retitle(id: &str, title: &str) -> Value {
    json!({ "type": "edit_node", "id": id, "title": title, "body": null })
}

fn id_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

/// The stored board, and the one that its records give.
async fn both(pool: &PgPool, campaign: &str) -> (Board, Board) {
    let campaign: Uuid = id_of(campaign).parse().unwrap();
    let stored: String =
        sqlx::query_scalar("SELECT board::text FROM boards WHERE campaign_id = $1")
            .bind(campaign)
            .fetch_one(pool)
            .await
            .unwrap();
    let records: Vec<String> = sqlx::query_scalar(
        "SELECT record::text FROM board_records WHERE campaign_id = $1 ORDER BY seq",
    )
    .bind(campaign)
    .fetch_all(pool)
    .await
    .unwrap();
    let replayed = records.iter().fold(Board::default(), |board, text| {
        apply(&board, &read_record(text).unwrap()).unwrap()
    });
    (serde_json::from_str(&stored).unwrap(), replayed)
}

/// The same numbers every time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(self.0 >> 33).unwrap() % most.max(1)
    }

    fn pick<'a>(&mut self, from: &'a [String]) -> &'a str {
        &from[self.below(from.len())]
    }
}

#[sqlx::test(migrations = false)]
async fn after_random_changes_the_stored_board_is_the_replayed_one(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let run = id_of(&desk.run).to_owned();
    let pool = options.connect_with(database).await.unwrap();
    let mut dice = Dice(7);
    let mut problems = vec![new_id()];
    let mut cards = vec![new_id(), new_id()];
    let start = json!([
        problem(&problems[0]),
        card(&cards[0], &problems[0], hypothesis(&run)),
        card(&cards[1], &problems[0], hypothesis(&run)),
    ]);
    change(&mut desk.editor, &desk.campaign, start).await;
    let (mut done, mut refused) = (0, 0);
    for step in 0..150 {
        let (one, other) = (dice.pick(&cards).to_owned(), dice.pick(&cards).to_owned());
        let home = dice.pick(&problems).to_owned();
        let item = json!({ "type": "node", "id": one });
        let op = match dice.below(11) {
            0 => {
                problems.push(new_id());
                problem(problems.last().unwrap())
            }
            1 | 2 | 8 => {
                cards.push(new_id());
                card(cards.last().unwrap(), &home, hypothesis(&run))
            }
            3 => json!({
                "type": "move_node", "id": one,
                "home": { "problem": home, "place": { "x": step, "y": -4 } },
            }),
            4 => json!({
                "type": "add_link", "id": new_id(), "from": one, "to": other, "level": "internal",
                "content": {
                    "kind": "causes", "rationale": "Because \"é\u{0}\" 🧵",
                    "rationale_by": { "type": "person" }, "side_by": { "type": "person" },
                },
            }),
            5 => json!({ "type": "set_hypothesis", "id": one, "verdict": { "type": "confirmed" } }),
            6 => json!({ "type": "publish", "item": item }),
            7 => json!({ "type": "remove_node", "id": one }),
            _ => retitle(&one, &format!("Title {step}")),
        };
        // Both of them, or neither.
        let verify = json!({ "type": "verify", "item": item });
        let ops = json!([retitle(&other, &format!("Before {step}")), verify, op]);
        let body = json!({ "batch": new_id(), "ops": ops });
        match send(&mut desk.editor, &desk.campaign, body).await.status {
            200 => {
                done += 1;
                if op["type"] == "remove_node" {
                    cards.retain(|card| *card != one);
                }
            }
            422 => refused += 1,
            other => panic!("{other}"),
        }
        let (stored, replayed) = both(&pool, &desk.campaign).await;
        assert_eq!(stored, replayed);
        assert!(!stored.nodes().is_empty());
    }
    assert!(done > 50 && refused > 5, "{done} {refused}");

    // One that an older version wrote is made again from the records.
    sqlx::query("UPDATE boards SET format = 1, board = '{}'")
        .execute(&pool)
        .await
        .unwrap();
    let last = vec![problem(&new_id())];
    change(&mut desk.editor, &desk.campaign, json!(last)).await;
    let (stored, replayed) = both(&pool, &desk.campaign).await;
    assert_eq!(stored, replayed);
}

#[sqlx::test(migrations = false)]
async fn changes_at_once_on_two_servers_get_their_own_positions(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let desk = Desk::new(&database).await;
    let second = desk.server.start_another(&database).await;
    let mut tasks = JoinSet::new();
    for number in 0..20 {
        let mut client = desk.editor.clone();
        if number % 2 == 1 {
            client.server = second.address;
        }
        let campaign = desk.campaign.clone();
        tasks.spawn(
            async move { change(&mut client, &campaign, json!([problem(&new_id())])).await },
        );
    }
    let mut positions = tasks.join_all().await;
    positions.sort_unstable();
    assert_eq!(positions, (1..=20).collect::<Vec<u64>>());
}

#[sqlx::test(migrations = false)]
async fn the_same_batch_is_done_once(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let ops = json!([problem(&new_id()), problem(&new_id())]);
    let body = json!({ "batch": new_id(), "ops": ops });
    let first = send(&mut desk.editor, &desk.campaign, body.clone()).await;
    assert_eq!(first.json(), json!({ "seq": 2 }));
    let next = json!([problem(&new_id())]);
    assert_eq!(change(&mut desk.editor, &desk.campaign, next).await, 3);
    let again = send(&mut desk.editor, &desk.campaign, body).await;
    assert_eq!((again.status, again.json()), (200, json!({ "seq": 2 })));
}

#[sqlx::test(migrations = false)]
async fn what_isnt_allowed_stores_nothing(options: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let run = id_of(&desk.run).to_owned();
    // The same person's, but in another campaign.
    let campaigns = {
        let project = desk.editor.get("/api/projects").await.json()[0]["id"].clone();
        format!("/api/projects/{}/campaigns", project.as_str().unwrap())
    };
    let name = json!({ "name": "Another" });
    let reply = desk.editor.send("POST", &campaigns, Some(name)).await;
    let other = reply.json()["id"].as_str().unwrap().to_owned();
    let about = json!({ "name": null, "kind": null });
    let runs = format!("/api/campaigns/{other}/runs");
    let reply = desk.editor.send("POST", &runs, Some(about)).await;
    let other_run = reply.json()["id"].as_str().unwrap().to_owned();

    let about = json!({ "name": "a.jtl", "size": 9, "injector": null, "settings": as_it_comes() });
    let files = format!("/api/runs/{other_run}/files");
    let reply = desk.editor.send("POST", &files, Some(about)).await;
    let other_file = reply.json()["id"].as_str().unwrap().to_owned();
    let own_file = desk.announce("b.jtl", 9).await["id"].clone();

    let home = new_id();
    let elsewhere = card(&new_id(), &home, hypothesis(&other_run));
    let suggested = |op: Value| {
        json!({
            "type": "propose", "id": new_id(), "base_seq": 0, "ops": [op],
            "reason": "", "publish_case": null,
        })
    };
    let file = |id: &str| {
        json!({
            "type": "add_node", "id": new_id(), "home": null, "level": null,
            "content": { "title": "A file", "body": "", "by_person": [], "kind": {
                "type": "evidence", "run": null, "time": null, "strokes": [],
                "content": { "type": "file", "file": id }, "body_by": { "type": "open" },
            } },
        })
    };
    let element = json!({
        "type": "symptom", "run": run, "time": null, "measured": null,
        "consequences": [{ "element": new_id(), "failed_samples": 1, "via": [] }],
    });
    for (last, code) in [
        (suggested(elsewhere.clone()), "item_not_found"),
        (elsewhere, "item_not_found"),
        (suggested(file(&other_file)), "item_not_found"),
        (file(&other_file), "item_not_found"),
        (file(&new_id()), "item_not_found"),
        (card(&new_id(), &home, element), "change_not_allowed"),
        (
            json!({ "type": "restore", "parts": [] }),
            "change_not_allowed",
        ),
        (retitle(&new_id(), "a"), "item_not_found"),
        (problem(&home), "id_in_use"),
    ] {
        let body = json!({ "batch": new_id(), "ops": [problem(&home), last] });
        let reply = send(&mut desk.editor, &desk.campaign, body).await;
        assert_eq!((reply.status, reply.error()), (422, code.to_owned()));
    }
    let nonsense = json!({ "batch": new_id(), "ops": [{ "type": "nothing" }] });
    assert_eq!(
        send(&mut desk.editor, &desk.campaign, nonsense)
            .await
            .status,
        400
    );

    let good = json!({ "batch": new_id(), "ops": [problem(&home)] });
    let mut stranger = desk.server.person("stranger").await;
    let reply = send(&mut stranger, &desk.campaign, good.clone()).await;
    assert_eq!((reply.status, reply.error()), (404, "not_found".to_owned()));
    let operator = &desk.server.operator;
    operator
        .add_user("viewer@example.com", PASSWORD)
        .await
        .unwrap();
    let role = operator.set_role("viewer@example.com", "editor's workspace", Role::View);
    role.await.unwrap();
    let mut viewer = desk.server.client();
    viewer.log_in("viewer@example.com", PASSWORD).await;
    let reply = send(&mut viewer, &desk.campaign, good.clone()).await;
    assert_eq!((reply.status, reply.error()), (403, "forbidden".to_owned()));

    let pool = options.connect_with(database).await.unwrap();
    let stored = "SELECT (SELECT count(*) FROM boards) + (SELECT count(*) FROM board_records)";
    let stored: i64 = sqlx::query_scalar(stored).fetch_one(&pool).await.unwrap();
    assert_eq!(stored, 0);
    let reply = send(&mut desk.editor, &desk.campaign, good).await;
    assert_eq!(reply.json(), json!({ "seq": 1 }));
    let own = json!([
        file(own_file.as_str().unwrap()),
        card(&new_id(), &home, hypothesis(&run))
    ]);
    assert_eq!(change(&mut desk.editor, &desk.campaign, own).await, 3);
}

#[sqlx::test(migrations = false)]
async fn a_long_text_fits_in_a_change(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let (home, id) = (new_id(), new_id());
    let note = json!({ "type": "note" });
    let ops = json!([problem(&home), card(&id, &home, note)]);
    change(&mut desk.editor, &desk.campaign, ops).await;
    let edited = |body: String| {
        let op = json!({ "type": "edit_node", "id": id, "title": null, "body": body });
        json!({ "batch": new_id(), "ops": [op] })
    };
    let mut edit = async |body: String| send(&mut desk.editor, &desk.campaign, edited(body)).await;
    assert_eq!(edit("é".repeat(20_000)).await.status, 200);
    let reply = edit("é".repeat(20_001)).await;
    assert_eq!(
        (reply.status, reply.error()),
        (422, "text_too_long".to_owned())
    );
    // One byte more than the server reads. With more left, it would hang up on what is still sent.
    let around = edited(String::new()).to_string().len();
    let too_big = "x".repeat(256 * 1024 + 1 - around);
    assert_eq!(edit(too_big).await.status, 400);
}

/// A counter as it is now, by the words on it. No other test here moves these two.
fn counted(
    exporter: &InMemoryMetricExporter,
    provider: &SdkMeterProvider,
    name: &str,
) -> BTreeMap<String, i64> {
    exporter.reset();
    provider.force_flush().unwrap();
    let mut found = BTreeMap::new();
    let mut add = |words: Vec<String>, value: i64| {
        let mut words = words;
        words.sort_unstable();
        found.insert(words.join(" "), value);
    };
    for resource in exporter.get_finished_metrics().unwrap() {
        let scopes = resource.scope_metrics();
        for metric in scopes.flat_map(|scope| scope.metrics()) {
            if metric.name() != name {
                continue;
            }
            match metric.data() {
                AggregatedMetrics::U64(MetricData::Sum(sum)) => {
                    for point in sum.data_points() {
                        let words = point.attributes().map(|pair| pair.value.to_string());
                        add(words.collect(), point.value().try_into().unwrap());
                    }
                }
                AggregatedMetrics::I64(MetricData::Sum(sum)) => {
                    for point in sum.data_points() {
                        let words = point.attributes().map(|pair| pair.value.to_string());
                        add(words.collect(), point.value());
                    }
                }
                other => panic!("{other:?}"),
            }
        }
    }
    found
}

#[sqlx::test(migrations = false)]
async fn decisions_and_open_pages_are_counted(_: PgPoolOptions, database: PgConnectOptions) {
    let exporter = InMemoryMetricExporter::default();
    let reader = PeriodicReader::builder(exporter.clone()).build();
    let provider = SdkMeterProvider::builder().with_reader(reader).build();
    global::set_meter_provider(provider.clone());

    let mut desk = Desk::new(&database).await;
    let (yes, no) = (new_id(), new_id());
    let suggest = |id: &str| {
        json!({
            "type": "propose", "id": id, "base_seq": 0, "ops": [problem(&new_id())],
            "reason": "It is another one", "publish_case": null,
        })
    };
    let ops = json!([suggest(&yes), suggest(&no)]);
    change(&mut desk.editor, &desk.campaign, ops).await;
    let decided = || counted(&exporter, &provider, "redthread.board.suggestions");
    assert_eq!(decided(), BTreeMap::new());

    let body = json!({ "batch": new_id(), "accept": [yes] });
    for _ in 0..2 {
        let reply = send(&mut desk.editor, &desk.campaign, body.clone()).await;
        assert_eq!(reply.json(), json!({ "seq": 4 }));
    }
    let deny = json!([{ "type": "decide_proposal", "id": no, "accepted": false }]);
    change(&mut desk.editor, &desk.campaign, deny).await;
    let counts = [("accepted person", 1), ("denied person", 1)];
    let counts = counts.map(|(name, count)| (name.to_owned(), count));
    assert_eq!(decided(), BTreeMap::from(counts));

    let open = || counted(&exporter, &provider, "redthread.board.pages")[""];
    let path = format!("{}/board", desk.campaign);
    let mut first = desk.editor.follow(&path).await;
    let mut second = desk.editor.follow(&path).await;
    first.soon().await;
    second.soon().await;
    assert_eq!(open(), 2);
    drop(first);
    // By then the server has noticed.
    change(
        &mut desk.editor,
        &desk.campaign,
        json!([problem(&new_id())]),
    )
    .await;
    second.soon().await;
    for _ in 0..50 {
        if open() == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{} pages are open", open());
}
