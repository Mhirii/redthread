//! Changes that arrive twice, at once, or while a page opens or a server stops. None is lost, and
//! none is done twice.

use std::time::Duration;

use redthread_core::{Board, apply, read_record};
use redthread_tests::desk::Desk;
use redthread_tests::{Client, Reply};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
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

/// Sends a change and hangs up after a while, without reading the answer.
async fn send_and_leave(client: Client, path: String, body: Value, after: Duration) {
    let body = body.to_string();
    let cookies: Vec<_> = client
        .cookies
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: test.localhost:4000\r\nOrigin: {}\r\nCookie: {}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        client.origin.unwrap(),
        cookies.join("; "),
        body.len(),
    );
    // A server that stops may not take it any more.
    if let Ok(mut stream) = TcpStream::connect(client.server).await {
        let _ = stream.write_all(request.as_bytes()).await;
        tokio::time::sleep(after).await;
    }
}

async fn records(pool: &PgPool) -> i64 {
    let count = "SELECT count(*) FROM board_records";
    sqlx::query_scalar(count).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_same_at_once_on_two_servers_is_done_once(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let second = desk.server.start_another(&database).await;
    let campaign = desk.campaign.clone();
    let (home, note, waiting) = (new_id(), new_id(), new_id());
    let suggestion = json!({
        "type": "propose", "id": waiting, "base_seq": 0, "ops": [problem(&new_id())],
        "reason": "", "publish_case": null,
    });
    let start = json!([
        problem(&home),
        card(&note, &home, json!({ "type": "note" })),
        suggestion
    ]);
    change(&mut desk.editor, &campaign, start).await;
    let (mut one, mut other) = (desk.editor.clone(), desk.editor.clone());
    other.server = second.address;

    for _ in 0..5 {
        let ops = json!([problem(&new_id()), problem(&new_id())]);
        let body = json!({ "batch": new_id(), "ops": ops });
        let (a, b) = tokio::join!(
            send(&mut one, &campaign, body.clone()),
            send(&mut other, &campaign, body)
        );
        assert_eq!((a.status, b.status), (200, 200), "{} {}", a.body, b.body);
        assert_eq!(a.body, b.body);
    }
    let messages = format!("{campaign}/board/cards/{note}/messages");
    let message = json!({ "id": new_id(), "body": "Why?" });
    let (a, b) = tokio::join!(
        one.send("POST", &messages, Some(message.clone())),
        other.send("POST", &messages, Some(message))
    );
    for reply in [a, b] {
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert_eq!(reply.json().as_array().unwrap().len(), 1);
    }
    let undo = format!("{campaign}/board/undo");
    for _ in 0..5 {
        let body = json!({ "batch": new_id() });
        let (a, b) = tokio::join!(
            one.send("POST", &undo, Some(body.clone())),
            other.send("POST", &undo, Some(body))
        );
        assert_eq!((a.status, b.status), (200, 200), "{} {}", a.body, b.body);
        let (a, b) = (a.json(), b.json());
        assert_eq!(a["seq"], b["seq"]);
        let gone = [&a, &b].map(|it| it["changes"]["problems"].as_object().unwrap().len());
        assert_eq!(gone.iter().sum::<usize>(), 2, "{gone:?}");
    }
    // Two people say yes, each with an ID of their own.
    let accept = |id: &str| json!({ "batch": new_id(), "accept": [id] });
    let (a, b) = tokio::join!(
        send(&mut one, &campaign, accept(&waiting)),
        send(&mut other, &campaign, accept(&waiting))
    );
    let refused = if a.status == 200 { &b } else { &a };
    assert_eq!(a.status.min(b.status), 200, "{} {}", a.body, b.body);
    assert_eq!(
        (refused.status, refused.error()),
        (422, "already_decided_proposal".to_owned())
    );

    let pool = options.connect_with(database).await.unwrap();
    let (stored, replayed) = both(&pool, &campaign).await;
    assert_eq!(stored, replayed);
    // The first one, and the one that was suggested.
    assert_eq!(stored.problems().len(), 2);
    assert_eq!(records(&pool).await, 3 + 5 * 2 + 5 + 2);
}

#[sqlx::test(migrations = false)]
async fn a_change_whose_answer_is_lost_is_done_once(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let desk = Desk::new(&database).await;
    let second = desk.server.start_another(&database).await;
    let pool = options.connect_with(database).await.unwrap();
    let path = format!("{}/board/changes", desk.campaign);
    let mut other = desk.editor.clone();
    other.server = second.address;
    let new = || json!({ "batch": new_id(), "ops": [problem(&new_id()), problem(&new_id())] });

    // Cut off anywhere between arriving and being answered.
    for step in 0..30 {
        let body = new();
        let after = Duration::from_micros(500 * step);
        send_and_leave(desk.editor.clone(), path.clone(), body.clone(), after).await;
        let again = send(&mut other, &desk.campaign, body.clone()).await;
        assert_eq!(again.status, 200, "{}", again.body);
        let twice = send(&mut other, &desk.campaign, body).await;
        assert_eq!((twice.status, &twice.body), (200, &again.body));
    }
    assert_eq!(records(&pool).await, 60);

    // And when the server stops while they are on their way.
    let bodies: Vec<_> = (0..20).map(|_| new()).collect();
    let mut sent = JoinSet::new();
    for body in &bodies {
        let after = Duration::from_millis(200);
        sent.spawn(send_and_leave(
            desk.editor.clone(),
            path.clone(),
            body.clone(),
            after,
        ));
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
    desk.server.close.send(true).unwrap();
    sent.join_all().await;
    for body in bodies {
        let again = send(&mut other, &desk.campaign, body).await;
        assert_eq!(again.status, 200, "{}", again.body);
    }
    assert_eq!(records(&pool).await, 100);
    let (stored, replayed) = both(&pool, &desk.campaign).await;
    assert_eq!(stored, replayed);
    assert_eq!(stored.problems().len(), 100);
}

#[sqlx::test(migrations = false)]
async fn a_page_opened_during_a_change_has_it(_: PgPoolOptions, database: PgConnectOptions) {
    let desk = Desk::new(&database).await;
    let second = desk.server.start_another(&database).await;
    let mut other = desk.editor.clone();
    other.server = second.address;
    let path = format!("{}/board", desk.campaign);
    // Until the server hears of changes, a page gets everything once more.
    let mut first = other.follow(&path).await;
    first.soon().await;
    first.rest().await;
    drop(first);

    for step in 0..40 {
        let id = new_id();
        let (mut editor, campaign) = (desk.editor.clone(), desk.campaign.clone());
        let ops = json!([problem(&id)]);
        let changing = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_micros(300 * step)).await;
            change(&mut editor, &campaign, ops).await
        });
        let mut page = other.follow(&path).await;
        let has_it = async {
            loop {
                let (name, news) = page.next().await.unwrap();
                let part = if name == "board" { "board" } else { "changes" };
                if news[part]["problems"][&id] != Value::Null {
                    break;
                }
            }
        };
        let limit = tokio::time::timeout(Duration::from_secs(3), has_it).await;
        assert!(limit.is_ok(), "the page of step {step} missed a change");
        changing.await.unwrap();
    }
}
