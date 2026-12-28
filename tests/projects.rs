//! Projects, campaigns and runs: who can create them and who can see them.

use redthread_core::Role;
use redthread_tests::{Client, PASSWORD, TestServer};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::task::JoinSet;
use uuid::Uuid;

/// Someone with this role on the workspace of `owner`, or none, logged in.
async fn member(server: &TestServer, name: &str, role: Option<Role>) -> Client {
    let email = format!("{name}@example.com");
    server.operator.add_user(&email, PASSWORD).await.unwrap();
    if let Some(role) = role {
        set_role(server, name, role).await;
    }
    let mut client = server.client();
    assert_eq!(client.log_in(&email, PASSWORD).await.status, 204);
    client
}

async fn set_role(server: &TestServer, name: &str, role: Role) {
    let email = format!("{name}@example.com");
    let done = server.operator.set_role(&email, "owner's workspace", role);
    done.await.unwrap();
}

async fn set_project_role(server: &TestServer, name: &str, project: &str, role: Role) {
    let email = format!("{name}@example.com");
    let done = server
        .operator
        .set_project_role(&email, "owner's workspace", project, role);
    done.await.unwrap();
}

/// Creates something and returns its ID.
async fn create(client: &mut Client, path: &str, body: Value) -> String {
    let reply = client.send("POST", path, Some(body)).await;
    assert_eq!(reply.status, 201, "{path}: {}", reply.body);
    reply.json()["id"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrations = false)]
async fn edit_creates_and_view_does_not(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let mut editor = member(&server, "editor", Some(Role::Edit)).await;
    let mut viewer = member(&server, "viewer", Some(Role::View)).await;

    let projects = format!("/api/workspaces/{workspace}/projects");
    let name = json!({ "name": "  Checkout " });
    let reply = editor.send("POST", &projects, Some(name.clone())).await;
    assert_eq!(reply.status, 201);
    let project = reply.json();
    assert_eq!(project["name"], "Checkout");
    assert_eq!(project["role"], "edit");
    assert_eq!(
        (&project["campaigns"], &project["last_run"]),
        (&json!(0), &Value::Null)
    );
    assert_eq!(
        project["workspace"],
        json!({ "id": workspace.to_string(), "name": "owner's workspace" })
    );
    let project_path = format!("/api/projects/{}", project["id"].as_str().unwrap());
    assert_eq!(editor.get(&project_path).await.json(), project);
    assert_eq!(editor.get("/api/projects").await.json(), json!([project]));

    let campaigns = format!("{project_path}/campaigns");
    let body = json!({ "name": "Spring release" });
    let campaign = create(&mut editor, &campaigns, body.clone()).await;
    let expected = json!({
        "id": campaign, "project": project["id"], "name": "Spring release", "sla": null
    });
    let campaign_path = format!("/api/campaigns/{campaign}");
    assert_eq!(editor.get(&campaign_path).await.json(), expected);
    assert_eq!(editor.get(&campaigns).await.json(), json!([expected]));

    let runs = format!("{campaign_path}/runs");
    let run = json!({ "name": "Peak hour", "kind": "stress" });
    let reply = editor.send("POST", &runs, Some(run.clone())).await;
    assert_eq!(reply.status, 201);
    let created = reply.json();
    assert_eq!(created["campaign"], campaign.as_str());
    assert_eq!(
        (&created["number"], &created["name"]),
        (&json!(1), &run["name"])
    );
    assert_eq!(created["kind"], "stress");
    let listed = json!([{ "run": created, "files": { "working": 0, "read": 0, "stopped": 0 } }]);
    assert_eq!(editor.get(&runs).await.json(), listed);
    let mut project = project;
    project["campaigns"] = json!(1);
    project["last_run"] = created["created_at"].clone();

    for (path, body) in [(&projects, name), (&campaigns, body), (&runs, run)] {
        let reply = viewer.send("POST", path, Some(body)).await;
        assert_eq!((reply.status, reply.error()), (403, "forbidden".to_owned()));
    }
    assert_eq!(editor.get("/api/projects").await.json(), json!([project]));
    let unnamed = json!({ "name": null, "kind": null });
    let newest = editor.send("POST", &runs, Some(unnamed)).await.json();
    project["last_run"] = newest["created_at"].clone();
    assert_eq!(editor.get(&project_path).await.json(), project);
    let listed = json!([listed[0], { "run": newest, "files": listed[0]["files"] }]);
    assert_eq!(editor.get(&campaigns).await.json(), json!([expected]));
    assert_eq!(editor.get(&runs).await.json(), listed);
}

#[sqlx::test(migrations = false)]
async fn a_role_on_one_project_shows_only_that_project(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let mut owner = member(&server, "editor", Some(Role::Edit)).await;
    let mut guest = member(&server, "guest", None).await;
    let projects = format!("/api/workspaces/{workspace}/projects");
    let open = create(&mut owner, &projects, json!({ "name": "Open" })).await;
    let hidden = create(&mut owner, &projects, json!({ "name": "Hidden" })).await;
    let campaigns = format!("/api/projects/{hidden}/campaigns");
    let secret = create(&mut owner, &campaigns, json!({ "name": "Secret" })).await;

    assert_eq!(guest.get("/api/projects").await.json(), json!([]));
    set_project_role(&server, "guest", "Open", Role::Edit).await;

    let expected = json!({ "id": open, "name": "Open", "role": "edit",
        "workspace": null, "campaigns": 0, "last_run": null });
    assert_eq!(guest.get("/api/projects").await.json(), json!([expected]));
    let reply = guest.get(&format!("/api/projects/{open}")).await;
    assert_eq!(reply.json(), expected);
    assert_eq!(guest.get("/api/workspaces").await.json(), json!([]));

    let name = json!({ "name": "Mine" });
    for (method, path, body) in [
        ("GET", format!("/api/workspaces/{workspace}"), None),
        ("POST", projects, Some(name.clone())),
        ("GET", format!("/api/projects/{hidden}"), None),
        ("GET", campaigns.clone(), None),
        ("POST", campaigns, Some(name.clone())),
        ("GET", format!("/api/campaigns/{secret}"), None),
        ("GET", format!("/api/campaigns/{secret}/runs"), None),
    ] {
        let reply = guest.send(method, &path, body).await;
        assert_eq!(reply.status, 404, "{method} {path}");
    }

    // Inside their project, the role works like one on the workspace.
    let path = format!("/api/projects/{open}/campaigns");
    let campaign = create(&mut guest, &path, name).await;
    let run = json!({ "name": null, "kind": null });
    create(&mut guest, &format!("/api/campaigns/{campaign}/runs"), run).await;
}

#[sqlx::test(migrations = false)]
async fn the_higher_of_the_two_roles_counts(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let mut ada = member(&server, "ada", Some(Role::Edit)).await;
    let projects = format!("/api/workspaces/{workspace}/projects");
    let project = create(&mut ada, &projects, json!({ "name": "Checkout" })).await;
    let path = format!("/api/projects/{project}");
    let campaigns = format!("{path}/campaigns");

    let roles = [Role::View, Role::Edit, Role::Admin];
    for on_workspace in roles {
        for on_project in roles {
            set_role(&server, "ada", on_workspace).await;
            set_project_role(&server, "ada", "Checkout", on_project).await;
            let higher = on_workspace.max(on_project);
            let found = ada.get(&path).await.json();
            assert_eq!(found["role"], higher.as_str());
            assert_eq!(ada.get("/api/projects").await.json(), json!([found]));
            let renamed = json!({ "name": "Checkout" });
            let rename = ada.send("PUT", &path, Some(renamed)).await.status;
            assert_eq!(rename, if higher == Role::View { 403 } else { 200 });
            let body = Some(json!({ "name": "A campaign" }));
            let status = ada.send("POST", &campaigns, body).await.status;
            let expected = if higher == Role::View { 403 } else { 201 };
            assert_eq!(status, expected, "{on_workspace:?} and {on_project:?}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_viewer_never_learns_about_runs(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let mut editor = member(&server, "editor", Some(Role::Edit)).await;
    let projects = format!("/api/workspaces/{workspace}/projects");
    let project = create(&mut editor, &projects, json!({ "name": "Checkout" })).await;
    let campaigns = format!("/api/projects/{project}/campaigns");

    let colleague = member(&server, "viewer", Some(Role::View)).await;
    // What a client has: a role on the project and none on the workspace.
    let client = member(&server, "client", None).await;
    set_project_role(&server, "client", "Checkout", Role::View).await;
    for (mut viewer, sees_workspace) in [(colleague, true), (client, false)] {
        let campaign = create(&mut editor, &campaigns, json!({ "name": "Spring" })).await;
        let runs = format!("/api/campaigns/{campaign}/runs");
        let body = json!({ "name": "MARKER", "kind": "load" });

        let mut seen = async || {
            let mut answers = Vec::new();
            for path in [
                "/api/projects".to_owned(),
                "/api/workspaces".to_owned(),
                format!("/api/workspaces/{workspace}"),
                format!("/api/projects/{project}"),
                campaigns.clone(),
                format!("/api/campaigns/{campaign}"),
                runs.clone(),
            ] {
                let reply = viewer.get(&path).await;
                let expected = if path == runs {
                    403
                } else if path.starts_with("/api/workspaces/") && !sees_workspace {
                    404
                } else {
                    200
                };
                assert_eq!(reply.status, expected, "{path}");
                answers.push(reply.body);
            }
            let reply = viewer.send("POST", &runs, Some(body.clone())).await;
            assert_eq!(reply.status, 403);
            answers.push(reply.body);
            answers
        };
        let without = seen().await;
        let run = create(&mut editor, &runs, body.clone()).await;
        create(&mut editor, &runs, body.clone()).await;
        // Byte for byte the same, so neither a name, a number nor a count can hide in them.
        assert_eq!(seen().await, without);

        for wrong in [body.clone(), json!({ "name": "", "kind": null }), json!({})] {
            let mut ask = async |id: &str| {
                let path = format!("/api/runs/{id}");
                let reply = viewer.send("PUT", &path, Some(wrong.clone())).await;
                (reply.status, reply.body)
            };
            let real = ask(&run).await;
            assert_eq!(real, ask(&Uuid::new_v4().to_string()).await, "{wrong}");
            assert!(real.0 == 404 || wrong == json!({}));
        }
    }
}

#[sqlx::test(migrations = false)]
async fn runs_created_together_get_different_numbers(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let mut editor = member(&server, "editor", Some(Role::Edit)).await;
    let projects = format!("/api/workspaces/{workspace}/projects");
    let project = create(&mut editor, &projects, json!({ "name": "Checkout" })).await;
    let campaigns = format!("/api/projects/{project}/campaigns");
    let campaign = create(&mut editor, &campaigns, json!({ "name": "Spring" })).await;
    let runs = format!("/api/campaigns/{campaign}/runs");

    let mut together = JoinSet::new();
    for _ in 0..20 {
        let (mut client, path) = (editor.clone(), runs.clone());
        together.spawn(async move {
            let body = json!({ "name": null, "kind": null });
            let reply = client.send("POST", &path, Some(body)).await;
            assert_eq!(reply.status, 201);
            reply.json()["number"].as_i64().unwrap()
        });
    }
    let mut numbers = together.join_all().await;
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=20).collect::<Vec<i64>>());

    // Each campaign counts for itself.
    let other = create(&mut editor, &campaigns, json!({ "name": "Summer" })).await;
    let body = Some(json!({ "name": null, "kind": null }));
    let path = format!("/api/campaigns/{other}/runs");
    let first = editor.send("POST", &path, body).await.json();
    assert_eq!(first["number"], 1);
}

#[sqlx::test(migrations = false)]
async fn names_are_checked_and_runs_can_be_described_later(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let mut editor = member(&server, "editor", Some(Role::Edit)).await;
    let projects = format!("/api/workspaces/{workspace}/projects");
    let project = create(&mut editor, &projects, json!({ "name": "Checkout" })).await;
    let campaigns = format!("/api/projects/{project}/campaigns");
    let campaign = create(&mut editor, &campaigns, json!({ "name": "Spring" })).await;
    let runs = format!("/api/campaigns/{campaign}/runs");
    let (project_path, campaign_path) = (
        format!("/api/projects/{project}"),
        format!("/api/campaigns/{campaign}"),
    );
    let unnamed = json!({ "name": null, "kind": null });
    let run = format!("/api/runs/{}", create(&mut editor, &runs, unnamed).await);

    let long = "x".repeat(201);
    for name in ["", "  ", "two\nlines", &long] {
        for (method, path) in [
            ("POST", &projects),
            ("POST", &campaigns),
            ("POST", &runs),
            ("PUT", &run),
            ("PUT", &project_path),
            ("PUT", &campaign_path),
        ] {
            let body = json!({ "name": name, "kind": null });
            let reply = editor.send(method, path, Some(body)).await;
            let answer = (reply.status, reply.error());
            assert_eq!(answer, (422, "bad_name".to_owned()), "{method} {path}");
        }
    }

    // A project is known by its name in its workspace. Campaigns can share one.
    let again = Some(json!({ "name": " Checkout" }));
    let reply = editor.send("POST", &projects, again.clone()).await;
    let answer = (reply.status, reply.error());
    assert_eq!(answer, (409, "name_taken".to_owned()));
    create(&mut editor, &campaigns, json!({ "name": "Spring" })).await;
    let mut other = server.person("other").await;
    let theirs = other.get("/api/workspaces").await.json();
    let path = format!(
        "/api/workspaces/{}/projects",
        theirs[0]["id"].as_str().unwrap()
    );
    assert_eq!(other.send("POST", &path, again).await.status, 201);

    let named = json!({ "name": " Peak hour ", "kind": "baseline" });
    let reply = editor.send("PUT", &run, Some(named)).await;
    assert_eq!(reply.status, 200);
    let changed = reply.json();
    assert_eq!(changed["name"], "Peak hour");
    assert_eq!(
        (&changed["number"], &changed["kind"]),
        (&json!(1), &json!("baseline"))
    );

    // Leaving a field out is a mistake, not a way to erase it.
    for incomplete in [
        json!({ "name": "Peak hour" }),
        json!({ "kind": "load" }),
        json!({ "name": "Peak hour", "kind": "soak" }),
    ] {
        let reply = editor.send("PUT", &run, Some(incomplete)).await;
        assert_eq!(
            (reply.status, reply.error()),
            (400, "bad_request".to_owned())
        );
    }
    assert_eq!(editor.get(&runs).await.json()[0]["run"], changed);
}

#[sqlx::test(migrations = false)]
async fn projects_and_campaigns_are_renamed(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let mut editor = member(&server, "editor", Some(Role::Edit)).await;
    let mut viewer = member(&server, "viewer", Some(Role::View)).await;
    let projects = format!("/api/workspaces/{workspace}/projects");
    let project = create(&mut editor, &projects, json!({ "name": "Checkout" })).await;
    create(&mut editor, &projects, json!({ "name": "Search" })).await;
    let project = format!("/api/projects/{project}");
    let campaigns = format!("{project}/campaigns");
    let campaign = create(&mut editor, &campaigns, json!({ "name": "Spring" })).await;
    let campaign = format!("/api/campaigns/{campaign}");

    for (path, list) in [(&project, "/api/projects"), (&campaign, &*campaigns)] {
        let before = editor.get(path).await.json();
        let body = json!({ "name": "  Basket " });
        let reply = viewer.send("PUT", path, Some(body.clone())).await;
        assert_eq!((reply.status, reply.error()), (403, "forbidden".to_owned()));
        let reply = editor.send("PUT", path, Some(body)).await;
        assert_eq!(reply.status, 200);
        let mut expected = before;
        expected["name"] = json!("Basket");
        assert_eq!(reply.json(), expected);
        assert_eq!(editor.get(path).await.json(), expected);
        let listed = editor.get(list).await.json();
        assert!(listed.as_array().unwrap().contains(&expected), "{listed}");
    }

    let taken = Some(json!({ "name": "Search" }));
    let reply = editor.send("PUT", &project, taken).await;
    let answer = (reply.status, reply.error());
    assert_eq!(answer, (409, "name_taken".to_owned()));
}
