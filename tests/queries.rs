//! Questions in SQL about a run, from an agent and from the evidence on a board.

use std::fmt::Write;
use std::time::Duration;

use redthread_core::{Action, Actor, Batch, BatchId, CampaignId, Role, Timestamp, UserId, change};
use redthread_tests::desk::Desk;
use redthread_tests::{Client, Reply};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::time::{Instant, sleep, timeout};
use uuid::Uuid;

/// Noon on some day.
const START: i64 = 1_772_539_200_000;
const SECOND: i64 = 1000;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// A request each second for a minute: two of `Pay` with 200 ms, then one of `Login` with 100 ms.
/// The last `Pay` fails.
fn results() -> String {
    let mut jtl =
        "timeStamp,elapsed,label,responseCode,responseMessage,threadName,success\n".to_owned();
    for second in 0..60 {
        let (label, elapsed) = if second % 3 == 2 {
            ("Login", 100)
        } else {
            ("Pay", 200)
        };
        let end = if second == 58 {
            "500,Pool exhausted,User 1,false"
        } else {
            "200,OK,User 1,true"
        };
        writeln!(jtl, "{},{elapsed},{label},{end}", START + second * SECOND).unwrap();
    }
    jtl
}

struct Asked {
    desk: Desk,
    run: String,
    /// The JTL.
    file: String,
    hypothesis: String,
}

fn last(path: &str) -> String {
    path.rsplit('/').next().unwrap().to_owned()
}

impl Asked {
    async fn new(database: &PgConnectOptions) -> Self {
        let mut desk = Desk::new(database).await;
        let file = desk.upload("results.jtl", results().as_bytes()).await;
        desk.server.work().await;
        let (run, home, hypothesis) = (last(&desk.run), new_id(), new_id());
        let ops = json!([
            { "type": "add_problem", "id": home, "name": "Slow checkout", "place": null },
            {
                "type": "add_node", "id": hypothesis,
                "home": { "problem": home, "place": null }, "level": "internal",
                "content": {
                    "title": "The pool is too small", "body": "", "by_person": [],
                    "kind": {
                        "type": "hypothesis", "runs": [run], "status": { "type": "open" },
                        "would_settle": "", "left_out": null,
                    },
                },
            },
        ]);
        let path = format!("{}/board/changes", desk.campaign);
        let body = json!({ "batch": new_id(), "ops": ops });
        let reply = desk.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        Self {
            desk,
            run,
            file: last(&file),
            hypothesis,
        }
    }

    async fn agent(&mut self) -> Client {
        let (_, token) = self.desk.editor.create_token("Laptop", false).await;
        Client::agent(self.desk.server.address, &token)
    }

    /// Suggested by an agent, and accepted. Gives the ID of the evidence.
    async fn evidence(&mut self, kind: &str, source: Value) -> String {
        let me = self.desk.editor.get("/api/me").await.json();
        let user: UserId = serde_json::from_value(me["id"].clone()).unwrap();
        let campaign = json!(last(&self.desk.campaign));
        let campaign: CampaignId = serde_json::from_value(campaign).unwrap();
        let open = self.desk.server.store.open_board(campaign).await.unwrap();
        let open = open.unwrap();
        let batch = Batch {
            id: BatchId(Uuid::new_v4().as_u128()),
            campaign,
            actor: Actor::Agent {
                name: "assistant".to_owned(),
                model: None,
                on_behalf_of: user,
            },
            at: Timestamp::from_millis(jiff::Timestamp::now().as_millisecond()),
        };
        let (id, proposal, by) = (new_id(), new_id(), json!({ "type": "open" }));
        let window = json!({ "start": START, "end": START + 60 * SECOND });
        let ops = json!([{
            "type": "propose", "id": proposal, "base_seq": open.board.seq(),
            "reason": "It says so.", "publish_case": null,
            "ops": [
                {
                    "type": "add_node", "id": id, "home": null, "level": null,
                    "content": {
                        "title": kind, "body": "", "by_person": [],
                        "kind": {
                            "type": "evidence", "run": self.run, "strokes": [], "body_by": by,
                            "time": { "window": window, "source": "data" },
                            "content": { "type": "drawing", "kind": kind, "source": source },
                        },
                    },
                },
                {
                    "type": "add_link", "id": new_id(), "from": id, "to": self.hypothesis,
                    "level": "internal",
                    "content": {
                        "kind": "supports", "rationale": "", "rationale_by": by, "side_by": by,
                    },
                },
            ],
        }]);
        let ops = serde_json::from_value(ops).unwrap();
        let (board, records) = change(&open.board, &batch, Action::Do(ops)).unwrap();
        open.save(&board, &records).await.unwrap();
        let path = format!("{}/board/changes", self.desk.campaign);
        let body = json!({ "batch": new_id(), "accept": [proposal] });
        let reply = self.desk.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        id
    }

    fn reading(&self, card: &str) -> String {
        format!("{}/board/cards/{card}/reading", self.desk.campaign)
    }

    async fn read(&mut self, card: &str) -> Reply {
        let path = self.reading(card);
        self.desk.editor.get(&path).await
    }

    async fn drawn(&mut self, kind: &str, source: Value) -> Value {
        let card = self.evidence(kind, source).await;
        let reply = self.read(&card).await;
        assert_eq!(reply.status, 200, "{kind}: {}", reply.body);
        let reading = reply.json();
        assert_eq!(reading["type"], "drawing", "{reading}");
        assert_eq!(reading["drawing"]["kind"], kind);
        reading["drawing"].clone()
    }
}

fn query(sql: &str) -> Value {
    json!({ "type": "query", "sql": sql })
}

#[sqlx::test(migrations = false)]
async fn an_agent_only_reads_the_run_it_names(_: PgPoolOptions, database: PgConnectOptions) {
    let mut asked = Asked::new(&database).await;
    let mut agent = asked.agent().await;
    let run = asked.run.clone();
    let ask =
        |sql: &str| json!({ "run": run, "sql": sql, "from": START, "to": START + 9 * SECOND });

    let sql = "SELECT label, count(*) AS samples, max(elapsed) AS longest, min(start) AS first \
               FROM rows GROUP BY label ORDER BY label";
    let answer = agent.tool("query_run", ask(sql)).await.unwrap();
    let login = json!(["Login", 3, 100, START + 2 * SECOND]);
    let pay = json!(["Pay", 7, 200, START]);
    assert_eq!(answer["rows"], json!([login, pay]));
    assert_eq!(
        answer["columns"],
        json!(["label", "samples", "longest", "first"])
    );
    assert_eq!(answer["cut"], Value::Null);
    let all = json!({ "run": run, "sql": "SELECT sum(samples) FROM counts" });
    let answer = agent.tool("query_run", all).await.unwrap();
    assert_eq!(answer["rows"], json!([[60]]));

    // The one function for lists that the tool names.
    let lists = "SELECT count(*) FROM (SELECT unnest(dependencies) AS one FROM needs)";
    agent.tool("query_run", ask(lists)).await.unwrap();

    // The other run has results too, and nothing of this one names it.
    asked.desk.next_run().await;
    let other = last(&asked.desk.run);
    asked.desk.upload("other.jtl", results().as_bytes()).await;
    asked.desk.server.work().await;
    for (sql, why) in [
        ("DELETE FROM counts".to_owned(), "only reads"),
        ("COPY counts TO '/tmp/counts.csv'".to_owned(), "only reads"),
        ("SELECT * FROM '/etc/hosts'".to_owned(), "There is no table"),
        (format!("SELECT * FROM \"{other}\""), "There is no table"),
        (
            format!("SELECT * FROM \"{other}\".rows"),
            "There is no table",
        ),
        (
            "SELECT * FROM generate_series(1, 9)".to_owned(),
            "There is no table",
        ),
    ] {
        let refused = agent.tool("query_run", ask(&sql)).await.unwrap_err();
        assert!(refused.contains(why), "{sql}: {refused}");
    }
    let without = json!({ "run": run, "sql": "SELECT * FROM rows" });
    let refused = agent.tool("query_run", without).await.unwrap_err();
    assert!(refused.contains("time window"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn evidence_shows_what_it_points_at(_: PgPoolOptions, database: PgConnectOptions) {
    let mut asked = Asked::new(&database).await;

    let sql = "SELECT date_bin(INTERVAL '30 seconds', start) AS at, avg(elapsed) AS value, \
               150 AS limit, 'ms' AS unit FROM rows GROUP BY 1";
    let curve = asked.drawn("curve", query(sql)).await;
    let mean = 500.0 / 3.0;
    let points = curve["points"].as_array().unwrap();
    assert_eq!(points.len(), 2);
    for (point, at) in points.iter().zip([START, START + 30 * SECOND]) {
        assert_eq!(point[0], at);
        assert!((point[1].as_f64().unwrap() - mean).abs() < 1e-9, "{point}");
    }
    assert_eq!(
        (&curve["limit"], &curve["unit"]),
        (&json!(150.0), &json!("ms"))
    );

    let sql = "SELECT label AS name, count(*) AS value, count(*) > 30 AS red FROM rows \
               GROUP BY label ORDER BY value DESC";
    let bars = asked.drawn("bars", query(sql)).await;
    let bar =
        |name: &str, value: f64, red: bool| json!({ "name": name, "value": value, "red": red });
    assert_eq!(
        bars["bars"],
        json!([bar("Pay", 40.0, true), bar("Login", 20.0, false)])
    );

    let sql = "SELECT label AS name, date_bin(INTERVAL '30 seconds', start) AS across, \
               count(*) AS value FROM rows GROUP BY 1, 2 ORDER BY 1";
    let heat = asked.drawn("heat", query(sql)).await;
    let columns = ["2026-03-03T12:00:00Z", "2026-03-03T12:00:30Z"];
    assert_eq!(heat["columns"], json!(columns));
    let row = |name: &str, share: f64| json!({ "name": name, "shares": [share, share] });
    assert_eq!(heat["rows"], json!([row("Login", 0.5), row("Pay", 1.0)]));

    let sql = "SELECT 'Failed' AS name, count(*) FILTER (WHERE NOT success) AS value, \
               true AS red FROM rows";
    let values = asked.drawn("values", query(sql)).await;
    assert_eq!(
        values["rows"],
        json!([{ "name": "Failed", "value": "1", "red": true }])
    );

    // The header is line 1.
    let lines = json!({
        "type": "file", "file": asked.file, "lines": [{ "first": 59, "last": 60 }],
        "columns": [], "window": null, "highlight": [{ "first": 60, "last": 60 }],
    });
    let log = asked.drawn("log", lines.clone()).await;
    let line = |at: &str, words: &str, red: bool| json!({ "at": at, "words": words, "red": red });
    let shown = [
        line("2026-03-03T12:00:57Z", "Pay 200 OK", false),
        line("2026-03-03T12:00:58Z", "Pay 500 Pool exhausted", true),
    ];
    assert_eq!(log["lines"], json!(shown));

    // Lines that aren't in the file, and a file of another run.
    let mut beyond = lines.clone();
    beyond["lines"] = json!([{ "first": 60, "last": 600 }]);
    let card = asked.evidence("log", beyond).await;
    assert_eq!(asked.read(&card).await.json(), json!({ "type": "missing" }));
    asked.desk.next_run().await;
    asked.run = last(&asked.desk.run);
    let card = asked.evidence("log", lines).await;
    assert_eq!(asked.read(&card).await.json(), json!({ "type": "missing" }));
}

#[sqlx::test(migrations = false)]
async fn a_wrong_query_says_so_and_only_to_the_team(_: PgPoolOptions, database: PgConnectOptions) {
    let mut asked = Asked::new(&database).await;
    for (sql, code) in [
        ("SELECT secret FROM rows", "query_refused"),
        ("DROP TABLE rows", "query_refused"),
        (
            "SELECT label AS name, elapsed AS value FROM rows",
            "no_drawing",
        ),
        (
            "SELECT start AS moment, elapsed AS value FROM rows",
            "no_drawing",
        ),
    ] {
        let kind = if sql.contains("name") {
            "bars"
        } else {
            "curve"
        };
        let card = asked.evidence(kind, query(sql)).await;
        let reply = asked.read(&card).await;
        assert_eq!(
            (reply.status, reply.error()),
            (422, code.to_owned()),
            "{sql}"
        );
        assert!(!reply.body.contains("secret"), "{}", reply.body);
    }
    let card = asked
        .evidence("bars", query("SELECT 1 AS value, 'a' AS name"))
        .await;
    let mut client = asked.desk.member("client", Role::View).await;
    let hidden = client.get(&asked.reading(&card)).await;
    let unknown = client.get(&asked.reading(&new_id())).await;
    assert_eq!(hidden.status, 404);
    assert_eq!(hidden.body, unknown.body);
}

/// Each comparison of a cross join like this takes far longer than the 30 s.
const ENDLESS: &str = "SELECT count(*) AS value, 'All' AS name FROM rows a, rows b, rows c, \
                       rows d, rows e, rows f, rows g WHERE a.elapsed + b.elapsed + c.elapsed + \
                       d.elapsed + e.elapsed + f.elapsed + g.elapsed < 0";

#[sqlx::test(migrations = false)]
async fn slow_queries_end_and_the_server_answers(_: PgPoolOptions, database: PgConnectOptions) {
    let mut asked = Asked::new(&database).await;
    let card = asked.evidence("bars", query(ENDLESS)).await;
    let slow = json!({
        "run": asked.run, "sql": ENDLESS, "from": START, "to": START + 60 * SECOND,
    });
    let quick = json!({ "run": asked.run, "sql": "SELECT sum(samples) FROM counts" });
    let (mut one, mut other) = (asked.agent().await, asked.agent().await);
    let mut watching = Client::new(asked.desk.server.address);
    let begun = Instant::now();
    let (from_agent, from_card, third) =
        tokio::join!(one.tool("query_run", slow), asked.read(&card), async {
            // Both places are taken, and everything else goes on.
            sleep(Duration::from_secs(2)).await;
            let answer = timeout(Duration::from_secs(5), watching.get("/healthz")).await;
            assert_eq!(answer.expect("the server answers").status, 200);
            other.tool("query_run", quick.clone()).await
        },);
    let took = begun.elapsed();
    let why = from_agent.unwrap_err();
    assert!(why.contains("longer than 30 s"), "{why}");
    let of_card = (from_card.status, from_card.error());
    assert_eq!(of_card, (422, "query_too_slow".to_owned()));
    let why = third.unwrap_err();
    assert!(why.contains("Try again"), "{why}");
    assert!(took < Duration::from_secs(40), "{took:?}");

    let answer = other.tool("query_run", quick).await.unwrap();
    assert_eq!(answer["rows"], json!([[60]]));
}
