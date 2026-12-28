//! The discussion and the history of a card, for several people.

use redthread_core::Role;
use redthread_tests::desk::Desk;
use redthread_tests::{Client, Events, PASSWORD, Reply};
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

fn set_level(card: &str, level: &str) -> Value {
    json!({ "type": "set_level", "item": { "type": "node", "id": card }, "level": level })
}

fn about(campaign: &str, card: &str, what: &str) -> String {
    format!("{campaign}/board/cards/{card}/{what}")
}

async fn say(client: &mut Client, path: &str, id: &str, body: &str) -> Reply {
    let message = json!({ "id": id, "body": body });
    client.send("POST", path, Some(message)).await
}

/// What each entry says happened.
async fn told(client: &mut Client, path: &str) -> Vec<String> {
    let reply = client.get(path).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let entries = reply.json();
    let entries = entries.as_array().unwrap().iter();
    entries
        .map(|entry| entry["what"]["type"].as_str().unwrap().to_owned())
        .collect()
}

#[sqlx::test(migrations = false)]
async fn what_is_said_reaches_whoever_sees_the_card(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let mut ben = colleague(&desk, "ben").await;
    let (home, card, hidden) = (new_id(), new_id(), new_id());
    let start = json!([
        problem(&home),
        note(&card, &home, "internal"),
        note(&hidden, &home, "private")
    ]);
    change(&mut desk.editor, &desk.campaign, start).await;
    let (mut own, _) = open(&desk.editor, &desk.campaign).await;
    let (mut other, _) = open(&ben, &desk.campaign).await;

    // Twice, as after a lost answer.
    let (path, id) = (about(&desk.campaign, &card, "messages"), new_id());
    for _ in 0..2 {
        let reply = say(&mut desk.editor, &path, &id, "Why?").await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert_eq!(reply.json().as_array().unwrap().len(), 1);
    }
    for page in [&mut own, &mut other] {
        assert_eq!(page.soon().await.1["talk"], json!([card]));
        assert_eq!(page.rest().await, []);
    }
    let reply = say(&mut ben, &path, &new_id(), "It was slow.").await;
    let said = reply.json();
    let said: Vec<_> = said.as_array().unwrap().iter().collect();
    let bodies: Vec<_> = said.iter().map(|it| it["body"].as_str().unwrap()).collect();
    assert_eq!(bodies, ["Why?", "It was slow."]);
    assert_ne!(said[0]["actor"], said[1]["actor"]);
    for page in [&mut own, &mut other] {
        assert_eq!(page.soon().await.1["talk"], json!([card]));
    }

    // About a private card, only its owner hears.
    let path = about(&desk.campaign, &hidden, "messages");
    assert_eq!(
        say(&mut desk.editor, &path, &new_id(), "A guess")
            .await
            .status,
        200
    );
    assert_eq!(own.soon().await.1["talk"], json!([hidden]));
    assert_eq!(other.rest().await, []);
    let unknown = about(&desk.campaign, &new_id(), "messages");
    for what in [&path, &unknown] {
        let answers = [
            ben.get(what).await,
            say(&mut ben, what, &new_id(), "Hello").await,
        ];
        for reply in answers {
            assert_eq!(reply.error(), "item_not_found");
        }
    }

    // Someone else's ID, no text, and too much of it.
    let path = about(&desk.campaign, &card, "messages");
    for (id, body, error) in [
        (&id, "Why?".to_owned(), "id_in_use"),
        (&new_id(), "  ".to_owned(), "empty_text"),
        (&new_id(), "a".repeat(20_001), "text_too_long"),
    ] {
        let reply = say(&mut ben, &path, id, &body).await;
        assert_eq!(reply.error(), error);
    }

    // Never for someone who may only look, whose history only has what is public.
    set_role(&desk, "ben", Role::View).await;
    let reply = ben.get(&about(&desk.campaign, &card, "messages")).await;
    assert_eq!((reply.status, reply.error()), (403, "forbidden".to_owned()));
    let reply = ben.get(&about(&desk.campaign, &card, "history")).await;
    assert_eq!(reply.error(), "item_not_found");
}

#[sqlx::test(migrations = false)]
async fn a_card_that_was_private_only_tells_its_owner(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let mut ben = colleague(&desk, "ben").await;
    let (home, card) = (new_id(), new_id());
    let start = json!([
        problem(&home),
        note(&new_id(), &home, "internal"),
        note(&card, &home, "private")
    ]);
    change(&mut desk.editor, &desk.campaign, start).await;
    let path = about(&desk.campaign, &card, "history");
    let unknown = about(&desk.campaign, &new_id(), "history");
    let [hidden, none] = [ben.get(&path).await, ben.get(&unknown).await];
    assert_eq!((hidden.status, hidden.body), (none.status, none.body));

    let ops = json!([set_level(&card, "internal")]);
    change(&mut desk.editor, &desk.campaign, ops).await;
    let ops = json!([{ "type": "edit_node", "id": card, "title": null, "body": "It was slow." }]);
    change(&mut ben, &desk.campaign, ops).await;
    assert_eq!(told(&mut ben, &path).await, ["appeared", "edited"]);
    assert_eq!(
        told(&mut desk.editor, &path).await,
        ["added", "made_internal", "edited"]
    );
    // Nothing of what the log itself holds.
    let reply = ben.get(&path).await.body;
    for inside in ["before", "op", "batch", "seq", "It was slow.", "private"] {
        assert!(!reply.contains(inside), "{inside}");
    }
}
