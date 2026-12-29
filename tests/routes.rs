//! Every route, called without a login and then as someone from another workspace.

use redthread_api::{Access, route_list};
use redthread_service::Health;
use redthread_storage::Store;
use redthread_tests::desk::as_it_comes;
use redthread_tests::{Client, PASSWORD, TestServer};
use serde_json::{Value, json};
use sqlx::ConnectOptions;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

type Names = Vec<(String, &'static str)>;

fn closed_and_public() -> (Names, Names) {
    let named = |wanted: Access| {
        route_list()
            .into_iter()
            .filter(|(_, _, access)| *access == wanted)
            .map(|(method, path, _)| (method.to_string(), path))
            .collect()
    };
    (named(Access::LoggedIn), named(Access::Public))
}

/// Adding one needs Ahmed's approval first, see "Public routes" in docs/plans/02-login.md.
#[test]
fn the_public_routes_are_exactly_the_approved_ones() {
    let (_, public) = closed_and_public();
    let public: Vec<_> = public.iter().map(|(m, p)| (m.as_str(), *p)).collect();
    assert_eq!(
        public,
        [
            ("GET", "/healthz"),
            ("GET", "/readyz"),
            // The front end's files. Unknown paths outside the API are tested in front_end.rs.
            ("GET", "/"),
            ("GET", "/assets/{*path}"),
            ("POST", "/api/auth/login"),
            ("POST", "/api/auth/refresh"),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn closed_routes_refuse_strangers(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let (closed, _) = closed_and_public();
    assert!(!closed.is_empty());
    for (method, path) in closed {
        let path = path.replace("{id}", &Uuid::new_v4().to_string());
        let mut nobody = server.client();
        let reply = nobody.send(&method, &path, None).await;
        assert_eq!(reply.status, 401, "{method} {path} without a token");
        assert_eq!(reply.error(), "not_logged_in");

        let forged = "eyJhbGciOiJub25lIn0.eyJzdWIiOiJ4In0.".to_owned();
        nobody.cookies.insert("redthread_access".to_owned(), forged);
        let reply = nobody.send(&method, &path, None).await;
        assert_eq!(reply.status, 401, "{method} {path} with a forged token");
    }
}

/// A new closed route fails here until it says what someone from another workspace gets.
#[sqlx::test(migrations = false)]
async fn closed_routes_show_nothing_of_another_workspace(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("victim").await;
    let mut victim = server.client();
    victim.log_in("victim@example.com", PASSWORD).await;
    let sessions = victim.get("/api/sessions").await.json();
    let session = sessions[0]["id"].as_str().unwrap().to_owned();
    let name = json!({ "name": "victim's own" });
    let about_run = json!({ "name": "victim's own", "kind": "load" });
    let limits = json!({
        "default": { "average": 1, "percentiles": {}, "error_rate": null }, "overrides": {}
    });
    let yaml = json!({ "text": "default: { avg_ms: 1 }" });
    let (token, _) = victim.create_token("victim's agent", false).await;
    let mut create = async |path: String, body: &Value| {
        let reply = victim.send("POST", &path, Some(body.clone())).await;
        reply.json()["id"].as_str().unwrap().to_owned()
    };
    let project = create(format!("/api/workspaces/{workspace}/projects"), &name).await;
    let campaign = create(format!("/api/projects/{project}/campaigns"), &name).await;
    let run = create(format!("/api/campaigns/{campaign}/runs"), &about_run).await;
    let about_file =
        json!({ "name": "victim's.jtl", "size": 4, "injector": null, "settings": as_it_comes() });
    let file = create(format!("/api/runs/{run}/files"), &about_file).await;
    let fresh = server.person("intruder").await;

    for (method, path) in closed_and_public().0 {
        let mut intruder = fresh.clone();
        match (method.as_str(), path) {
            ("GET", "/api/workspaces/{id}") => {
                let real = workspace.to_string();
                same_as_unknown(&mut intruder, &method, path, &real, None).await;
            }
            ("POST", "/api/sessions/{id}/revoke") => {
                same_as_unknown(&mut intruder, &method, path, &session, None).await;
            }
            ("PUT", "/api/tokens/{id}") => {
                let body = json!({ "approve": true });
                same_as_unknown(&mut intruder, &method, path, &token, Some(&body)).await;
            }
            ("POST", "/api/tokens/{id}/revoke") => {
                same_as_unknown(&mut intruder, &method, path, &token, None).await;
            }
            ("POST", "/api/workspaces/{id}/projects") => {
                let real = workspace.to_string();
                same_as_unknown(&mut intruder, &method, path, &real, Some(&name)).await;
            }
            (
                "GET",
                "/api/projects/{id}"
                | "/api/projects/{id}/campaigns"
                | "/api/projects/{id}/releases",
            ) => {
                same_as_unknown(&mut intruder, &method, path, &project, None).await;
            }
            ("PUT" | "DELETE", "/api/projects/{id}/banished")
            | ("GET", "/api/projects/{id}/contents" | "/api/projects/{id}/obliteration") => {
                same_as_unknown(&mut intruder, &method, path, &project, None).await;
            }
            ("POST", "/api/projects/{id}/obliteration") => {
                same_as_unknown(&mut intruder, &method, path, &project, Some(&name)).await;
            }
            ("POST", "/api/projects/{id}/search") => {
                let body = json!({ "words": "victim" });
                same_as_unknown(&mut intruder, &method, path, &project, Some(&body)).await;
            }
            ("PUT", "/api/projects/{id}") | ("POST", "/api/projects/{id}/campaigns") => {
                same_as_unknown(&mut intruder, &method, path, &project, Some(&name)).await;
            }
            (
                "GET",
                "/api/campaigns/{id}" | "/api/campaigns/{id}/runs" | "/api/campaigns/{id}/to-fetch",
            ) => {
                same_as_unknown(&mut intruder, &method, path, &campaign, None).await;
            }
            ("GET", "/api/campaigns/{id}/report/unexplained") => {
                same_as_unknown(&mut intruder, &method, path, &campaign, None).await;
            }
            ("POST", "/api/campaigns/{id}/report") => {
                let body = json!({ "batch": session, "version": "client", "timezone": "UTC" });
                same_as_unknown(&mut intruder, &method, path, &campaign, Some(&body)).await;
            }
            ("GET", "/api/campaigns/{id}/report") => {
                let path = format!("{path}?version=client");
                same_as_unknown(&mut intruder, &method, &path, &campaign, None).await;
            }
            ("PUT", "/api/campaigns/{id}/report/sentences/{sentence}") => {
                let path = path.replace("{sentence}", &session);
                let body = json!({
                    "batch": session, "version": "client", "wording": { "type": "written" },
                });
                same_as_unknown(&mut intruder, &method, &path, &campaign, Some(&body)).await;
            }
            ("GET", "/api/campaigns/{id}/report.md" | "/api/campaigns/{id}/report.pptx") => {
                let path = format!("{path}?version=client&timezone=UTC");
                same_as_unknown(&mut intruder, &method, &path, &campaign, None).await;
            }
            ("PUT", "/api/campaigns/{id}") => {
                same_as_unknown(&mut intruder, &method, path, &campaign, Some(&name)).await;
            }
            ("PUT", "/api/campaigns/{id}/sla") => {
                same_as_unknown(&mut intruder, &method, path, &campaign, Some(&limits)).await;
            }
            ("POST", "/api/campaigns/{id}/sla/read") => {
                same_as_unknown(&mut intruder, &method, path, &campaign, Some(&yaml)).await;
            }
            ("POST", "/api/campaigns/{id}/runs") => {
                same_as_unknown(&mut intruder, &method, path, &campaign, Some(&about_run)).await;
            }
            ("GET", "/api/runs/{id}") => {
                same_as_unknown(&mut intruder, &method, path, &run, None).await;
            }
            ("POST", "/api/runs/{id}/files") => {
                same_as_unknown(&mut intruder, &method, path, &run, Some(&about_file)).await;
            }
            (
                "PUT" | "POST" | "GET",
                "/api/files/{id}/parts/{number}"
                | "/api/files/{id}/complete"
                | "/api/files/{id}/download",
            ) => {
                let path = path.replace("{number}", "1");
                same_as_unknown(&mut intruder, &method, &path, &file, None).await;
            }
            ("GET", "/api/runs/{id}/script" | "/api/runs/{id}/analysis") => {
                same_as_unknown(&mut intruder, &method, path, &run, None).await;
            }
            ("GET", "/api/runs/{id}/metrics") => {
                let path = format!("{path}?start=0&end=1");
                same_as_unknown(&mut intruder, &method, &path, &run, None).await;
            }
            ("PUT", "/api/runs/{id}/phases") => {
                let body = json!({ "edges": [0], "guess": [] });
                same_as_unknown(&mut intruder, &method, path, &run, Some(&body)).await;
            }
            ("DELETE", "/api/runs/{id}/phases") => {
                same_as_unknown(&mut intruder, &method, path, &run, None).await;
            }
            ("PUT", "/api/runs/{id}/script/labels") => {
                let body = json!({ "label": "Pay", "element": null });
                same_as_unknown(&mut intruder, &method, path, &run, Some(&body)).await;
            }
            ("PUT", "/api/runs/{id}/script/dependencies") => {
                let body = json!({ "dependency": session, "holds": true });
                same_as_unknown(&mut intruder, &method, path, &run, Some(&body)).await;
            }
            ("PUT", "/api/files/{id}/settings") => {
                let body =
                    json!({ "settings": as_it_comes(), "left_out": true, "main_script": false });
                same_as_unknown(&mut intruder, &method, path, &file, Some(&body)).await;
            }
            ("GET", "/api/campaigns/{id}/board") => {
                same_as_unknown(&mut intruder, &method, path, &campaign, None).await;
            }
            ("POST", "/api/campaigns/{id}/board/changes") => {
                let op =
                    json!({ "type": "add_problem", "id": session, "name": "p", "place": null });
                let body = json!({ "batch": session, "ops": [op] });
                same_as_unknown(&mut intruder, &method, path, &campaign, Some(&body)).await;
            }
            ("POST", "/api/runs/{id}/board") => {
                let body = json!({ "batch": session });
                same_as_unknown(&mut intruder, &method, path, &run, Some(&body)).await;
            }
            (
                "POST",
                "/api/campaigns/{id}/board/undo"
                | "/api/campaigns/{id}/board/redo"
                | "/api/campaigns/{id}/board/reconcile",
            ) => {
                let body = json!({ "batch": session });
                same_as_unknown(&mut intruder, &method, path, &campaign, Some(&body)).await;
            }
            (
                "GET",
                "/api/campaigns/{id}/board/cards/{card}/messages"
                | "/api/campaigns/{id}/board/cards/{card}/history"
                | "/api/campaigns/{id}/board/cards/{card}/reading",
            ) => {
                let path = path.replace("{card}", &session);
                same_as_unknown(&mut intruder, &method, &path, &campaign, None).await;
            }
            ("GET", "/api/campaigns/{id}/board/requests") => {
                same_as_unknown(&mut intruder, &method, path, &campaign, None).await;
            }
            ("POST", "/api/campaigns/{id}/board/requests") => {
                let body = json!({
                    "id": session, "kind": "ask", "card": session, "prompt": "Why?"
                });
                same_as_unknown(&mut intruder, &method, path, &campaign, Some(&body)).await;
            }
            ("POST", "/api/campaigns/{id}/board/requests/{request}/stop") => {
                let path = path.replace("{request}", &session);
                same_as_unknown(&mut intruder, &method, &path, &campaign, None).await;
            }
            ("POST", "/api/campaigns/{id}/board/cards/{card}/messages") => {
                let path = path.replace("{card}", &session);
                let body = json!({ "id": session, "body": "Why?" });
                same_as_unknown(&mut intruder, &method, &path, &campaign, Some(&body)).await;
            }
            ("PUT", "/api/runs/{id}") => {
                same_as_unknown(&mut intruder, &method, path, &run, Some(&about_run)).await;
            }
            // Only ever about the person asking.
            (
                "GET",
                "/api/me" | "/api/sessions" | "/api/workspaces" | "/api/projects" | "/api/banished",
            ) => {
                let reply = intruder.get(path).await;
                assert_eq!(reply.status, 200, "{path}");
                for secret in ["victim", &session, &token, &workspace.to_string(), &project] {
                    assert!(!reply.body.contains(secret), "{path} shows {secret}");
                }
            }
            ("POST", "/api/sessions/revoke-others") => {
                assert_eq!(intruder.post(path).await.status, 204);
            }
            ("POST", "/api/tokens") => {
                // The others share a login, which logging out ends. Only an open one gets a token.
                let mut newcomer = server.person("newcomer").await;
                let body = json!({ "name": "Mine", "public_only": false });
                assert_eq!(newcomer.send(&method, path, Some(body)).await.status, 201);
            }
            ("PUT", "/api/me/theme") => {
                let body = json!({ "theme": "clean" });
                assert_eq!(intruder.send(&method, path, Some(body)).await.status, 204);
                assert_eq!(victim.get("/api/me").await.json()["theme"], "casebook");
            }
            ("PUT", "/api/me/password") => {
                let body = json!({
                    "current": PASSWORD, "new": "another long password"
                });
                assert_eq!(intruder.send(&method, path, Some(body)).await.status, 204);
            }
            ("POST", "/api/auth/logout") => {
                assert_eq!(intruder.post(path).await.status, 204);
            }
            _ => panic!("{method} {path} isn't tested from another workspace"),
        }
        assert_eq!(victim.refresh().await.status, 204, "{path} hurt the victim");
    }
    let mut again = server.client();
    let reply = again.log_in("victim@example.com", PASSWORD).await;
    assert_eq!(reply.status, 204, "the victim's password still works");
}

async fn same_as_unknown(
    client: &mut Client,
    method: &str,
    path: &str,
    real: &str,
    body: Option<&Value>,
) {
    let mut ask = async |id: &str| {
        let path = path.replace("{id}", id);
        let reply = client.send(method, &path, body.cloned()).await;
        (reply.status, reply.body)
    };
    let found = ask(real).await;
    assert_eq!(found.0, 404, "{method} {path}");
    assert_eq!(found, ask(&Uuid::new_v4().to_string()).await);
    assert_eq!(found, ask("not-an-id").await);
}

#[sqlx::test(migrations = false)]
async fn a_change_from_another_site_is_refused(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let person = server.person("ada").await;
    for origin in [
        None,
        Some("null"),
        Some("https://evil.example.com"),
        Some("http://test.localhost"),
    ] {
        let mut elsewhere = person.clone();
        elsewhere.origin = origin.map(str::to_owned);
        for (method, path, _) in route_list() {
            let changes = method != "GET";
            let path = path.replace("{id}", &Uuid::new_v4().to_string());
            let reply = elsewhere.send(method.as_str(), &path, None).await;
            assert_eq!(
                changes,
                reply.status == 403 && reply.error() == "other_site",
                "{method} {path} from {origin:?}: {}",
                reply.status
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn unknown_paths_answer_404(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    for path in ["/api/nothing", "/api/health", "/mcp"] {
        let reply = server.client().get(path).await;
        assert_eq!((reply.status, reply.error()), (404, "not_found".to_owned()));
    }
}

#[sqlx::test(migrations = false)]
async fn ready_means_migrated(options: PgPoolOptions, database: PgConnectOptions) {
    let store = Store::connect(database.to_url_lossy().as_str(), 2)
        .await
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut client = Client::new(listener.local_addr().unwrap());
    let router = redthread_api::worker(Health::new(store.clone()));
    tokio::spawn(redthread_api::serve(
        listener,
        router,
        std::future::pending(),
    ));

    assert_eq!(client.get("/healthz").await.status, 200);
    assert_eq!(client.get("/readyz").await.status, 503);
    store.migrate().await.unwrap();
    let reply = client.get("/readyz").await;
    assert_eq!((reply.status, reply.body.as_str()), (200, ""));

    // A newer version has added a migration: this one still starts and works.
    let pool = options.connect_with(database).await.unwrap();
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES (9999, 'from the future', true, '', 0)",
    )
    .execute(&pool)
    .await
    .unwrap();
    store.migrate().await.unwrap();
    assert_eq!(client.get("/readyz").await.status, 200);
    assert_eq!(client.get("/api/me").await.status, 404);
}
