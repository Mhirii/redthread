//! Banishing a project and bringing it back: who can do it, and what is left in between.

use std::time::Duration;

use redthread_api::{Access, route_list};
use redthread_core::Role;
use redthread_testgen::{Scenario, generate};
use redthread_tests::desk::{Desk, as_it_comes};
use redthread_tests::{Client, Reply};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

fn is(reply: &Reply, status: u16, error: &str) {
    assert_eq!(
        (reply.status, reply.error()),
        (status, error.to_owned()),
        "{}",
        reply.body
    );
}

async fn banish(client: &mut Client, project: &str) -> u16 {
    let path = format!("{project}/banished");
    client.send("PUT", &path, None).await.status
}

async fn bring_back(client: &mut Client, project: &str) -> u16 {
    let path = format!("{project}/banished");
    client.send("DELETE", &path, None).await.status
}

/// Something each route understands, so that it gets as far as looking for the project.
fn body_for(method: &str, path: &str) -> Option<Value> {
    let id = Uuid::new_v4();
    Some(match (method, path) {
        ("PUT", "/api/projects/{id}" | "/api/campaigns/{id}")
        | ("POST", "/api/projects/{id}/campaigns") => json!({ "name": "Another" }),
        ("POST", "/api/projects/{id}/search") => json!({ "words": "another" }),
        ("PUT", "/api/campaigns/{id}/sla") => json!({
            "default": { "average": 1, "percentiles": {}, "error_rate": null }, "overrides": {}
        }),
        ("POST", "/api/campaigns/{id}/sla/read") => json!({ "text": "default: { avg_ms: 1 }" }),
        ("POST", "/api/campaigns/{id}/runs") | ("PUT", "/api/runs/{id}") => {
            json!({ "name": "Another", "kind": "load" })
        }
        ("POST", "/api/campaigns/{id}/board/changes") => {
            let op = json!({ "type": "add_problem", "id": id, "name": "p", "place": null });
            json!({ "batch": id, "ops": [op] })
        }
        (
            "POST",
            "/api/campaigns/{id}/board/undo"
            | "/api/campaigns/{id}/board/redo"
            | "/api/campaigns/{id}/board/reconcile"
            | "/api/runs/{id}/board",
        ) => json!({ "batch": id }),
        ("POST", "/api/campaigns/{id}/board/cards/{card}/messages") => {
            json!({ "id": id, "body": "Why?" })
        }
        ("POST", "/api/campaigns/{id}/board/requests") => {
            json!({ "id": id, "kind": "ask", "card": id, "prompt": "Why?" })
        }
        ("POST", "/api/campaigns/{id}/report") => {
            json!({ "batch": id, "version": "client", "timezone": "UTC" })
        }
        ("PUT", "/api/campaigns/{id}/report/sentences/{sentence}") => {
            json!({ "batch": id, "version": "client", "wording": { "type": "written" } })
        }
        ("POST", "/api/runs/{id}/files") => {
            json!({ "name": "a.jtl", "size": 4, "injector": null, "settings": as_it_comes() })
        }
        ("PUT", "/api/files/{id}/settings") => {
            json!({ "settings": as_it_comes(), "left_out": true, "main_script": false })
        }
        ("PUT", "/api/runs/{id}/phases") => json!({ "edges": [0], "guess": [] }),
        ("PUT", "/api/runs/{id}/script/labels") => json!({ "label": "Pay", "element": null }),
        ("PUT", "/api/runs/{id}/script/dependencies") => json!({ "dependency": id, "holds": true }),
        _ => return None,
    })
}

#[sqlx::test(migrations = false)]
async fn a_banished_project_is_there_for_nobody(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let file = desk.upload("results.jtl", &data.results).await;
    let card = desk.add_card("A note", "internal").await;
    let project = desk.project().await;
    let mut colleague = desk.member("colleague", Role::Edit).await;
    let mut admin = desk.editor.clone();
    assert_eq!(banish(&mut admin, &project).await, 204);

    let mut asked = 0;
    for (method, route, access) in route_list() {
        let method = method.as_str();
        let of = |start: &str| route.starts_with(start);
        let real = if of("/api/projects/{id}") {
            &project
        } else if of("/api/campaigns/{id}") {
            &desk.campaign
        } else if of("/api/runs/{id}") {
            &desk.run
        } else if of("/api/files/{id}") {
            &file
        } else {
            continue;
        };
        // What an admin can still do is in the other tests.
        let for_admins = (method == "DELETE" && route == "/api/projects/{id}/banished")
            || route == "/api/projects/{id}/contents"
            || (method == "POST" && route == "/api/projects/{id}/obliteration");
        assert_eq!(access, Access::LoggedIn);
        let id = real.rsplit('/').next().unwrap();
        let path = route.replace("{id}", id).replace("{card}", &card);
        let path = path
            .replace("{number}", "1")
            .replace("{sentence}", &Uuid::new_v4().to_string())
            .replace("{request}", &Uuid::new_v4().to_string());
        let path = match route {
            "/api/campaigns/{id}/report.md" | "/api/campaigns/{id}/report.pptx" => {
                format!("{path}?version=client&timezone=UTC")
            }
            "/api/campaigns/{id}/report" if method == "GET" => format!("{path}?version=client"),
            _ => path,
        };
        let mut body = body_for(method, route);
        if for_admins && method == "POST" {
            body = Some(json!({ "name": "Checkout" }));
        }
        let everyone = [(&mut admin, !for_admins), (&mut colleague, true)];
        for (client, asks) in everyone {
            if asks {
                let reply = client.send(method, &path, body.clone()).await;
                assert_eq!(reply.status, 404, "{method} {route}: {}", reply.body);
                assert_eq!(reply.error(), "not_found");
                asked += 1;
            }
        }
    }
    assert!(asked > 60, "{asked}");
    for client in [&mut admin, &mut colleague] {
        assert_eq!(client.get("/api/projects").await.json(), json!([]));
    }

    assert_eq!(bring_back(&mut admin, &project).await, 204);
    assert_eq!(colleague.get(&project).await.status, 200);
}

#[sqlx::test(migrations = false)]
async fn a_file_is_read_to_its_end_meanwhile(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    desk.upload("results.jtl", &data.results).await;
    desk.next_run().await;
    let file = desk.upload("results.jtl", &data.results).await;
    let project = desk.project().await;
    let runs = format!("{}/runs", desk.campaign);
    let mut admin = desk.editor.clone();
    let objects = desk.server.objects.clone();
    objects.hold_reads(true);
    let meanwhile = async {
        let states = "SELECT count(*) FROM files WHERE reading = 'reading'";
        let pool = PgPoolOptions::new().connect_with(database.clone());
        let pool = pool.await.unwrap();
        while sqlx::query_scalar::<_, i64>(states)
            .fetch_one(&pool)
            .await
            .unwrap()
            == 0
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(banish(&mut admin, &project).await, 204);
        is(&admin.get(&project).await, 404, "not_found");
        objects.hold_reads(false);
    };
    tokio::join!(desk.server.work(), meanwhile);

    assert_eq!(bring_back(&mut admin, &project).await, 204);
    let found = desk.file(&file).await;
    assert_eq!(found["state"], "read", "{found}");
    let listed = admin.get(&runs).await.json();
    let read: Vec<_> = listed.as_array().unwrap().iter().collect();
    assert_eq!(read.len(), 2);
    assert!(read.iter().all(|run| run["files"]["read"] == 1), "{listed}");
    let (reply, content) = admin.download(&format!("{file}/download")).await;
    assert_eq!(reply.status, 200);
    assert!(content == data.results);
    assert_eq!(desk.analysis().await["state"], "read");
}

#[sqlx::test(migrations = false)]
async fn only_admins_can_do_it(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let project = desk.project().await;
    let mut editor = desk.member("colleague", Role::Edit).await;
    let mut viewer = desk.member("viewer", Role::View).await;
    let mut stranger = desk.server.person("stranger").await;
    let name = json!({ "name": "Checkout" });
    let paths = [
        ("PUT", "banished", None),
        ("DELETE", "banished", None),
        ("GET", "contents", None),
        ("POST", "obliteration", Some(name)),
    ];
    for (client, seen) in [
        (&mut editor, (403, "forbidden")),
        (&mut viewer, (403, "forbidden")),
        (&mut stranger, (404, "not_found")),
    ] {
        for (method, path, body) in &paths {
            let path = format!("{project}/{path}");
            let reply = client.send(method, &path, body.clone()).await;
            is(&reply, seen.0, seen.1);
        }
    }
    assert_eq!(desk.editor.get(&project).await.status, 200);

    assert_eq!(banish(&mut desk.editor, &project).await, 204);
    for client in [&mut editor, &mut viewer, &mut stranger] {
        assert_eq!(bring_back(client, &project).await, 404);
        assert_eq!(client.get("/api/banished").await.json(), json!([]));
    }
    let id = project.rsplit('/').next().unwrap();
    let workspaces = desk.editor.get("/api/workspaces").await.json();
    let workspace = json!({ "id": workspaces[0]["id"], "name": "editor's workspace" });
    assert_eq!(
        desk.editor.get("/api/banished").await.json(),
        json!([{ "id": id, "name": "Checkout", "workspace": workspace, "days_left": 30 }])
    );
    // Someone else could wonder about the name, but it is taken until the project is gone.
    let path = format!(
        "/api/workspaces/{}/projects",
        workspaces[0]["id"].as_str().unwrap()
    );
    let body = json!({ "name": "Checkout" });
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    is(&reply, 409, "name_taken");

    // An admin of this project alone may not know its workspace.
    let mut guest = desk.server.person("guest").await;
    let operator = &desk.server.operator;
    let done = operator.set_project_role(
        "guest@example.com",
        "editor's workspace",
        "Checkout",
        Role::Admin,
    );
    done.await.unwrap();
    let banished = guest.get("/api/banished").await.json();
    assert_eq!(banished[0]["workspace"], Value::Null);
    assert_eq!(bring_back(&mut guest, &project).await, 204);
    assert_eq!(guest.get("/api/banished").await.json(), json!([]));
    assert_eq!(editor.get(&project).await.status, 200);
}

#[sqlx::test(migrations = false)]
async fn an_open_board_ends_and_comes_back_whole(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let card = desk.add_card("Slow login", "internal").await;
    let project = desk.project().await;
    let colleague = desk.member("colleague", Role::Edit).await;
    let board = format!("{}/board", desk.campaign);
    let history = format!("{board}/cards/{card}/history");
    let before = desk.editor.get(&history).await.json();
    assert!(!before.as_array().unwrap().is_empty());

    let mut page = colleague.follow(&board).await;
    let first = page.soon().await.1["board"].clone();
    // The listener may have started after the page.
    page.rest().await;
    assert_eq!(banish(&mut desk.editor, &project).await, 204);
    let end = tokio::time::timeout(Duration::from_secs(5), page.next());
    assert_eq!(end.await.unwrap(), None);
    is(&colleague.clone().get(&board).await, 404, "not_found");

    assert_eq!(bring_back(&mut desk.editor, &project).await, 204);
    let mut page = colleague.follow(&board).await;
    assert_eq!(page.soon().await.1["board"], first);
    assert_eq!(desk.editor.get(&history).await.json(), before);
}

#[sqlx::test(migrations = false)]
async fn the_numbers_are_those_of_the_project(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let project = desk.project().await;
    let contents = format!("{project}/contents");
    let empty = json!({ "runs": 1, "cards": 0, "bytes": 0 });
    assert_eq!(desk.editor.get(&contents).await.json(), empty);

    desk.upload("results.jtl", &[b'a'; 1000]).await;
    desk.add_card("For the team", "internal").await;
    desk.next_run().await;
    desk.upload("results.jtl", &[b'b'; 234]).await;
    // Counts once it is there.
    desk.announce("more.jtl", 5000).await;
    let mut other = desk.member("other", Role::Admin).await;
    desk.add_card("Only mine", "private").await;

    // Another project of the same workspace, which must not count.
    let campaign = desk.campaign.clone();
    desk.next_project("Another").await;
    desk.upload("results.jtl", &[b'c'; 777]).await;
    desk.add_card("Elsewhere", "internal").await;
    desk.campaign = campaign;

    let full = json!({ "runs": 2, "cards": 2, "bytes": 1234 });
    assert_eq!(other.get(&contents).await.json(), full);
    assert_eq!(banish(&mut desk.editor, &project).await, 204);
    assert_eq!(other.get(&contents).await.json(), full);
}
