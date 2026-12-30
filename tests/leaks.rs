//! What must not get out: hidden things to a client, and private ones to anyone but their owner.
//! Each has a marker, which is looked for in everything the server answers.

use std::io::{Cursor, Read};

use redthread_api::{Access, route_list};
use redthread_core::{Action, Actor, Batch, BatchId, CampaignId, Role, Timestamp, UserId, change};
use redthread_mcp::tool_names;
use redthread_service::ServiceError;
use redthread_tests::desk::Desk;
use redthread_tests::{Client, PASSWORD};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;
use zip::ZipArchive;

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
                // The tools have a test of their own below.
                _ if access != Access::LoggedIn => continue,
                // These only ever end something, or are about the person asking.
                "/api/auth/logout"
                | "/api/me/password"
                | "/api/me/theme"
                | "/api/sessions/{id}/revoke"
                | "/api/sessions/revoke-others"
                | "/api/projects/{id}/banished"
                | "/api/tokens"
                | "/api/tokens/{id}"
                | "/api/tokens/{id}/revoke" => continue,
                "/api/me" | "/api/sessions" | "/api/workspaces" | "/api/projects"
                | "/api/banished" => vec![""],
                "/api/workspaces/{id}" | "/api/workspaces/{id}/projects" => vec![&workspace],
                "/api/projects/{id}"
                | "/api/projects/{id}/campaigns"
                | "/api/projects/{id}/releases"
                | "/api/projects/{id}/contents"
                | "/api/projects/{id}/obliteration"
                | "/api/projects/{id}/search" => vec![&project],
                "/api/campaigns/{id}"
                | "/api/campaigns/{id}/sla"
                | "/api/campaigns/{id}/sla/read"
                | "/api/campaigns/{id}/runs"
                | "/api/campaigns/{id}/to-fetch"
                | "/api/campaigns/{id}/report"
                | "/api/campaigns/{id}/report/sentences/{sentence}"
                | "/api/campaigns/{id}/report.md"
                | "/api/campaigns/{id}/report.pptx"
                | "/api/campaigns/{id}/report/unexplained"
                | "/api/campaigns/{id}/board"
                | "/api/campaigns/{id}/board/changes"
                | "/api/campaigns/{id}/board/undo"
                | "/api/campaigns/{id}/board/redo"
                | "/api/campaigns/{id}/board/reconcile"
                | "/api/campaigns/{id}/board/requests"
                | "/api/campaigns/{id}/board/requests/{request}/stop"
                | "/api/campaigns/{id}/board/cards/{card}/messages"
                | "/api/campaigns/{id}/board/cards/{card}/history"
                | "/api/campaigns/{id}/board/cards/{card}/reading" => vec![campaign],
                "/api/runs/{id}"
                | "/api/runs/{id}/board"
                | "/api/runs/{id}/files"
                | "/api/runs/{id}/analysis"
                | "/api/runs/{id}/metrics"
                | "/api/runs/{id}/phases"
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
                    if path.ends_with("/report.md") {
                        for version in ["internal", "client"] {
                            let answer = report(client, &self.desk.campaign, version).await;
                            answers.push((format!("{path} {version}"), answer.body));
                        }
                        continue;
                    }
                    if path.ends_with("/report.pptx") {
                        for version in ["internal", "client"] {
                            let file = slides(client, &self.desk.campaign, version).await;
                            answers.push((format!("{path} {version}"), file));
                        }
                        continue;
                    }
                    let path = path.replace("{sentence}", card);
                    // Without a time it is refused before anyone looks at who asks.
                    let path = if path.ends_with("/metrics") {
                        format!("{path}?start=0&end=1")
                    } else {
                        path
                    };
                    let answer = if path.ends_with("/search") {
                        let mut all = String::new();
                        for words in [TEAM, OWN, "pool", "idea", "jtl", SHOWN_RUN] {
                            let body = json!({ "words": words });
                            all += &client.send("POST", &path, Some(body)).await.body;
                        }
                        all
                    } else if method.as_str() == "GET" && path.ends_with("/report") {
                        let mut all = String::new();
                        for version in ["internal", "client"] {
                            let path = format!("{path}?version={version}");
                            all += &client.get(&path).await.body;
                        }
                        all
                    } else if method.as_str() == "GET" && path.ends_with("/board") {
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

async fn report(client: &mut Client, campaign: &str, version: &str) -> redthread_tests::Reply {
    let choices = format!("version={version}&timezone=Europe%2FZurich");
    client.get(&format!("{campaign}/report.md?{choices}")).await
}

/// The text of all parts of the file, or what was answered instead.
async fn slides(client: &mut Client, campaign: &str, version: &str) -> String {
    let choices = format!("version={version}&timezone=Europe%2FZurich");
    let (reply, file) = client
        .download(&format!("{campaign}/report.pptx?{choices}"))
        .await;
    if reply.status != 200 {
        return String::from_utf8(file).unwrap();
    }
    let mut zip = ZipArchive::new(Cursor::new(file)).unwrap();
    let mut all = String::new();
    for at in 0..zip.len() {
        zip.by_index(at).unwrap().read_to_string(&mut all).unwrap();
    }
    all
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
            model: None,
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
async fn nothing_hidden_is_in_a_report(_: PgPoolOptions, database: PgConnectOptions) {
    let mut hidden = Hidden::new(&database).await;
    let campaign = hidden.desk.campaign.clone();
    let mut page = hidden
        .desk
        .editor
        .follow(&format!("{campaign}/board"))
        .await;
    let whole = page.soon().await.1;
    let home = &whole["board"]["nodes"][&hidden.public]["home"]["problem"];
    let card = |id: &str, level: &str, title: &str, kind: Value| {
        json!({
            "type": "add_node", "id": id, "home": { "problem": home, "place": null },
            "level": level,
            "content": { "title": title, "body": title, "by_person": [], "kind": kind },
        })
    };
    let run = &hidden.desk.run.rsplit('/').next().unwrap();
    let cause = json!({
        "type": "root_cause", "runs": [run], "confirmed": null, "left_out": null,
    });
    let fix = json!({ "type": "recommendation", "status": "open", "effort": "", "values": [] });
    let fixes = |from: &str, to: &str, level: &str| {
        let mut link = causes(from, to, level, "");
        link["content"]["kind"] = json!("fixes");
        link
    };
    let confirm = |id: &str| json!({ "type": "set_cause", "id": id, "confirmed": true });
    let [public, internal, private, ours, own] = [(); 5].map(|()| new_id());
    let ops = json!([
        card(&public, "internal", "Twenty connections", cause.clone()),
        card(&internal, "internal", &format!("The {TEAM} cause"), cause.clone()),
        card(&private, "private", &format!("The {OWN} cause"), cause),
        card(&ours, "internal", &format!("Ask the {TEAM}"), fix.clone()),
        card(&own, "private", &format!("Ask the {OWN}"), fix),
        causes(&public, &hidden.public, "internal", ""),
        causes(&internal, &hidden.internal, "internal", ""),
        causes(&private, &hidden.public, "private", ""),
        fixes(&ours, &public, "internal"),
        fixes(&own, &public, "private"),
        confirm(&public),
        confirm(&internal),
        confirm(&private),
        verify(&public),
        { "type": "publish", "item": node(&public) },
        // Not checked since.
        edit(&public, &format!("Ask the {TEAM} again")),
    ]);
    let editor = &mut hidden.desk.editor;
    let reply = send(editor, &campaign, &ops).await;
    assert_eq!(reply.status, 200, "{}", reply.body);

    let client = report(editor, &campaign, "client").await;
    assert_eq!(client.status, 200, "{}", client.body);
    assert!(client.body.contains("### 1. Twenty connections"));
    let internal = report(editor, &campaign, "internal").await;
    assert!(internal.body.contains(&format!("The {TEAM} cause")));
    assert!(internal.body.contains(&format!("Ask the {TEAM}")));
    without(&[("the client's file".to_owned(), client.body)], TEAM);
    // Not even its owner gets it, because a file is passed on.
    for version in ["client", "internal"] {
        let file = report(editor, &campaign, version).await.body;
        without(&[(version.to_owned(), file)], OWN);
    }
    let counted = editor.get(&format!("{campaign}/report/unexplained")).await;
    assert_eq!(counted.json()["causes"], 1);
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

/// The tools that set something up.
const SETS_UP: [&str; 8] = [
    "create_project",
    "create_campaign",
    "create_run",
    "update_run",
    "set_phases",
    "set_sla",
    "upload_file",
    "set_file_settings",
];

/// These IDs with nothing that any of the tools above takes.
fn setting_up(ids: &Value) -> Value {
    let mut asked = json!({
        "name": "", "default": {}, "path": "/notes.txt", "size": 4, "timezone": "Nowhere",
        "edges": [],
    });
    let all = ids.as_object().unwrap().clone();
    asked.as_object_mut().unwrap().extend(all);
    asked
}

/// Tools that change something. The walk asks them only for what everyone is refused.
const WRITING: [&str; 10] = [
    "resolve_script_gap",
    "propose_ops",
    "add_note",
    "restrict_visibility",
    "request_publish",
    "resolve_proposal",
    "claim_request",
    "complete_request",
    "post_message",
    "save_report",
];

/// Wrong in a way that only shows to someone who sees the card.
fn refused_call(tool: &str, campaign: &str, card: &str) -> Value {
    match tool {
        "propose_ops" => json!({
            "campaign": campaign, "position": 0, "reason": "A better title", "how_sure": "low",
            "ops": [{ "type": "edit_node", "id": card, "title": "" }],
        }),
        "add_note" => json!({ "campaign": campaign, "problem": card, "text": "A note" }),
        "restrict_visibility" => json!({
            "campaign": campaign, "item": { "type": "problem", "id": card }, "level": "private",
        }),
        "request_publish" => json!({
            "campaign": campaign, "position": 0, "item": node(card), "why": "It explains it",
            "impact": " ", "if_hidden": "The report misses it", "how_sure": "low",
        }),
        "resolve_proposal" => json!({ "campaign": campaign, "proposal": card, "accept": true }),
        "claim_request" => json!({ "request": card }),
        "complete_request" => json!({ "claim": 0, "outcome": "done", "result": "It is" }),
        "post_message" => json!({ "campaign": campaign, "card": card, "text": "" }),
        "save_report" => json!({
            "campaign": campaign, "wording": [{ "paragraph": card, "text": "It is" }],
        }),
        _ => panic!("{tool} only reads"),
    }
}

/// The workspace and the project of the campaign.
async fn places(hidden: &Hidden) -> (String, String) {
    let mut owner = hidden.desk.editor.clone();
    let project = owner.get(&hidden.desk.campaign).await.json()["project"].clone();
    let project = project.as_str().unwrap().to_owned();
    let found = owner.get(&format!("/api/projects/{project}")).await.json();
    let workspace = found["workspace"]["id"].as_str().unwrap().to_owned();
    (workspace, project)
}

/// Every tool with everything it can be asked for. A new tool fails here until it is in this list.
async fn every_tool(hidden: &Hidden, agent: &mut Client) -> Vec<(String, Result<String, String>)> {
    let campaign = hidden.desk.campaign.rsplit('/').next().unwrap();
    let shown = hidden.desk.run.rsplit('/').next().unwrap();
    let (workspace, project) = places(hidden).await;
    let mut answers = Vec::new();
    for name in tool_names() {
        let asked = match name {
            "list_projects" | "list_requests" => vec![json!({})],
            // There is nothing new to bring, so it changes nothing.
            "get_board" | "what_to_fetch" | "list_proposals" | "reconcile"
            | "get_report_context" => {
                vec![json!({ "campaign": campaign })]
            }
            "get_node" => [&hidden.public, &hidden.internal, &hidden.private]
                .map(|card| json!({ "campaign": campaign, "card": card }))
                .to_vec(),
            "describe_run" | "list_incidents" | "compare_runs" | "get_metrics" => {
                [hidden.run.as_str(), shown]
                    .map(|run| json!({ "run": run, "full": true }))
                    .to_vec()
            }
            "get_script_model" | "list_script_gaps" | "resolve_script_gap" => [
                hidden.run.as_str(),
                shown,
            ]
            .map(|run| json!({ "run": run, "content_hash": "0", "reads": [], "sets": ["a"] }))
            .to_vec(),
            "wait_for_request" => vec![json!({ "seconds": 0 })],
            "search" => vec![json!({ "project": project, "words": TEAM })],
            "download_report" => ["internal", "client"]
                .map(|version| {
                    json!({
                        "campaign": campaign, "version": version, "format": "markdown",
                        "path": "/tmp/report.md",
                    })
                })
                .to_vec(),
            "query_run" => [hidden.run.as_str(), shown]
                .map(|run| json!({ "run": run, "sql": "SELECT label FROM counts" }))
                .to_vec(),
            "get_job_status" => vec![json!({ "run": hidden.run }), json!({ "run": shown })],
            // Nothing here may change, so they get something that is refused after the IDs.
            _ if SETS_UP.contains(&name) => vec![setting_up(&json!({
                "workspace": workspace, "project": project, "campaign": campaign,
                "run": hidden.run, "file": hidden.file,
            }))],
            _ if WRITING.contains(&name) => {
                let cards = [&hidden.public, &hidden.internal, &hidden.private];
                cards
                    .map(|card| refused_call(name, campaign, card))
                    .to_vec()
            }
            _ => panic!("the tool {name} isn't looked at for leaks"),
        };
        for arguments in asked {
            let answer = agent.tool(name, arguments.clone()).await;
            let answer = answer.map(|value| value.to_string());
            answers.push((format!("{name} {arguments}"), answer));
        }
    }
    answers
}

#[sqlx::test(migrations = false)]
async fn every_tool_keeps_what_is_hidden(_: PgPoolOptions, database: PgConnectOptions) {
    let mut hidden = Hidden::new(&database).await;
    let server = hidden.desk.server.address;
    let campaign = hidden.desk.campaign.clone();
    let mut admin = hidden.colleague("admin", Role::Admin).await;
    let mut client = hidden.colleague("client", Role::View).await;
    let mut stranger = hidden.desk.server.person("stranger").await;
    let mut owner = hidden.desk.editor.clone();
    let before = owner
        .follow(&format!("{campaign}/board"))
        .await
        .soon()
        .await;

    let (_, normal) = admin.create_token("Normal", false).await;
    let (id, approving) = admin.create_token("Approving", false).await;
    let body = json!({ "approve": true });
    let path = format!("/api/tokens/{id}");
    assert_eq!(admin.send("PUT", &path, Some(body)).await.status, 204);
    let (_, public) = admin.create_token("Public", true).await;
    let (_, elsewhere) = stranger.create_token("Elsewhere", false).await;
    let (_, own) = owner.create_token("Own", false).await;
    let (_, own_public) = owner.create_token("Own, public", true).await;
    let (_, viewing) = client.create_token("Viewing", false).await;
    let walk = async |token: &str| every_tool(&hidden, &mut Client::agent(server, token)).await;
    let text = |answers: &[(String, Result<String, String>)]| -> Vec<(String, String)> {
        let text = answers.iter().cloned();
        text.map(|(name, answer)| (name, answer.unwrap_or_else(|refused| refused)))
            .collect()
    };

    // The team's things, but nothing private of someone else, whether it may approve or not.
    for token in [&normal, &approving] {
        let answers = walk(token).await;
        for (name, answer) in &answers {
            let mut changes = SETS_UP.iter().chain(&WRITING);
            let refused =
                name.contains(&hidden.private) || changes.any(|tool| name.starts_with(tool));
            assert_eq!(answer.is_err(), refused, "{name}: {answer:?}");
        }
        let answers = text(&answers);
        without(&answers, OWN);
        for tool in [
            "list_projects",
            "get_board",
            "get_node",
            "list_proposals",
            "describe_run",
        ] {
            let mut of_tool = answers.iter().filter(|(name, _)| name.starts_with(tool));
            assert!(of_tool.any(|(_, answer)| answer.contains(TEAM)), "{tool}");
        }
    }
    // The owner gets it, or the test above would show nothing.
    let answers = text(&walk(&own).await);
    for tool in ["get_board", "get_node", "list_proposals"] {
        let mut of_tool = answers.iter().filter(|(name, _)| name.starts_with(tool));
        assert!(of_tool.any(|(_, answer)| answer.contains(OWN)), "{tool}");
    }

    // Exactly what a client gets, also for the admin and for the owner.
    let seen = walk(&viewing).await;
    assert!(
        text(&seen)
            .iter()
            .any(|(_, it)| it.contains("The pool is too small"))
    );
    for token in [&public, &own_public] {
        let answers = walk(token).await;
        assert_eq!(answers, seen);
        let answers = text(&answers);
        without(&answers, TEAM);
        without(&answers, OWN);
        without(&answers, "discussion");
        for (name, answer) in &walk(token).await {
            let of_run = [
                "describe_run",
                "list_incidents",
                "compare_runs",
                "get_metrics",
                "query_run",
                "download_report",
            ];
            if of_run.iter().any(|tool| name.starts_with(tool)) {
                assert!(answer.is_err(), "{name}: {answer:?}");
            }
        }
    }

    // Someone from elsewhere gets what they would for an ID that nothing has.
    let mut agent = Client::agent(server, &elsewhere);
    let shown = hidden.desk.run.rsplit('/').next().unwrap();
    let (workspace, project) = places(&hidden).await;
    let known = [
        campaign.rsplit('/').next().unwrap(),
        &hidden.public,
        &hidden.internal,
        &hidden.private,
        &hidden.run,
        shown,
        &hidden.file,
        &workspace,
        &project,
    ];
    for (name, answer) in walk(&elsewhere).await {
        // They take no ID, and have nothing of this campaign.
        let lists = ["list_projects", "list_requests", "wait_for_request"];
        if lists.iter().any(|list| name.starts_with(list)) {
            let answer = answer.unwrap();
            assert!(
                !answer.contains(campaign.rsplit('/').next().unwrap()),
                "{answer}"
            );
            continue;
        }
        let (tool, asked) = name.split_once(' ').unwrap();
        let never = known
            .iter()
            .fold(asked.to_owned(), |asked, id| asked.replace(id, &new_id()));
        let never = serde_json::from_str(&never).unwrap();
        let unknown = agent.tool(tool, never).await.unwrap_err();
        assert_eq!(answer, Err(unknown), "{name}");
    }

    // Nothing above changed anything, and nothing is public that wasn't.
    let after = owner
        .follow(&format!("{campaign}/board"))
        .await
        .soon()
        .await;
    assert_eq!(before, after);
    // Neither can a token do it in the service, which later tools will use.
    let id: CampaignId = serde_json::from_value(json!(campaign.rsplit('/').next())).unwrap();
    let service = hidden.desk.server.service.clone();
    for token in [&normal, &approving, &public, &own] {
        let context = service.authenticate_token(token).await.unwrap();
        for op in [
            verify(&hidden.internal),
            json!({ "type": "publish", "item": node(&hidden.public) }),
            json!({ "type": "publish", "item": node(&hidden.internal) }),
        ] {
            let ops = serde_json::from_value(json!([op])).unwrap();
            let batch = BatchId(Uuid::new_v4().as_u128());
            let done = service
                .change_board(&context, id, batch, Action::Do(ops))
                .await;
            let refused = matches!(done, Err(ServiceError::Board(_) | ServiceError::Forbidden));
            assert!(refused, "{op}: {done:?}");
        }
    }
    let editor = &mut hidden.desk.editor;
    let same = editor
        .follow(&format!("{campaign}/board"))
        .await
        .soon()
        .await;
    assert_eq!(before, same);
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

/// Two root causes that a client sees, with the symptom of each. A hypothesis that they don't see
/// lies between the first two, and a public link between the others.
struct Chains {
    /// The root cause, the hypothesis and the symptom.
    across: [String; 3],
    direct: [String; 2],
}

fn idea(id: &str, home: &str, kind: Value, title: &str) -> Value {
    json!({
        "type": "add_node", "id": id, "home": { "problem": home, "place": null },
        "level": "internal",
        "content": { "title": title, "body": "", "by_person": [], "kind": kind },
    })
}

fn pair(from: &str, to: &str) -> Value {
    json!({ "from": from, "to": to })
}

async fn chains(hidden: &mut Hidden) -> Chains {
    let [
        problem_id,
        root,
        between,
        effect,
        other_root,
        other_effect,
        link,
    ] = [(); 7].map(|()| new_id());
    let shown = hidden.desk.run.rsplit('/').next().unwrap();
    let cause = json!({
        "type": "root_cause", "runs": [shown], "confirmed": null, "left_out": null,
    });
    let slow = json!({
        "type": "symptom", "run": shown, "time": null, "measured": null, "consequences": [],
        "phases": [], "affected": [],
    });
    let sure = |id: &str| json!({ "type": "set_cause", "id": id, "confirmed": true });
    let public_link = json!({ "type": "link", "id": link });
    let mut direct = causes(&other_root, &other_effect, "internal", TEAM);
    direct["id"] = json!(link);
    let mut ops = vec![
        problem(&problem_id, TEAM),
        idea(&root, &problem_id, cause.clone(), "An index is missing"),
        hypothesis(&between, &problem_id, "internal", &hidden.run, TEAM),
        idea(&effect, &problem_id, slow.clone(), "The checkout is slow"),
        idea(&other_root, &problem_id, cause, "The cache is off"),
        idea(&other_effect, &problem_id, slow, "The search is slow"),
        causes(&root, &between, "internal", TEAM),
        causes(&between, &effect, "internal", TEAM),
        direct,
        sure(&root),
        sure(&other_root),
        confirm(&between),
        json!({ "type": "verify", "item": public_link }),
    ];
    for card in [&root, &effect, &other_root, &other_effect] {
        ops.push(verify(card));
        ops.push(json!({ "type": "publish", "item": node(card) }));
    }
    ops.push(json!({ "type": "publish", "item": public_link }));
    let campaign = hidden.desk.campaign.clone();
    let reply = send(&mut hidden.desk.editor, &campaign, &json!(ops)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    Chains {
        across: [root, between, effect],
        direct: [other_root, other_effect],
    }
}

fn sorted(mut pairs: Vec<Value>) -> Value {
    pairs.sort_by_key(|pair| pair["from"].to_string() + &pair["to"].to_string());
    json!(pairs)
}

#[sqlx::test(migrations = false)]
async fn a_client_cant_tell_a_thread_across_a_hidden_step(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut hidden = Hidden::new(&database).await;
    let made = chains(&mut hidden).await;
    let ([root, between, effect], [other_root, other_effect]) = (&made.across, &made.direct);
    let mut client = hidden.colleague("client", Role::View).await;
    let campaign = hidden.desk.campaign.clone();
    let board = format!("{campaign}/board");

    let whole = client.follow(&board).await.soon().await.1;
    let both = sorted(vec![pair(root, effect), pair(other_root, other_effect)]);
    assert_eq!(whole["causes"], both);
    // The link has no ID, no author and no reason that the other one lacks.
    assert_eq!(whole["board"]["links"], json!({}));
    let mut answers = vec![("the board".to_owned(), whole.to_string())];
    let mut histories = Vec::new();
    for card in [root, effect, other_root, other_effect] {
        let path = format!("{board}/cards/{card}/history");
        let reply = client.get(&path).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        histories.push(reply.body.clone());
        answers.push((path, reply.body));
    }
    assert_eq!(histories[..2], histories[2..]);
    without(&answers, TEAM);
    without(&answers, between);

    // The team has the links, and no pairs.
    let team = hidden.desk.editor.follow(&board).await.soon().await.1;
    assert_eq!(team["causes"], Value::Null);
    let links = team["board"]["links"].as_object().unwrap();
    let ends = |link: &Value| (link["from"].clone(), link["to"].clone());
    assert!(
        links
            .values()
            .any(|link| ends(link) == (json!(root), json!(between)))
    );
}

#[sqlx::test(migrations = false)]
async fn a_thread_leaves_an_open_page_with_its_root_cause(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut hidden = Hidden::new(&database).await;
    let made = chains(&mut hidden).await;
    let ([root, between, effect], [other_root, other_effect]) = (&made.across, &made.direct);
    let client = hidden.colleague("client", Role::View).await;
    let campaign = hidden.desk.campaign.clone();
    let mut page = client.follow(&format!("{campaign}/board")).await;
    page.soon().await;
    page.rest().await;
    let editor = &mut hidden.desk.editor;
    let other = pair(other_root, other_effect);
    let both = sorted(vec![pair(root, effect), other.clone()]);
    let open = json!({ "type": "set_hypothesis", "id": between, "verdict": { "type": "open" } });
    let internal = |id: &str| json!({ "type": "set_level", "item": node(id), "level": "internal" });

    // Nobody checked these yet.
    let unchecked =
        json!([edit(root, TEAM), { "type": "set_cause", "id": root, "confirmed": false }]);
    assert_eq!(send(editor, &campaign, &unchecked).await.status, 200);
    hears_nothing(&mut page, "an unchecked edit").await;
    let edited = json!([edit(between, TEAM)]);
    assert_eq!(send(editor, &campaign, &edited).await.status, 200);
    hears_nothing(&mut page, "an edit of the hidden step").await;

    let mut events = Vec::new();
    for (ops, causes, cards) in [
        (json!([open]), json!([other]), json!({})),
        (json!([confirm(between)]), both, json!({})),
        (
            json!([internal(root)]),
            json!([other]),
            json!({ root: null }),
        ),
        (
            json!([internal(other_root)]),
            json!([]),
            json!({ other_root: null }),
        ),
    ] {
        let reply = send(editor, &campaign, &ops).await;
        assert_eq!(reply.status, 200, "{ops} {}", reply.body);
        let (name, news) = page.soon().await;
        assert_eq!(
            (&news["causes"], &news["seq"]),
            (&causes, &json!(0)),
            "{ops}"
        );
        assert_eq!(news["changes"]["nodes"], cards, "{ops}");
        assert_eq!(news["changes"]["links"], json!({}), "{ops}");
        events.push((name, news.to_string()));
    }
    without(&events, TEAM);
    without(&events, between);
}
