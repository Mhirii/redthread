//! Login, tokens and rate limits, over HTTP and on a real Postgres.

use redthread_tests::{Client, PASSWORD, TestServer};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

const REFRESH: &str = "redthread_refresh";

async fn pool(options: PgPoolOptions, database: PgConnectOptions) -> PgPool {
    options.connect_with(database).await.unwrap()
}

/// Moves the last use of every session into the past.
async fn age_sessions(pool: &PgPool, interval: &str) {
    sqlx::query(
        "UPDATE sessions SET last_used_at = last_used_at - $1::text::interval,
                             expires_at = expires_at - $1::text::interval",
    )
    .bind(interval)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn logging_in_sets_two_protected_cookies(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    server.add_person("ada").await;
    let mut client = server.client();
    let reply = client.log_in(" ADA@example.com ", PASSWORD).await;
    assert_eq!((reply.status, reply.body.as_str()), (204, ""));
    let mut attributes: Vec<_> = reply
        .cookies
        .iter()
        .map(|cookie| cookie.split_once("; ").unwrap().1)
        .collect();
    attributes.sort_unstable();
    assert_eq!(
        attributes,
        [
            "HttpOnly; SameSite=Strict; Path=/api/auth/refresh; Max-Age=2592000",
            "HttpOnly; SameSite=Strict; Path=/api; Max-Age=600",
        ]
    );
    let me = client.get("/api/me").await.json();
    assert_eq!(me["email"], "ada@example.com");
}

#[sqlx::test(migrations = false)]
async fn a_wrong_email_and_a_wrong_password_look_the_same(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    server.add_person("ada").await;
    let mut client = server.client();
    let password = client.log_in("ada@example.com", "wrong password").await;
    let email = client.log_in("nobody@example.com", PASSWORD).await;
    assert_eq!(password.status, 401);
    assert_eq!(password.error(), "wrong_credentials");
    assert_eq!((email.status, &email.body), (401, &password.body));
    assert!(email.cookies.is_empty() && password.cookies.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_body_that_makes_no_sense_is_refused(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let body = serde_json::json!({ "email": "ada@example.com" });
    let reply = server
        .client()
        .send("POST", "/api/auth/login", Some(body))
        .await;
    assert_eq!(
        (reply.status, reply.error()),
        (400, "bad_request".to_owned())
    );
    let reply = server.client().log_in("a\0@example.com", "x\0").await;
    assert_eq!(reply.status, 401);
}

#[sqlx::test(migrations = false)]
async fn the_sixth_failed_login_is_refused(options: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    server.add_person("ada").await;
    let mut client = server.client();
    // A login that works doesn't count.
    assert_eq!(client.log_in("ada@example.com", PASSWORD).await.status, 204);
    for _ in 0..5 {
        let reply = client.log_in("ada@example.com", "wrong password").await;
        assert_eq!(reply.status, 401);
    }
    // Not even with the right password.
    let refused = client.log_in("Ada@Example.com", PASSWORD).await;
    assert_eq!(refused.status, 429);
    assert_eq!(refused.error(), "too_many_attempts");
    assert_eq!(refused.headers["retry-after"], "900");

    let mut elsewhere = server.client();
    elsewhere.address = "192.0.2.2".to_owned();
    let reply = elsewhere.log_in("ada@example.com", PASSWORD).await;
    assert_eq!(reply.status, 204, "another address isn't blocked");

    let pool = pool(options, database).await;
    sqlx::query("UPDATE login_attempts SET created_at = created_at - interval '15 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    let reply = client.log_in("ada@example.com", PASSWORD).await;
    assert_eq!(reply.status, 204, "it ends after 15 minutes");
}

#[sqlx::test(migrations = false)]
async fn one_address_gets_thirty_failed_logins(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let attempts = (0..40).map(|number| {
        let mut client = server.client();
        tokio::spawn(async move {
            let email = format!("nobody{number}@example.com");
            client.log_in(&email, PASSWORD).await.status
        })
    });
    let mut refused = 0;
    for attempt in attempts.collect::<Vec<_>>() {
        match attempt.await.unwrap() {
            401 => {}
            429 => refused += 1,
            other => panic!("unexpected status {other}"),
        }
    }
    assert_eq!(refused, 10, "even when they all arrive at once");
}

#[sqlx::test(migrations = false)]
async fn refreshing_replaces_the_token(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut client = server.person("ada").await;
    let first = client.cookies[REFRESH].clone();
    assert_eq!(client.refresh().await.status, 204);
    assert_ne!(client.cookies[REFRESH], first);
    assert_eq!(client.get("/api/me").await.status, 200);

    let mut nobody = server.client();
    assert_eq!(nobody.refresh().await.status, 401);
    nobody.cookies.insert(REFRESH.to_owned(), "x.y".to_owned());
    assert_eq!(nobody.refresh().await.status, 401);
}

#[sqlx::test(migrations = false)]
async fn two_tabs_refreshing_at_once_stay_logged_in(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut first: Client = server.person("ada").await;
    let mut second = first.clone();
    let (one, two) = tokio::join!(first.refresh(), second.refresh());
    assert_eq!((one.status, two.status), (204, 204));
    // Only one of them received a new refresh token. The browser keeps that one for both tabs.
    let mut sizes = [one.cookies.len(), two.cookies.len()];
    sizes.sort_unstable();
    assert_eq!(sizes, [1, 2]);
    let mut browser = if one.cookies.len() == 2 {
        first
    } else {
        second
    };
    assert_eq!(browser.refresh().await.status, 204);
}

#[sqlx::test(migrations = false)]
async fn an_old_refresh_token_revokes_the_session(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let pool = pool(options, database).await;

    // Replaced more than ten seconds ago.
    let mut owner = server.person("ada").await;
    let mut thief = owner.clone();
    assert_eq!(owner.refresh().await.status, 204);
    age_sessions(&pool, "11 seconds").await;
    assert_eq!(thief.refresh().await.status, 401);
    assert_eq!(owner.refresh().await.status, 401, "the session is over");

    // Replaced twice, even within ten seconds.
    let mut owner = server.person("grace").await;
    let mut thief = owner.clone();
    assert_eq!(owner.refresh().await.status, 204);
    assert_eq!(owner.refresh().await.status, 204);
    assert_eq!(thief.refresh().await.status, 401);
    assert_eq!(owner.refresh().await.status, 401, "the session is over");
}

#[sqlx::test(migrations = false)]
async fn a_session_ends_after_thirty_days_without_use(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let pool = pool(options, database).await;
    let mut client = server.person("ada").await;
    age_sessions(&pool, "29 days").await;
    assert_eq!(client.refresh().await.status, 204);
    age_sessions(&pool, "29 days").await;
    assert_eq!(client.refresh().await.status, 204, "each use counts again");
    age_sessions(&pool, "30 days").await;
    assert_eq!(client.refresh().await.status, 401);
}

#[sqlx::test(migrations = false)]
async fn tokens_and_passwords_are_stored_hashed(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let client = server.person("ada").await;
    let pool = pool(options, database).await;
    let (_, secret) = client.cookies[REFRESH].split_once('.').unwrap();
    let (user, session): (String, String) =
        sqlx::query_as("SELECT u::text, s::text FROM users u JOIN sessions s ON s.user_id = u.id")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(user.contains("$argon2id$") && !user.contains(PASSWORD));
    assert!(!session.contains(secret));
}
