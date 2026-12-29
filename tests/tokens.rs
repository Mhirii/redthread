//! The tokens of AI agents: how a person makes and revokes them, and what they can't do.

use jiff::SignedDuration;
use redthread_api::{Access, route_list, token_routes};
use redthread_core::{Actor, DependencyId, Role, RunId, SessionId, TokenId, UserId};
use redthread_service::{ServiceError, Step, WorkerJobs};
use redthread_storage::queue::Jobs;
use redthread_tests::{Client, PASSWORD, TestServer};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

async fn tokens(person: &mut Client) -> Vec<Value> {
    let all = person.get("/api/sessions").await.json();
    let all = all.as_array().unwrap().iter();
    all.filter(|one| one["kind"] == "token").cloned().collect()
}

#[sqlx::test(migrations = false)]
async fn a_token_is_shown_once_and_works_until_revoked(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let mut ada = server.person("ada").await;
    let (id, token) = ada.create_token("  Laptop ", false).await;
    let list = ada.get("/api/sessions").await;
    assert!(!list.body.contains(&token));
    let [row] = tokens(&mut ada).await.try_into().unwrap();
    let wanted = json!({
        "id": id, "label": "Laptop", "kind": "token", "state": "active", "current": false,
        "created_at": row["created_at"], "last_used_at": null,
        "approve": false, "public_only": false,
    });
    assert_eq!(row, wanted);

    // Nothing in the row is the token, or a part of it.
    let pool = options.connect_with(database).await.unwrap();
    let stored: String = sqlx::query_scalar("SELECT mcp_tokens::text FROM mcp_tokens")
        .fetch_one(&pool)
        .await
        .unwrap();
    let secret = token.strip_prefix("redthread_").unwrap();
    assert_eq!(secret.len(), 64);
    assert!(!stored.contains(&secret[..16]), "{stored}");

    let mut agent = Client::agent(server.address, &token);
    assert_eq!(agent.get("/api/projects").await.status, 200);
    assert!(tokens(&mut ada).await[0]["last_used_at"].is_string());

    let path = format!("/api/tokens/{id}");
    for approve in [true, false] {
        let body = json!({ "approve": approve });
        assert_eq!(ada.send("PUT", &path, Some(body)).await.status, 204);
        assert_eq!(tokens(&mut ada).await[0]["approve"], approve);
    }
    assert_eq!(ada.post(&format!("{path}/revoke")).await.status, 204);
    let reply = agent.get("/api/projects").await;
    assert_eq!(
        (reply.status, reply.error()),
        (401, "not_logged_in".to_owned())
    );
    // It stays on the page, marked, and can't be changed any more.
    assert_eq!(tokens(&mut ada).await[0]["state"], "revoked");
    let body = json!({ "approve": true });
    assert_eq!(ada.send("PUT", &path, Some(body)).await.status, 404);
}

/// With the cookies of the same person beside it, which must not count.
#[sqlx::test(migrations = false)]
async fn a_token_gets_nowhere_but_where_it_may(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut ada = server.person("ada").await;
    let (id, token) = ada.create_token("Laptop", false).await;
    let mut agent = ada.clone();
    agent.token = Some(token);
    let marked = token_routes();
    let mut refused = 0;
    for (method, path, access) in route_list() {
        if marked.contains(&(method.clone(), path)) || (access == Access::Public && method == "GET")
        {
            continue;
        }
        let path = path.replace("{id}", &id);
        let reply = agent.send(method.as_str(), &path, None).await;
        assert_eq!(
            (reply.status, reply.error()),
            (403, "forbidden".to_owned()),
            "{method} {path}"
        );
        assert_eq!(reply.cookies, Vec::<String>::new(), "{method} {path}");
        refused += 1;
    }
    assert!(refused > 40, "{refused}");
    assert_eq!(ada.refresh().await.status, 204, "nothing was logged out");

    // On a route that takes tokens, a wrong one isn't replaced by the cookie.
    for wrong in ["Bearer redthread_0", "Bearer", "Basic YTpi", ""] {
        let mut agent = ada.clone();
        agent.headers = vec![("Authorization".to_owned(), wrong.to_owned())];
        assert_eq!(agent.get("/api/projects").await.status, 401, "{wrong:?}");
    }
}

/// The routes above refuse it first, and tools don't go through them.
#[sqlx::test(migrations = false)]
async fn what_only_a_person_may_do_refuses_a_token(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut ada = server.person("ada").await;
    let (id, token) = ada.create_token("Laptop", false).await;
    let me = ada.get("/api/me").await.json()["id"].clone();
    let me: UserId = serde_json::from_value(me).unwrap();
    let id: TokenId = id.parse().unwrap();
    let service = &server.service;
    let agent = service.authenticate_token(&token).await.unwrap();
    let wanted = Actor::Agent {
        name: "Laptop".to_owned(),
        model: None,
        on_behalf_of: me,
    };
    assert_eq!(agent.actor(), wanted);
    let new = "another long password";
    let (run, dependency) = (RunId(1), DependencyId(1));
    let (campaign, batch) = (Uuid::new_v4().to_string(), Uuid::new_v4().to_string());
    let project = Uuid::new_v4().to_string().parse().unwrap();
    let (campaign, batch) = (campaign.parse().unwrap(), batch.parse().unwrap());
    let refused = [
        service.sessions(&agent).await.map(drop),
        service.revoke_session(&agent, SessionId(1)).await,
        service.revoke_other_sessions(&agent).await,
        service.log_out(&agent).await,
        service.change_password(&agent, PASSWORD, new).await,
        service.tokens(&agent).await.map(drop),
        service.create_token(&agent, "Mine", false).await.map(drop),
        service.let_token_approve(&agent, id, true).await,
        service.revoke_token(&agent, id).await,
        service.choose_label(&agent, run, "Pay", None).await,
        service
            .answer_dependency(&agent, run, dependency, None)
            .await,
        service
            .step_on_board(&agent, campaign, batch, Step::Undo)
            .await
            .map(drop),
        service.rename_project(&agent, project, "P").await.map(drop),
    ];
    for (at, answer) in refused.into_iter().enumerate() {
        assert!(matches!(answer, Err(ServiceError::Forbidden)), "{at}");
    }
}

/// A new route that takes tokens fails here until it says what both get.
#[sqlx::test(migrations = false)]
async fn a_public_only_token_gets_what_a_client_gets(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("ada").await;
    let mut ada = server.client();
    ada.log_in("ada@example.com", PASSWORD).await;
    let path = format!("/api/workspaces/{workspace}/projects");
    let project = ada
        .send("POST", &path, Some(json!({ "name": "Webshop" })))
        .await;
    let project = project.json()["id"].as_str().unwrap().to_owned();
    let path = format!("/api/projects/{project}/campaigns");
    let campaign = ada.send("POST", &path, Some(json!({ "name": "Q3" }))).await;
    let campaign = campaign.json()["id"].as_str().unwrap().to_owned();
    let path = format!("/api/campaigns/{campaign}/runs");
    let run = json!({ "name": null, "kind": null });
    assert_eq!(ada.send("POST", &path, Some(run)).await.status, 201);

    let operator = &server.operator;
    operator
        .add_user("client@example.com", PASSWORD)
        .await
        .unwrap();
    operator
        .set_role("client@example.com", "ada's workspace", Role::View)
        .await
        .unwrap();
    let mut client = server.client();
    client.log_in("client@example.com", PASSWORD).await;
    let (_, all) = ada.create_token("Laptop", false).await;
    let (_, public) = ada.create_token("Report writer", true).await;
    let [mut all, mut public] = [all, public].map(|it| Client::agent(server.address, &it));

    for (method, path) in token_routes() {
        match (method.as_str(), path) {
            ("GET", "/api/projects") => {
                let seen = client.get(path).await;
                assert_eq!(seen.json()[0]["role"], "view");
                assert_eq!(public.get(path).await.body, seen.body);
                assert_eq!(all.get(path).await.body, ada.get(path).await.body);
                assert_ne!(ada.get(path).await.body, seen.body);
            }
            // Each tool is, in `every_tool_keeps_what_is_hidden` of leaks.rs.
            ("POST", "/mcp") => {}
            // Whoever may not upload gets "not found", see files.rs and setup.rs.
            ("PUT", "/api/files/{id}/parts/{number}") | ("POST", "/api/files/{id}/complete") => {}
            // Whoever may not edit gets no report.
            ("GET", "/api/campaigns/{id}/report.md" | "/api/campaigns/{id}/report.pptx") => {
                let path = path.replace("{id}", &campaign);
                let path = format!("{path}?version=client&timezone=UTC");
                assert!([403, 404].contains(&public.get(&path).await.status));
                assert_eq!(all.get(&path).await.status, 200);
            }
            _ => panic!("{method} {path} isn't tested with a token for public things"),
        }
    }
    // The roles behind all other routes and tools.
    let token = public.token.clone().unwrap();
    let agent = server.service.authenticate_token(&token).await.unwrap();
    let found = server.service.workspaces(&agent).await.unwrap();
    assert_eq!(found[0].role, Role::View);
    let made = server.service.create_project(&agent, workspace, "P").await;
    assert!(matches!(made, Err(ServiceError::Forbidden)));
    let runs = server.service.runs(&agent, campaign.parse().unwrap()).await;
    assert!(matches!(runs, Err(ServiceError::Forbidden)));
}

#[sqlx::test(migrations = false)]
async fn what_ends_the_sessions_ends_the_tokens(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut ada = server.person("ada").await;
    let mut bob = server.person("bob").await;
    let (_, token) = bob.create_token("Bob's", false).await;
    let mut bobs = Client::agent(server.address, &token);
    let new = "a new long password";
    for way in ["everywhere", "password", "reset"] {
        let (_, token) = ada.create_token(way, false).await;
        let mut agent = Client::agent(server.address, &token);
        assert_eq!(agent.get("/api/projects").await.status, 200);
        match way {
            "everywhere" => {
                assert_eq!(ada.post("/api/sessions/revoke-others").await.status, 204);
            }
            "password" => {
                let body = json!({ "current": PASSWORD, "new": new });
                let reply = ada.send("PUT", "/api/me/password", Some(body)).await;
                assert_eq!(reply.status, 204);
            }
            _ => {
                let reset = server.operator.reset_password("ada@example.com", new);
                reset.await.unwrap();
            }
        }
        assert_eq!(agent.get("/api/projects").await.status, 401, "{way}");
    }
    assert_eq!(bobs.get("/api/projects").await.status, 200);

    // The reset ended this session too. Its access token still works for some minutes, but makes
    // nothing that lasts.
    assert_eq!(ada.get("/api/me").await.status, 200);
    let body = json!({ "name": "Late", "public_only": false });
    let reply = ada.send("POST", "/api/tokens", Some(body)).await;
    assert_eq!(
        (reply.status, reply.error()),
        (401, "not_logged_in".to_owned())
    );
}

#[sqlx::test(migrations = false)]
async fn cleanup_deletes_tokens_revoked_long_ago(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    server.add_person("ada").await;
    let pool = options.connect_with(database).await.unwrap();
    for (name, revoked) in [
        ("active", None),
        ("revoked lately", Some("-89 days")),
        ("revoked long ago", Some("-91 days")),
    ] {
        sqlx::query(
            "INSERT INTO mcp_tokens (id, user_id, name, token_hash, public_only, created_at,
                 revoked_at)
             SELECT gen_random_uuid(), id, $1, $1::bytea, false, now() - interval '1 year',
                 now() + $2::text::interval FROM users",
        )
        .bind(name)
        .bind(revoked)
        .execute(&pool)
        .await
        .unwrap();
    }
    let jobs = WorkerJobs {
        session_retention: SignedDuration::from_hours(90 * 24),
        ..server.jobs()
    };
    jobs.clean_up().await.unwrap();
    let left: Vec<String> = sqlx::query_scalar("SELECT name FROM mcp_tokens ORDER BY name")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(left, ["active", "revoked lately"]);
}
