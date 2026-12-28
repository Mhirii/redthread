//! Pages that show a board: what they hear of, and when they end.

use std::time::Duration;

use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use redthread_core::Role;
use redthread_tests::desk::Desk;
use redthread_tests::{Client, Events, JWT_KEY, PASSWORD};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

async fn change(client: &mut Client, campaign: &str, ops: Value) -> u64 {
    let body = json!({ "batch": new_id(), "ops": ops });
    let path = format!("{campaign}/board/changes");
    let reply = client.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()["seq"].as_u64().unwrap()
}

fn problem(id: &str) -> Value {
    json!({ "type": "add_problem", "id": id, "name": "Slow checkout", "place": null })
}

fn note(id: &str, problem: &str, level: &str) -> Value {
    json!({
        "type": "add_node", "id": id, "home": { "problem": problem, "place": null }, "level": level,
        "content": { "title": "A note", "body": "", "kind": { "type": "note" }, "by_person": [] },
    })
}

fn retitle(id: &str) -> Value {
    json!({ "type": "edit_node", "id": id, "title": "Another", "body": null })
}

/// A colleague of the desk's editor, with edit on their workspace.
async fn colleague(desk: &Desk, name: &str) -> Client {
    let email = format!("{name}@example.com");
    desk.server
        .operator
        .add_user(&email, PASSWORD)
        .await
        .unwrap();
    set_role(desk, name, Role::Edit).await;
    let mut client = desk.server.client();
    assert_eq!(client.log_in(&email, PASSWORD).await.status, 204);
    client
}

async fn set_role(desk: &Desk, name: &str, role: Role) {
    let email = format!("{name}@example.com");
    let done = desk
        .server
        .operator
        .set_role(&email, "editor's workspace", role);
    done.await.unwrap();
}

/// Opens the board and takes its first event.
async fn open(client: &Client, campaign: &str) -> (Events, Value) {
    let mut events = client.follow(&format!("{campaign}/board")).await;
    let (name, first) = events.soon().await;
    assert_eq!(name, "board");
    // The listener may have started after the page.
    events.rest().await;
    (events, first)
}

#[sqlx::test(migrations = false)]
async fn a_page_opened_during_a_change_has_it(_: PgPoolOptions, database: PgConnectOptions) {
    let desk = Desk::new(&database).await;
    let second = desk.server.start_another(&database).await;
    let mut other = desk.editor.clone();
    other.server = second.address;
    drop(open(&other, &desk.campaign).await);

    for step in 0..40 {
        let id = new_id();
        let (mut editor, campaign) = (desk.editor.clone(), desk.campaign.clone());
        let ops = json!([problem(&id)]);
        let changing = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_micros(300 * step)).await;
            change(&mut editor, &campaign, ops).await
        });
        let mut page = other.follow(&format!("{}/board", desk.campaign)).await;
        let has_it = async {
            loop {
                let (name, news) = page.next().await.unwrap();
                let part = if name == "board" { "board" } else { "changes" };
                if news[part]["problems"][&id] != Value::Null {
                    break;
                }
            }
        };
        let in_time = tokio::time::timeout(Duration::from_secs(3), has_it).await;
        assert!(in_time.is_ok(), "the page of step {step} missed a change");
        changing.await.unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_change_reaches_a_page_on_another_server(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let second = desk.server.start_another(&database).await;
    let mut ben = colleague(&desk, "ben").await;
    ben.server = second.address;
    let (mut page, first) = open(&ben, &desk.campaign).await;
    assert_eq!(first["project"]["name"], "Checkout");
    assert_eq!(first["runs"].as_array().unwrap().len(), 1);
    let mut people: Vec<_> = first["people"].as_object().unwrap().values().collect();
    people.sort_by_key(|name| name.to_string());
    assert_eq!(people, ["ben@example.com", "editor@example.com"]);
    assert_eq!(first["board"]["problems"], json!({}));
    assert_eq!(
        (&first["can_undo"], &first["can_redo"]),
        (&json!(false), &json!(false))
    );

    let id = new_id();
    let seq = change(&mut desk.editor, &desk.campaign, json!([problem(&id)])).await;
    let (name, news) = page.soon().await;
    assert_eq!((name.as_str(), &news["seq"]), ("changes", &json!(seq)));
    assert_eq!(news["changes"]["problems"][&id]["id"], json!(id));
    for same in ["project", "runs", "people", "can_undo", "can_redo"] {
        assert_eq!(news[same], Value::Null, "{same}");
    }

    // Their own, and then a run that is new and gets a name.
    change(&mut ben, &desk.campaign, json!([problem(&new_id())])).await;
    assert_eq!(page.soon().await.1["can_undo"], json!(true));
    desk.next_run().await;
    let news = page.soon().await.1;
    assert_eq!(news["runs"].as_array().unwrap().len(), 2);
    let about = json!({ "name": "After the fix", "kind": null });
    let reply = desk.editor.send("PUT", &desk.run, Some(about)).await;
    assert_eq!(reply.status, 200);
    assert_eq!(page.soon().await.1["runs"][1]["name"], "After the fix");
}

#[sqlx::test(migrations = false)]
async fn a_private_change_is_only_told_to_its_owner(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let ben = colleague(&desk, "ben").await;
    let (home, card) = (new_id(), new_id());
    // With a card for everyone: a problem that holds only private ones is hidden with them.
    let start = json!([problem(&home), note(&new_id(), &home, "internal")]);
    change(&mut desk.editor, &desk.campaign, start).await;
    let (mut own, _) = open(&desk.editor, &desk.campaign).await;
    let (mut other, _) = open(&ben, &desk.campaign).await;

    for ops in [note(&card, &home, "private"), retitle(&card)] {
        let seq = change(&mut desk.editor, &desk.campaign, json!([ops])).await;
        let news = own.soon().await.1;
        assert_eq!(news["seq"], json!(seq));
        assert_ne!(news["changes"]["nodes"][&card], Value::Null);
    }
    assert_eq!(other.rest().await, []);
    let (_, first) = open(&ben, &desk.campaign).await;
    assert_eq!(first["board"]["nodes"].as_object().unwrap().len(), 1);

    // A new position alone, which only the one who caused it waits for.
    let ops =
        json!([retitle(&card), { "type": "edit_node", "id": card, "title": "A", "body": null }]);
    change(&mut desk.editor, &desk.campaign, ops).await;
    own.soon().await;
    assert_eq!(other.rest().await, []);

    // Nor does a new colleague show that something changed. They come with the next visible change.
    colleague(&desk, "cleo").await;
    change(&mut desk.editor, &desk.campaign, json!([retitle(&card)])).await;
    own.soon().await;
    assert_eq!(other.rest().await, []);
    change(
        &mut desk.editor,
        &desk.campaign,
        json!([problem(&new_id())]),
    )
    .await;
    let people = other.soon().await.1["people"].clone();
    assert_eq!(people.as_object().unwrap().len(), 3);
}

#[sqlx::test(migrations = false)]
async fn after_a_lost_connection_every_page_is_current(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let ben = colleague(&desk, "ben").await;
    let (mut one, _) = open(&desk.editor, &desk.campaign).await;
    let (mut other, _) = open(&ben, &desk.campaign).await;
    let pool = options.connect_with(database).await.unwrap();
    let cut = "SELECT count(pg_terminate_backend(pid)) FROM pg_stat_activity
               WHERE datname = current_database() AND query LIKE 'LISTEN%'";
    let cut: i64 = sqlx::query_scalar(cut).fetch_one(&pool).await.unwrap();
    assert_eq!(cut, 1);
    let id = new_id();
    change(&mut desk.editor, &desk.campaign, json!([problem(&id)])).await;
    for page in [&mut one, &mut other] {
        let current = async {
            let mut whole = false;
            loop {
                let (name, news) = page.next().await.unwrap();
                whole |= name == "board";
                // Whichever came first, the connection or the change.
                let news = if name == "board" {
                    &news["board"]
                } else {
                    &news["changes"]
                };
                if whole && news["problems"][&id] != Value::Null {
                    break;
                }
            }
        };
        let limit = Duration::from_secs(10);
        tokio::time::timeout(limit, current).await.unwrap();
    }
    // And they hear of the next one as before.
    change(
        &mut desk.editor,
        &desk.campaign,
        json!([problem(&new_id())]),
    )
    .await;
    while one.soon().await.0 != "changes" {}
    while other.soon().await.0 != "changes" {}
}

#[sqlx::test(migrations = false)]
async fn a_page_ends_with_its_role_and_with_its_server(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let ben = colleague(&desk, "ben").await;
    let (mut own, _) = open(&desk.editor, &desk.campaign).await;
    let (mut lost, _) = open(&ben, &desk.campaign).await;
    set_role(&desk, "ben", Role::View).await;
    change(
        &mut desk.editor,
        &desk.campaign,
        json!([problem(&new_id())]),
    )
    .await;
    let end = tokio::time::timeout(Duration::from_secs(5), lost.next());
    assert_eq!(end.await.unwrap(), None);
    own.soon().await;
    // The next one is that of a client, without anything internal.
    let (_, page) = open(&ben, &desk.campaign).await;
    assert_eq!(page["board"]["problems"], json!({}));

    desk.server.close.send(true).unwrap();
    let end = tokio::time::timeout(Duration::from_secs(5), own.next());
    assert_eq!(end.await.unwrap(), None);
    drop(own);
    let stopped = tokio::time::timeout(Duration::from_secs(5), desk.server.running);
    stopped.await.unwrap().unwrap().unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_page_ends_with_its_access_token(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let token = desk.editor.cookies.get_mut("redthread_access").unwrap();
    let key = DecodingKey::from_secret(JWT_KEY.as_bytes()).unwrap();
    let mut claims = decode::<Value>(&*token, &key, &Validation::default())
        .unwrap()
        .claims;
    claims["exp"] = json!(jiff::Timestamp::now().as_second() + 3);
    let key = EncodingKey::from_secret(JWT_KEY.as_bytes()).unwrap();
    *token = encode(&Header::default(), &claims, &key).unwrap();
    let (mut page, _) = open(&desk.editor, &desk.campaign).await;
    let end = tokio::time::timeout(Duration::from_secs(5), page.next());
    assert_eq!(end.await.unwrap(), None);
}
