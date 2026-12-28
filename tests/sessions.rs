//! The sessions page's side of the API, and the cleanup job's work.

use jiff::SignedDuration;
use redthread_service::WorkerJobs;
use redthread_storage::queue::Jobs;
use redthread_tests::{Client, PASSWORD, TestServer};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

async fn log_in(server: &TestServer, name: &str) -> Client {
    let mut client = server.client();
    let reply = client
        .log_in(&format!("{name}@example.com"), PASSWORD)
        .await;
    assert_eq!(reply.status, 204);
    client
}

async fn sessions(client: &mut Client) -> Vec<Value> {
    let reply = client.get("/api/sessions").await;
    assert_eq!(reply.status, 200);
    reply.json().as_array().unwrap().clone()
}

async fn current(client: &mut Client) -> String {
    let all = sessions(client).await;
    let mut current = all.iter().filter(|session| session["current"] == true);
    let id = current.next().unwrap()["id"].as_str().unwrap().to_owned();
    assert!(current.next().is_none());
    id
}

#[sqlx::test(migrations = false)]
async fn sessions_say_what_they_are(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut client = server.person("ada").await;
    log_in(&server, "ada").await;
    let all = sessions(&mut client).await;
    assert_eq!(all.len(), 2);
    for session in &all {
        assert_eq!(session["label"], "Chrome on Windows");
        assert_eq!(session["kind"], "browser");
        assert_eq!(session["state"], "active");
        for time in ["created_at", "last_used_at"] {
            assert!(session[time].as_str().unwrap().ends_with('Z'));
        }
    }
    current(&mut client).await;
}

#[sqlx::test(migrations = false)]
async fn a_revoked_session_cannot_refresh(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut client = server.person("ada").await;
    let mut other = log_in(&server, "ada").await;
    let id = current(&mut other).await;
    let reply = client.post(&format!("/api/sessions/{id}/revoke")).await;
    assert_eq!(reply.status, 204);
    assert_eq!(other.refresh().await.status, 401);
    assert_eq!(client.refresh().await.status, 204);
    // It stays on the page, marked.
    let all = sessions(&mut client).await;
    let revoked: Vec<_> = all.iter().filter(|s| s["state"] == "revoked").collect();
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0]["id"], id.as_str());
}

#[sqlx::test(migrations = false)]
async fn everything_else_can_be_logged_out(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut client = server.person("ada").await;
    let mut others = [log_in(&server, "ada").await, log_in(&server, "ada").await];
    assert_eq!(client.post("/api/sessions/revoke-others").await.status, 204);
    for other in &mut others {
        assert_eq!(other.refresh().await.status, 401);
    }
    assert_eq!(client.refresh().await.status, 204);
}

#[sqlx::test(migrations = false)]
async fn logging_out_ends_the_session(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut client = server.person("ada").await;
    let mut copy = client.clone();
    assert_eq!(client.post("/api/auth/logout").await.status, 204);
    assert!(client.cookies.is_empty());
    assert_eq!(copy.refresh().await.status, 401);
}

#[sqlx::test(migrations = false)]
async fn changing_a_password_ends_the_other_sessions(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut client = server.person("ada").await;
    let mut other = log_in(&server, "ada").await;
    let change = async |client: &mut Client, current: &str, new: &str| {
        let body = json!({ "current": current, "new": new });
        client.send("PUT", "/api/me/password", Some(body)).await
    };

    let reply = change(&mut client, "wrong password", "a new long password").await;
    assert_eq!(
        (reply.status, reply.error()),
        (422, "wrong_password".into())
    );
    let reply = change(&mut client, PASSWORD, "eleven char").await;
    assert_eq!((reply.status, reply.error()), (422, "weak_password".into()));
    assert_eq!(other.refresh().await.status, 204, "nothing changed yet");

    let reply = change(&mut client, PASSWORD, "a new long password").await;
    assert_eq!(reply.status, 204);
    assert_eq!(other.refresh().await.status, 401);
    assert_eq!(client.refresh().await.status, 204);
    let mut again = server.client();
    let reply = again.log_in("ada@example.com", PASSWORD).await;
    assert_eq!(reply.status, 401);
    let reply = again.log_in("ada@example.com", "a new long password").await;
    assert_eq!(reply.status, 204);
}

#[sqlx::test(migrations = false)]
async fn resetting_a_password_ends_every_session(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut client = server.person("ada").await;
    server
        .operator
        .reset_password("Ada@example.com", "a new long password")
        .await
        .unwrap();
    assert_eq!(client.refresh().await.status, 401);
    let reply = client
        .log_in("ada@example.com", "a new long password")
        .await;
    assert_eq!(reply.status, 204);
}

#[sqlx::test(migrations = false)]
async fn cleanup_deletes_only_what_ended_long_ago(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    server.add_person("ada").await;
    let pool = options.connect_with(database).await.unwrap();
    for (label, revoked, expires) in [
        ("active", None, "30 days"),
        ("revoked long ago", Some("-91 days"), "30 days"),
        ("revoked lately", Some("-89 days"), "30 days"),
        ("expired long ago", None, "-91 days"),
        ("expired lately", None, "-89 days"),
    ] {
        sqlx::query(
            "INSERT INTO sessions (id, user_id, label, token_hash, expires_at, revoked_at)
             SELECT gen_random_uuid(), id, $1, '', now() + $2::text::interval,
                    now() + $3::text::interval FROM users",
        )
        .bind(label)
        .bind(expires)
        .bind(revoked)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO login_attempts (address, email_hash, created_at)
         VALUES ('old', '', now() - interval '16 minutes'), ('recent', '', now())",
    )
    .execute(&pool)
    .await
    .unwrap();

    let jobs = WorkerJobs {
        session_retention: SignedDuration::from_hours(90 * 24),
        ..server.jobs()
    };
    for _ in 0..2 {
        jobs.clean_up().await.unwrap();
        let left: Vec<String> = sqlx::query_scalar("SELECT label FROM sessions ORDER BY label")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(left, ["active", "expired lately", "revoked lately"]);
        let left: Vec<String> = sqlx::query_scalar("SELECT address FROM login_attempts")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(left, ["recent"]);
    }
}

#[sqlx::test(migrations = false)]
async fn a_theme_follows_its_person(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut client = server.person("ada").await;
    let mut other = server.person("ben").await;
    let mut choose = async |theme: &str| {
        let body = json!({ "theme": theme });
        let reply = client.send("PUT", "/api/me/theme", Some(body)).await;
        reply.status
    };
    assert_eq!(choose("clean").await, 204);
    assert_eq!(choose("light").await, 400);
    let mut elsewhere = log_in(&server, "ada").await;
    assert_eq!(elsewhere.get("/api/me").await.json()["theme"], "clean");
    assert_eq!(other.get("/api/me").await.json()["theme"], "casebook");
}
