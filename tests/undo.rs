//! Undo and redo on the board of a campaign, and two people who work on it at once.

use std::collections::BTreeSet;
use std::time::Duration;

use redthread_core::{Board, Role, UserId, Viewer, apply, read_record, visible_to};
use redthread_tests::desk::Desk;
use redthread_tests::{Client, Events, PASSWORD, Reply, TestServer};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

async fn send(client: &mut Client, campaign: &str, what: &str, body: Value) -> Reply {
    let path = format!("{campaign}/board/{what}");
    client.send("POST", &path, Some(body)).await
}

async fn change(client: &mut Client, campaign: &str, ops: Value) -> u64 {
    let body = json!({ "batch": new_id(), "ops": ops });
    let reply = send(client, campaign, "changes", body).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()["seq"].as_u64().unwrap()
}

/// Undo or redo, with a batch of its own.
async fn step(client: &mut Client, campaign: &str, what: &str) -> Reply {
    send(client, campaign, what, json!({ "batch": new_id() })).await
}

fn problem(id: &str) -> Value {
    json!({ "type": "add_problem", "id": id, "name": "Slow checkout", "place": null })
}

fn card(id: &str, problem: &str, run: &str) -> Value {
    json!({
        "type": "add_node", "id": id, "home": { "problem": problem, "place": null },
        "level": "internal",
        "content": { "title": "A card", "body": "", "by_person": [], "kind": {
            "type": "hypothesis", "runs": [run], "status": { "type": "open" },
            "would_settle": "", "left_out": null,
        } },
    })
}

fn retitle(id: &str, title: &str) -> Value {
    json!({ "type": "edit_node", "id": id, "title": title, "body": null })
}

fn causes(id: &str, from: &str, to: &str) -> Value {
    json!({
        "type": "add_link", "id": id, "from": from, "to": to, "level": "internal",
        "content": {
            "kind": "causes", "rationale": "", "rationale_by": { "type": "person" },
            "side_by": { "type": "person" },
        },
    })
}

fn level(card: &str, level: &str) -> Value {
    json!({ "type": "set_level", "item": { "type": "node", "id": card }, "level": level })
}

/// A board with one problem and two cards that Ben made, and both people.
struct Two {
    desk: Desk,
    ben: Client,
    ana_id: String,
    ben_id: String,
    problem: String,
    cards: [String; 2],
    run: String,
}

impl Two {
    async fn new(database: &PgConnectOptions) -> Self {
        let desk = Desk::new(database).await;
        let operator = &desk.server.operator;
        operator
            .add_user("ben@example.com", PASSWORD)
            .await
            .unwrap();
        let role = operator.set_role("ben@example.com", "editor's workspace", Role::Edit);
        role.await.unwrap();
        let mut ben = desk.server.client();
        ben.log_in("ben@example.com", PASSWORD).await;
        let run = desk.run.rsplit('/').next().unwrap().to_owned();
        let (problem_id, cards) = (new_id(), [new_id(), new_id()]);
        let start = json!([
            problem(&problem_id),
            card(&cards[0], &problem_id, &run),
            card(&cards[1], &problem_id, &run),
        ]);
        change(&mut ben, &desk.campaign, start).await;
        let mut ana = desk.editor.clone();
        let ana_id = ana.get("/api/me").await.json()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let ben_id = ben.get("/api/me").await.json()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        Self {
            desk,
            ben,
            ana_id,
            ben_id,
            problem: problem_id,
            cards,
            run,
        }
    }

    async fn ana_does(&mut self, ops: Value) {
        change(&mut self.desk.editor, &self.desk.campaign, ops).await;
    }

    async fn ben_does(&mut self, ops: Value) {
        change(&mut self.ben, &self.desk.campaign, ops).await;
    }

    async fn ana_steps(&mut self, what: &str) -> Reply {
        step(&mut self.desk.editor, &self.desk.campaign, what).await
    }

    /// What Ana hears when she can't take back her newest change.
    async fn refused(&mut self) -> Value {
        let reply = self.ana_steps("undo").await;
        assert_eq!(reply.status, 422, "{}", reply.body);
        reply.json()
    }

    fn by_ben(&self) -> Value {
        json!({ "type": "person", "user": self.ben_id })
    }
}

#[sqlx::test(migrations = false)]
async fn a_step_answers_with_what_is_different(_: PgPoolOptions, database: PgConnectOptions) {
    let mut two = Two::new(&database).await;
    let campaign = two.desk.campaign.clone();
    let mine = two.cards[0].clone();
    two.ana_does(json!([retitle(&mine, "Mine")])).await;
    // Someone else's change to another card isn't in the way.
    let other = two.cards[1].clone();
    two.ben_does(json!([retitle(&other, "Ben's")])).await;

    let body = json!({ "batch": new_id() });
    let undone = send(&mut two.desk.editor, &campaign, "undo", body.clone())
        .await
        .json();
    assert_eq!(undone["seq"], 6);
    let nodes = undone["changes"]["nodes"].as_object().unwrap();
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[&mine]["content"]["title"], "A card");
    // A second try after a lost answer.
    let again = send(&mut two.desk.editor, &campaign, "undo", body)
        .await
        .json();
    assert_eq!(
        (&again["seq"], &again["changes"]["nodes"]),
        (&json!(6), &json!({}))
    );
    assert_eq!(two.refused().await, json!({ "error": "nothing_to_undo" }));

    let redone = two.ana_steps("redo").await.json();
    assert_eq!(
        redone["changes"]["nodes"][&mine]["content"]["title"],
        "Mine"
    );
    let reply = two.ana_steps("redo").await;
    assert_eq!(
        (reply.status, reply.error()),
        (422, "nothing_to_undo".to_owned())
    );
}

#[sqlx::test(migrations = false)]
async fn what_stops_an_undo_is_named(_: PgPoolOptions, database: PgConnectOptions) {
    let mut two = Two::new(&database).await;
    assert_eq!(two.refused().await, json!({ "error": "nothing_to_undo" }));

    // Changed since.
    let shared = two.cards[0].clone();
    two.ana_does(json!([retitle(&shared, "Mine")])).await;
    two.ben_does(json!([retitle(&shared, "Ben's")])).await;
    let mut refusal = two.refused().await;
    let at = refusal["in_the_way"]["at"].take();
    assert!(at.as_i64().unwrap() > 1_700_000_000_000);
    let blocked = json!({ "kind": "node", "id": shared, "by": two.by_ben(), "at": null });
    assert_eq!(
        refusal,
        json!({ "error": "changed_since", "in_the_way": blocked })
    );

    // Built on.
    let (added, link) = (new_id(), new_id());
    let ops = json!([card(&added, &two.problem, &two.run)]);
    two.ana_does(ops).await;
    two.ben_does(json!([causes(&link, &shared, &added)])).await;
    let blocked = json!({ "kind": "link", "id": link, "by": two.by_ben(), "at": null });
    let expected = json!({ "error": "needed_by", "in_the_way": blocked });
    assert_eq!(two.refused().await, expected);

    // Public.
    let shown = new_id();
    let mut symptom = card(&shown, &two.problem, &two.run);
    symptom["content"]["kind"] = json!({
        "type": "symptom", "run": two.run, "time": null, "measured": null, "consequences": [],
    });
    two.ana_does(json!([symptom])).await;
    let item = json!({ "type": "node", "id": shown });
    let show = json!([{ "type": "verify", "item": item }, { "type": "publish", "item": item }]);
    two.ana_does(show).await;
    // Her check is a step of its own.
    assert_eq!(two.ana_steps("undo").await.status, 200);
    let blocked = json!({ "kind": "node", "id": shown, "by": null, "at": null });
    let expected = json!({ "error": "public_now", "in_the_way": blocked });
    assert_eq!(two.refused().await, expected);
}

#[sqlx::test(migrations = false)]
async fn something_hidden_in_the_way_names_nobody(_: PgPoolOptions, database: PgConnectOptions) {
    let mut two = Two::new(&database).await;
    let shared = two.cards[0].clone();
    two.ana_does(json!([retitle(&shared, "Mine")])).await;
    two.ben_does(json!([
        level(&shared, "private"),
        retitle(&shared, "Ben's")
    ]))
    .await;
    assert_eq!(two.refused().await, json!({ "error": "hidden_in_the_way" }));
}

#[sqlx::test(migrations = false)]
async fn an_undo_that_breaks_a_rule_says_which(_: PgPoolOptions, database: PgConnectOptions) {
    let mut two = Two::new(&database).await;
    let [one, other] = two.cards.clone();
    let link = new_id();
    two.ana_does(json!([causes(&link, &one, &other)])).await;
    two.ana_does(json!([{ "type": "remove_link", "id": link }]))
        .await;
    two.ben_does(json!([causes(&new_id(), &other, &one)])).await;
    assert_eq!(two.refused().await, json!({ "error": "circle" }));
}

/// A page, as the browser keeps it.
struct Page {
    events: Events,
    board: Value,
    seq: u64,
}

impl Page {
    async fn open(client: &Client, campaign: &str) -> Self {
        let mut page = Self {
            events: client.follow(&format!("{campaign}/board")).await,
            board: Value::Null,
            seq: 0,
        };
        page.take().await;
        page
    }

    async fn take(&mut self) {
        let limit = Duration::from_secs(20);
        let next = tokio::time::timeout(limit, self.events.next()).await;
        let (name, event) = next.expect("nothing came").expect("it ended");
        if name == "board" {
            self.board = event["board"].clone();
            self.seq = self.board["seq"].as_u64().unwrap();
            return;
        }
        self.seq = event["seq"].as_u64().unwrap();
        self.board["seq"] = json!(self.seq);
        for (kind, items) in event["changes"].as_object().unwrap() {
            let board = self.board[kind].as_object_mut().unwrap();
            for (id, item) in items.as_object().unwrap() {
                if item.is_null() {
                    board.remove(id);
                } else {
                    board.insert(id.clone(), item.clone());
                }
            }
        }
    }
}

#[derive(Default)]
struct Worked {
    batches: Vec<String>,
    redone: usize,
    refused: BTreeSet<String>,
}

/// A hundred changes and undos of one person. The first card is for both, and each hides only their
/// own of the other two.
async fn work(mut client: Client, campaign: String, cards: [String; 3], seed: usize) -> Worked {
    let mut done = Worked::default();
    let mut left = 0;
    for number in 0..100 {
        let kind = [7, 0, 3, 4, 7, 0, 6, 7, 0, 1][number % 10];
        // In six rounds of ten something of their own, which nobody else can be in the way of.
        let kind = if number % 10 == 0 && number % 30 > 0 {
            4
        } else {
            kind
        };
        // Never back to before all this, or the cards would go.
        let kind = if kind < 3 && left == 0 { 4 } else { kind };
        let shared = &cards[[0, 0, 1, 0, 2][number % 5]];
        let batch = new_id();
        let (what, body) = match kind {
            0..=2 => ("undo", json!({ "batch": batch })),
            3 => ("redo", json!({ "batch": batch })),
            4 | 5 => {
                let ops = json!([problem(&new_id())]);
                ("changes", json!({ "batch": batch, "ops": ops }))
            }
            6 => {
                let hide = level(
                    &cards[1 + seed],
                    if number % 20 < 10 {
                        "private"
                    } else {
                        "internal"
                    },
                );
                ("changes", json!({ "batch": batch, "ops": [hide] }))
            }
            _ => {
                let ops = json!([retitle(shared, &format!("{seed}: {number}"))]);
                ("changes", json!({ "batch": batch, "ops": ops }))
            }
        };
        let reply = send(&mut client, &campaign, what, body.clone()).await;
        match reply.status {
            200 => {
                done.batches.push(batch);
                left = if what == "undo" { left - 1 } else { left + 1 };
                done.redone += usize::from(what == "redo");
                // Now and then the answer is lost.
                if number % 9 == 0 {
                    let again = send(&mut client, &campaign, what, body).await;
                    assert_eq!(again.json()["seq"], reply.json()["seq"]);
                }
            }
            422 => {
                done.refused.insert(reply.error());
            }
            other => panic!("{other}: {}", reply.body),
        }
    }
    done
}

/// The stored board, the one that the records give, and the batches in the records.
async fn stored(pool: &PgPool) -> (Board, Board, Vec<String>) {
    let board: String = sqlx::query_scalar("SELECT board::text FROM boards")
        .fetch_one(pool)
        .await
        .unwrap();
    let records = "SELECT batch_id::text, record::text FROM board_records ORDER BY seq";
    let records: Vec<(String, String)> = sqlx::query_as(records).fetch_all(pool).await.unwrap();
    let replayed = records.iter().fold(Board::default(), |board, (_, text)| {
        apply(&board, &read_record(text).unwrap()).unwrap()
    });
    let mut batches: Vec<_> = records.into_iter().map(|(batch, _)| batch).collect();
    batches.dedup();
    (serde_json::from_str(&board).unwrap(), replayed, batches)
}

#[sqlx::test(migrations = false)]
async fn two_people_and_two_hundred_changes(options: PgPoolOptions, database: PgConnectOptions) {
    let mut two = Two::new(&database).await;
    let campaign = two.desk.campaign.clone();
    // Each has a card of their own to hide.
    let anas = new_id();
    let ops = json!([card(&anas, &two.problem, &two.run)]);
    two.ana_does(ops).await;
    let cards = [two.cards[0].clone(), anas, two.cards[1].clone()];
    let second: TestServer = two.desk.server.start_another(&database).await;
    two.ben.server = second.address;
    let mut pages = [
        Page::open(&two.desk.editor, &campaign).await,
        Page::open(&two.ben, &campaign).await,
    ];
    let pool = options.connect_with(database).await.unwrap();
    let (_, _, before) = stored(&pool).await;

    let ana = tokio::spawn(work(
        two.desk.editor.clone(),
        campaign.clone(),
        cards.clone(),
        0,
    ));
    let ben = tokio::spawn(work(two.ben.clone(), campaign.clone(), cards, 1));
    let mut done = Vec::new();
    let mut refused = BTreeSet::new();
    for worked in [ana.await.unwrap(), ben.await.unwrap()] {
        assert!(worked.batches.len() > 50 && worked.redone > 5);
        done.extend(worked.batches);
        refused.extend(worked.refused);
    }
    // They were in each other's way.
    assert!(refused.contains("changed_since"), "{refused:?}");

    let (board, replayed, mut batches) = stored(&pool).await;
    assert_eq!(board, replayed);
    batches.drain(..before.len());
    assert_eq!(batches.len(), done.len());
    batches.sort_unstable();
    done.sort_unstable();
    assert_eq!(batches, done);

    // One more that both see, so that both hear of the last position.
    let last = change(&mut two.ben, &campaign, json!([problem(&new_id())])).await;
    let (board, _, _) = stored(&pool).await;
    assert_eq!(board.nodes().len(), 3);
    for (page, id) in pages.iter_mut().zip([&two.ana_id, &two.ben_id]) {
        while page.seq < last {
            page.take().await;
        }
        let user = UserId(id.parse::<Uuid>().unwrap().as_u128());
        let expected = visible_to(&board, Viewer::Team(user));
        assert_eq!(page.board, serde_json::to_value(expected).unwrap());
    }
}
