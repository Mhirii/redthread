//! What must not get out: hidden things to a client, and private ones to anyone but their owner.
//! Each has a marker, which is looked for in everything the server answers.

use redthread_api::{Access, route_list};
use redthread_core::{Action, Actor, Batch, BatchId, CampaignId, Role, Timestamp, UserId, change};
use redthread_tests::desk::Desk;
use redthread_tests::{Client, PASSWORD};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

/// In everything the team sees and a client doesn't.
const TEAM: &str = "zebra";
/// In everything only the editor sees.
const OWN: &str = "giraffe";

/// The run that the public card is about.
const SHOWN_RUN: &str = "Retest";

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn node(id: &str) -> Value {
    json!({ "type": "node", "id": id })
}

fn problem(id: &str, name: &str) -> Value {
    json!({ "type": "add_problem", "id": id, "name": name, "place": null })
}

fn hypothesis(id: &str, home: &str, level: &str, run: &str, title: &str) -> Value {
    json!({
        "type": "add_node", "id": id, "home": { "problem": home, "place": null }, "level": level,
        "content": {
            "title": title, "body": "", "by_person": [],
            "kind": {
                "type": "hypothesis", "runs": [run], "status": { "type": "open" },
                "would_settle": "", "left_out": null,
            },
        },
    })
}

fn causes(from: &str, to: &str, level: &str, why: &str) -> Value {
    let person = json!({ "type": "person" });
    json!({
        "type": "add_link", "id": new_id(), "from": from, "to": to, "level": level,
        "content": {
            "kind": "causes", "rationale": why, "rationale_by": person, "side_by": person,
        },
    })
}

fn verify(id: &str) -> Value {
    json!({ "type": "verify", "item": node(id) })
}

fn confirm(id: &str) -> Value {
    json!({ "type": "set_hypothesis", "id": id, "verdict": { "type": "confirmed" } })
}

fn edit(id: &str, body: &str) -> Value {
    json!({ "type": "edit_node", "id": id, "title": null, "body": body })
}

async fn send(client: &mut Client, campaign: &str, ops: &Value) -> redthread_tests::Reply {
    let body = json!({ "batch": new_id(), "ops": ops });
    let path = format!("{campaign}/board/changes");
    client.send("POST", &path, Some(body)).await
}

/// A board with one public card, and hidden things of every kind around it.
struct Hidden {
    desk: Desk,
    public: String,
    internal: String,
    private: String,
    run: String,
    file: String,
}

impl Hidden {
    async fn new(database: &PgConnectOptions) -> Self {
        let mut desk = Desk::new(database).await;
        let run = desk.run.rsplit('/').next().unwrap().to_owned();
        let named = json!({ "name": format!("{TEAM} run"), "kind": "load" });
        let path = desk.run.clone();
        let reply = desk.editor.send("PUT", &path, Some(named)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        let file = desk.announce(&format!("{TEAM}.jtl"), 4).await;
        let file = file["id"].as_str().unwrap().to_owned();
        desk.next_run().await;
        let shown = desk.run.rsplit('/').next().unwrap().to_owned();
        let named = json!({ "name": SHOWN_RUN, "kind": "stress" });
        let path = desk.run.clone();
        let reply = desk.editor.send("PUT", &path, Some(named)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);

        let [home, other, public, internal, private] = [(); 5].map(|()| new_id());
        let ops = json!([
            problem(&home, &format!("{TEAM} problem")),
            problem(&other, &format!("Another {TEAM}")),
            hypothesis(&public, &home, "internal", &shown, "The pool is too small"),
            hypothesis(&internal, &home, "internal", &run, &format!("A {TEAM} idea")),
            hypothesis(&private, &other, "private", &run, &format!("A {OWN} idea")),
            causes(&internal, &public, "internal", &format!("{TEAM} says so")),
            causes(&private, &public, "private", &format!("{OWN} says so")),
            confirm(&public),
            verify(&public),
            { "type": "publish", "item": node(&public) },
            // Not checked since.
            edit(&public, &format!("Ask the {TEAM}")),
        ]);
        let reply = send(&mut desk.editor, &desk.campaign, &ops).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        for (card, word) in [(&public, TEAM), (&internal, TEAM), (&private, OWN)] {
            let path = format!("{}/board/cards/{card}/messages", desk.campaign);
            let body = json!({ "id": new_id(), "body": format!("Is it the {word}?") });
            let reply = desk.editor.send("POST", &path, Some(body)).await;
            assert_eq!(reply.status, 200, "{}", reply.body);
        }
        for (card, word) in [(&public, TEAM), (&private, OWN)] {
            suggest(&mut desk, edit(card, &format!("It is the {word}"))).await;
        }
        let hidden = Self {
            desk,
            public,
            internal,
            private,
            run,
            file,
        };
        // Nothing public is by this one.
        hidden.colleague(TEAM, Role::Edit).await;
        hidden
    }

    async fn colleague(&self, name: &str, role: Role) -> Client {
        let (email, operator) = (format!("{name}@example.com"), &self.desk.server.operator);
        operator.add_user(&email, PASSWORD).await.unwrap();
        let done = operator.set_role(&email, "editor's workspace", role);
        done.await.unwrap();
        let mut client = self.desk.server.client();
        assert_eq!(client.log_in(&email, PASSWORD).await.status, 204);
        client
    }

    /// Every answer to someone, by route. A new route fails here until it is in this list.
    async fn everything(&self, client: &mut Client) -> Vec<(String, String)> {
        let campaign = self.desk.campaign.rsplit('/').next().unwrap();
        let found = client.get(&self.desk.campaign).await.json();
        let project = found["project"].as_str().unwrap().to_owned();
        let found = client.get(&format!("/api/projects/{project}")).await;
        let workspace = found.json()["workspace"]["id"].as_str().unwrap().to_owned();
        let shown = self.desk.run.rsplit('/').next().unwrap();
        let mut answers = Vec::new();
        for (method, path, access) in route_list() {
            let ids: Vec<&str> = match path {
                _ if access == Access::Public => continue,
                // These only ever end something, or are about the person asking.
                "/api/auth/logout"
                | "/api/me/password"
                | "/api/sessions/{id}/revoke"
                | "/api/sessions/revoke-others"
                | "/api/projects/{id}/banished" => continue,
                "/api/me" | "/api/sessions" | "/api/workspaces" | "/api/projects"
                | "/api/banished" => vec![""],
                "/api/workspaces/{id}" | "/api/workspaces/{id}/projects" => vec![&workspace],
                "/api/projects/{id}"
                | "/api/projects/{id}/campaigns"
                | "/api/projects/{id}/contents"
                | "/api/projects/{id}/obliteration" => vec![&project],
                "/api/campaigns/{id}"
                | "/api/campaigns/{id}/sla"
                | "/api/campaigns/{id}/sla/read"
                | "/api/campaigns/{id}/runs"
                | "/api/campaigns/{id}/board"
                | "/api/campaigns/{id}/board/changes"
                | "/api/campaigns/{id}/board/undo"
                | "/api/campaigns/{id}/board/redo"
                | "/api/campaigns/{id}/board/cards/{card}/messages"
                | "/api/campaigns/{id}/board/cards/{card}/history" => vec![campaign],
                "/api/runs/{id}"
                | "/api/runs/{id}/files"
                | "/api/runs/{id}/analysis"
                | "/api/runs/{id}/phases"
                | "/api/runs/{id}/board"
                | "/api/runs/{id}/script"
                | "/api/runs/{id}/script/labels"
                | "/api/runs/{id}/script/dependencies" => vec![&self.run, shown],
                "/api/files/{id}/parts/{number}"
                | "/api/files/{id}/complete"
                | "/api/files/{id}/download"
                | "/api/files/{id}/settings" => vec![&self.file],
                _ => panic!("{method} {path} isn't looked at for leaks"),
            };
            for id in ids {
                for card in [&self.public, &self.internal, &self.private] {
                    let path = path.replace("{id}", id).replace("{number}", "1");
                    let path = path.replace("{card}", card);
                    let answer = if method.as_str() == "GET" && path.ends_with("/board") {
                        let mut events = client.follow(&path).await;
                        events.soon().await.1.to_string()
                    } else {
                        // Without a body, because nothing here may change.
                        client.send(method.as_str(), &path, None).await.body
                    };
                    answers.push((format!("{method} {path}"), answer));
                }
            }
        }
        answers
    }
}

/// As an AI does for the editor. No route does it yet.
async fn suggest(desk: &mut Desk, op: Value) {
    let me = desk.editor.get("/api/me").await.json();
    let user: UserId = serde_json::from_value(me["id"].clone()).unwrap();
    let campaign = desk.campaign.rsplit('/').next().unwrap();
    let campaign: CampaignId = serde_json::from_value(json!(campaign)).unwrap();
    let open = desk.server.store.open_board(campaign).await.unwrap();
    let open = open.unwrap();
    let batch = Batch {
        id: BatchId(Uuid::new_v4().as_u128()),
        campaign,
        actor: Actor::Agent {
            name: "assistant".to_owned(),
            on_behalf_of: user,
        },
        at: Timestamp::from_millis(jiff::Timestamp::now().as_millisecond()),
    };
    let ops = json!([{
        "type": "propose", "id": new_id(), "base_seq": open.board.seq(), "ops": [op],
        "reason": "It says so.", "publish_case": null,
    }]);
    let ops = serde_json::from_value(ops).unwrap();
    let (board, records) = change(&open.board, &batch, Action::Do(ops)).unwrap();
    open.save(&board, &records).await.unwrap();
}

fn without(answers: &[(String, String)], word: &str) {
    for (route, answer) in answers {
        assert!(!answer.contains(word), "{route} tells of {word}: {answer}");
    }
}

fn holds(answers: &[(String, String)], route: &str, word: &str) -> bool {
    let mut of_route = answers.iter().filter(|(name, _)| name.ends_with(route));
    of_route.any(|(_, answer)| answer.contains(word))
}

#[sqlx::test(migrations = false)]
async fn nothing_hidden_gets_to_a_client(_: PgPoolOptions, database: PgConnectOptions) {
    let mut hidden = Hidden::new(&database).await;
    let mut client = hidden.colleague("client", Role::View).await;
    let answers = hidden.everything(&mut client).await;
    without(&answers, TEAM);
    without(&answers, OWN);
    assert!(holds(&answers, "/board", "The pool is too small"));

    // Neither do the changes of an open page.
    let campaign = hidden.desk.campaign.clone();
    let mut page = client.follow(&format!("{campaign}/board")).await;
    let (_, whole) = page.soon().await;
    // Its real number would tell of the other run.
    let [run] = whole["runs"].as_array().unwrap().as_slice() else {
        panic!("not one run: {}", whole["runs"]);
    };
    assert_eq!(
        (&run["name"], &run["number"]),
        (&json!(SHOWN_RUN), &json!(-1))
    );
    assert_eq!(run["created_at"], "1970-01-01T00:00:00Z");
    for step in ["undo", "redo"] {
        let body = json!({ "batch": new_id() });
        let path = format!("{campaign}/board/{step}");
        assert_eq!(client.send("POST", &path, Some(body)).await.status, 403);
    }
    page.rest().await;
    let editor = &mut hidden.desk.editor;
    let (public, internal) = (&hidden.public, &hidden.internal);
    for ops in [
        json!([edit(internal, &format!("More {TEAM}"))]),
        json!([edit(public, &format!("Even more {TEAM}"))]),
    ] {
        assert_eq!(send(editor, &campaign, &ops).await.status, 200);
        assert_eq!(page.rest().await, []);
    }

    // They get what is checked, and nothing once it is internal again.
    let ops = json!([edit(public, "Twenty is too few."), verify(public)]);
    assert_eq!(send(editor, &campaign, &ops).await.status, 200);
    let (_, news) = page.soon().await;
    assert_eq!(news["seq"], 0);
    let card = &news["changes"]["nodes"][public];
    assert_eq!(card["content"]["body"], "Twenty is too few.");
    assert!(!news.to_string().contains(TEAM));
    let ops = json!([{ "type": "set_level", "item": node(public), "level": "internal" }]);
    assert_eq!(send(editor, &campaign, &ops).await.status, 200);
    let (_, news) = page.soon().await;
    assert_eq!(news["changes"]["nodes"], json!({ public: null }));

    // One they don't see is as one that never was.
    let history = |card: &str| format!("{campaign}/board/cards/{card}/history");
    let never = client.get(&history(&new_id())).await;
    assert_eq!(never.error(), "item_not_found");
    for card in [public, internal, &hidden.private] {
        let reply = client.get(&history(card)).await;
        assert_eq!((reply.status, &reply.body), (never.status, &never.body));
    }
}

#[sqlx::test(migrations = false)]
async fn nothing_private_gets_to_an_admin(_: PgPoolOptions, database: PgConnectOptions) {
    let hidden = Hidden::new(&database).await;
    let mut admin = hidden.colleague("admin", Role::Admin).await;
    let answers = hidden.everything(&mut admin).await;
    without(&answers, OWN);
    // The markers are where they should be, or the tests above would show nothing.
    for route in ["/board", "/messages", "/runs", hidden.run.as_str()] {
        assert!(holds(&answers, route, TEAM), "{route}");
    }
    let mut owner = hidden.desk.editor.clone();
    let answers = hidden.everything(&mut owner).await;
    for route in ["/board", "/messages"] {
        assert!(holds(&answers, route, OWN), "{route}");
    }
}

#[sqlx::test(migrations = false)]
async fn nothing_unchecked_gets_public(_: PgPoolOptions, database: PgConnectOptions) {
    let mut hidden = Hidden::new(&database).await;
    let campaign = hidden.desk.campaign.clone();
    let editor = &mut hidden.desk.editor;
    let internal = &hidden.internal;
    let publish = json!({ "type": "publish", "item": node(internal) });
    let again = edit(internal, "Changed since");
    // In one action, and as an action of its own later.
    let reply = send(
        editor,
        &campaign,
        &json!([confirm(internal), verify(internal), again, publish]),
    )
    .await;
    assert_eq!(
        (reply.status, reply.error()),
        (422, "not_verified".to_owned())
    );
    let reply = send(
        editor,
        &campaign,
        &json!([confirm(internal), verify(internal), again]),
    )
    .await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let reply = send(editor, &campaign, &json!([publish])).await;
    assert_eq!(
        (reply.status, reply.error()),
        (422, "not_verified".to_owned())
    );

    let client = hidden.colleague("client", Role::View).await;
    let mut page = client.follow(&format!("{campaign}/board")).await;
    let (_, first) = page.soon().await;
    assert_eq!(first["board"]["nodes"].as_object().unwrap().len(), 1);
}

/// What an open page gets while something is done that its reader may not notice.
async fn hears_nothing(page: &mut redthread_tests::Events, after: &str) {
    assert_eq!(page.rest().await, [], "{after}");
}

#[sqlx::test(migrations = false)]
async fn hidden_work_sends_a_client_nothing(options: PgPoolOptions, database: PgConnectOptions) {
    let mut hidden = Hidden::new(&database).await;
    let client = hidden.colleague("client", Role::View).await;
    let campaign = hidden.desk.campaign.clone();
    let board = format!("{campaign}/board");
    let mut page = client.follow(&board).await;
    page.soon().await;
    page.rest().await;
    let whole = hidden.desk.editor.follow(&board).await.soon().await.1;
    let (public, run) = (hidden.public.clone(), hidden.run.clone());
    let home = whole["board"]["nodes"][&public]["home"]["problem"].clone();
    let home = home.as_str().unwrap().to_owned();

    let [idea, own, waiting] = [(); 3].map(|()| new_id());
    let named = |name: &str| json!({ "type": "rename_problem", "id": home, "name": name });
    let suggested = json!({
        "type": "propose", "id": waiting, "base_seq": 0, "ops": [edit(&public, TEAM)],
        "reason": TEAM, "publish_case": null,
    });
    for ops in [
        json!([named(&format!("Still a {TEAM}"))]),
        json!([{ "type": "verify", "item": { "type": "problem", "id": home } }]),
        json!([
            hypothesis(&idea, &home, "internal", &run, TEAM),
            causes(&idea, &public, "internal", TEAM)
        ]),
        json!([
            hypothesis(&own, &home, "private", &run, OWN),
            causes(&own, &public, "private", OWN)
        ]),
        json!([{ "type": "remove_node", "id": idea }]),
        json!([{ "type": "set_would_settle", "id": public, "text": TEAM }]),
        json!([{ "type": "set_hypothesis", "id": public, "verdict": { "type": "open" } }]),
        json!([suggested]),
        json!([{ "type": "decide_proposal", "id": waiting, "accepted": false }]),
    ] {
        let reply = send(&mut hidden.desk.editor, &campaign, &ops).await;
        assert_eq!(reply.status, 200, "{ops} {}", reply.body);
        hears_nothing(&mut page, &ops.to_string()).await;
    }
    for step in ["undo", "undo", "redo"] {
        let body = json!({ "batch": new_id() });
        let path = format!("{board}/{step}");
        let reply = hidden.desk.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        hears_nothing(&mut page, step).await;
    }
    let message = json!({ "id": new_id(), "body": TEAM });
    let path = format!("{board}/cards/{public}/messages");
    let reply = hidden.desk.editor.send("POST", &path, Some(message)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    hears_nothing(&mut page, "a message").await;
    let about = json!({ "name": format!("Another {TEAM}"), "kind": null });
    let path = format!("/api/runs/{run}");
    let reply = hidden.desk.editor.send("PUT", &path, Some(about)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    hears_nothing(&mut page, "a run with another name").await;
    hidden.desk.next_run().await;
    hears_nothing(&mut page, "a new run").await;
    hidden.colleague(&format!("{TEAM}2"), Role::Edit).await;

    // What they may see comes alone.
    let home = json!({ "problem": home, "place": { "x": 5, "y": 5 } });
    let ops = json!([{ "type": "move_node", "id": public, "home": home }]);
    assert_eq!(
        send(&mut hidden.desk.editor, &campaign, &ops).await.status,
        200
    );
    let mut events = vec![page.soon().await];
    assert_eq!(events[0].1["seq"], 0);
    let nodes = events[0].1["changes"]["nodes"].as_object().unwrap();
    assert_eq!(nodes.keys().collect::<Vec<_>>(), [&public]);

    // And so does the whole board after the server lost its connection.
    let pool = options.connect_with(database).await.unwrap();
    let cut = "SELECT count(pg_terminate_backend(pid)) FROM pg_stat_activity
               WHERE datname = current_database() AND query LIKE 'LISTEN%'";
    let cut: i64 = sqlx::query_scalar(cut).fetch_one(&pool).await.unwrap();
    assert_eq!(cut, 1);
    let limit = std::time::Duration::from_secs(10);
    let again = tokio::time::timeout(limit, page.next()).await.unwrap();
    events.push(again.unwrap());
    assert_eq!(events[1].0, "board");
    let events = events
        .into_iter()
        .map(|(name, news)| (name, news.to_string()));
    let events: Vec<_> = events.collect();
    without(&events, TEAM);
    without(&events, OWN);
}

#[sqlx::test(migrations = false)]
async fn undo_shows_a_client_nothing_again(_: PgPoolOptions, database: PgConnectOptions) {
    let mut hidden = Hidden::new(&database).await;
    let mut client = hidden.colleague("client", Role::View).await;
    let campaign = hidden.desk.campaign.clone();
    let board = format!("{campaign}/board");
    let mut page = client.follow(&board).await;
    page.soon().await;
    page.rest().await;
    let public = hidden.public.clone();
    let editor = &mut hidden.desk.editor;

    let publish = json!({ "type": "publish", "item": node(&public) });
    let internal = json!({ "type": "set_level", "item": node(&public), "level": "internal" });
    for hide in [json!({ "type": "remove_node", "id": public }), internal] {
        let reply = send(editor, &campaign, &json!([hide])).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        // With it goes all that they knew through it.
        let (_, news) = page.soon().await;
        assert_eq!(news["changes"]["nodes"], json!({ &public: null }));
        assert_eq!((&news["runs"], &news["people"]), (&json!([]), &json!({})));

        let mut done = 0;
        for step in ["undo", "redo", "undo", "undo", "undo", "redo", "redo"] {
            let body = json!({ "batch": new_id() });
            let reply = editor
                .send("POST", &format!("{board}/{step}"), Some(body))
                .await;
            done += i32::from(reply.status == 200);
            assert_eq!(page.rest().await, [], "{step} after {hide}");
        }
        assert!(done >= 3, "only {done} steps were possible");
        let (_, first) = client.follow(&board).await.soon().await;
        assert_eq!(first["board"]["nodes"], json!({}), "after {hide}");
        let history = |card: &str| format!("{board}/cards/{card}/history");
        let [gone, never] = [
            client.get(&history(&public)).await,
            client.get(&history(&new_id())).await,
        ];
        assert_eq!((gone.status, gone.body), (never.status, never.body));

        // Back again on purpose, for the next way to hide it.
        let there = editor.follow(&board).await.soon().await.1;
        if there["board"]["nodes"][&public].is_null() {
            let body = json!({ "batch": new_id() });
            let reply = editor
                .send("POST", &format!("{board}/undo"), Some(body))
                .await;
            assert_eq!(reply.status, 200, "{}", reply.body);
        }
        let ops = json!([confirm(&public), verify(&public), publish]);
        let reply = send(editor, &campaign, &ops).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert!(!page.soon().await.1["changes"]["nodes"][&public].is_null());
    }
}
