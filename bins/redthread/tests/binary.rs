//! The real binary, as separate processes on a real Postgres.
#![allow(clippy::unwrap_used, reason = "test helpers")]

mod collector;

use std::process::Stdio;
use std::time::Duration;

use collector::Collector;
use redthread_tests::{Client, JWT_KEY, PASSWORD, PUBLIC_URL, desk};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions, PgPool};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::{sleep, timeout};

const PATIENCE: Duration = Duration::from_secs(30);

fn redthread(database: &PgConnectOptions, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_redthread"));
    command
        .args(arguments)
        .env_clear()
        .env("DATABASE_URL", database.to_url_lossy().as_str())
        .env("API_PORT", "0")
        // Nothing listens there. The tests that need a storage set their own.
        .env("S3_ENDPOINT", "http://127.0.0.1:9")
        .env("S3_BUCKET", "marked-bucket")
        .env("S3_ACCESS_KEY_ID", "marked-access")
        .env("S3_SECRET_ACCESS_KEY", "marked-secret")
        .kill_on_drop(true);
    command
}

/// Runs a command to its end, with a password on its standard input.
async fn manage(database: &PgConnectOptions, arguments: &[&str], password: &str) -> (bool, String) {
    let mut child = redthread(database, arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // A command that needs no password may be gone already.
    let _ = stdin.write_all(format!("{password}\n").as_bytes()).await;
    drop(stdin);
    let output = child.wait_with_output().await.unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.success(), String::from_utf8(text).unwrap())
}

async fn must(database: &PgConnectOptions, arguments: &[&str], password: &str) {
    let (done, text) = manage(database, arguments, password).await;
    assert!(done, "{arguments:?}: {text}");
}

async fn add_ada(database: &PgConnectOptions) {
    must(database, &["workspace", "create", "Team"], "").await;
    must(database, &["user", "add", "ada@example.com"], PASSWORD).await;
    must(
        database,
        &["user", "set-role", "ada@example.com", "Team", "admin"],
        "",
    )
    .await;
}

struct Running {
    child: Child,
    lines: UnboundedReceiver<String>,
    log: String,
    client: Client,
}

impl Running {
    async fn start(database: &PgConnectOptions, mode: &str, settings: &[(&str, &str)]) -> Running {
        let mut command = redthread(database, &[mode]);
        if mode != "worker" {
            command
                .env("PUBLIC_URL", PUBLIC_URL)
                .env("JWT_KEY", JWT_KEY);
        }
        let mut child = command
            .envs(settings.iter().copied())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
        let (sender, mut lines) = unbounded_channel();
        tokio::spawn(async move {
            while let Ok(Some(line)) = output.next_line().await {
                let _ = sender.send(line);
            }
        });
        let mut log = String::new();
        let address = loop {
            let line = timeout(PATIENCE, lines.recv()).await.unwrap();
            let line = line.unwrap_or_else(|| panic!("{mode} stopped early:\n{log}"));
            log += &format!("{line}\n");
            let entry: serde_json::Value = serde_json::from_str(&line).unwrap();
            if entry["message"] == "listening" {
                break entry["address"].as_str().unwrap().parse().unwrap();
            }
        };
        Running {
            child,
            lines,
            log,
            client: Client::new(address),
        }
    }

    async fn logs(&mut self, message: &str) {
        while !self.log.contains(message) {
            let line = timeout(PATIENCE, self.lines.recv()).await.unwrap().unwrap();
            self.log += &format!("{line}\n");
        }
    }

    /// Asks it to stop, checks that it ends well, and returns everything it logged.
    async fn stop(mut self) -> String {
        let id = self.child.id().unwrap().to_string();
        let sent = Command::new("kill").arg(&id).status().await.unwrap();
        assert!(sent.success());
        let status = timeout(PATIENCE, self.child.wait()).await.unwrap().unwrap();
        while let Some(line) = self.lines.recv().await {
            self.log += &format!("{line}\n");
        }
        assert!(status.success(), "{status}:\n{}", self.log);
        self.log
    }
}

async fn eventually(what: &str, mut check: impl AsyncFnMut() -> bool) {
    let waited = timeout(PATIENCE, async {
        while !check().await {
            sleep(Duration::from_millis(50)).await;
        }
    });
    assert!(waited.await.is_ok(), "never happened: {what}");
}

async fn count(pool: &PgPool, query: &'static str) -> i64 {
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn all_three_modes_start_answer_and_stop(_: PgPoolOptions, database: PgConnectOptions) {
    for (mode, me) in [("server", 401), ("worker", 404), ("all", 401)] {
        let mut running = Running::start(&database, mode, &[]).await;
        assert_eq!(running.client.get("/healthz").await.status, 200, "{mode}");
        assert_eq!(running.client.get("/readyz").await.status, 200, "{mode}");
        assert_eq!(running.client.get("/api/me").await.status, me, "{mode}");
        running.stop().await;
    }
}

#[sqlx::test(migrations = false)]
async fn a_replaced_line_that_is_wrong_is_logged_by_name_only(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let file = std::env::temp_dir().join(format!("redthread-text-{}.json", std::process::id()));
    std::fs::write(
        &file,
        r#"{"sessions.revokeName": "the words", "login.gone": "the words", "Not the words": "login.title", "login.title": "the words"}"#,
    )
    .unwrap();
    let settings = [("TEXT_FILE", file.to_str().unwrap())];
    let log = Running::start(&database, "server", &settings)
        .await
        .stop()
        .await;
    std::fs::remove_file(&file).unwrap();
    assert!(log.contains("sessions.revokeName"), "{log}");
    assert!(log.contains("its words in braces differ"), "{log}");
    assert!(log.contains("login.gone"), "{log}");
    assert!(log.contains("(not a name)"), "{log}");
    assert!(!log.contains("Not the words"), "{log}");
    assert!(!log.contains("login.title"), "{log}");
    assert!(!log.contains("the words"), "{log}");
}

#[sqlx::test(migrations = false)]
async fn a_mistake_in_the_settings_is_explained(_: PgPoolOptions, database: PgConnectOptions) {
    for (name, value, reason) in [
        ("JWT_KEY", "short", "at least 32 characters"),
        (
            "PUBLIC_URL",
            "http://red.example.com",
            "plain HTTP only works",
        ),
        ("TEXT_FILE", "/nowhere/text.json", "can't be read"),
        ("S3_ENDPOINT", "s3.example.com", "must look like https://"),
        ("TEXT_FILE", "Cargo.toml", "isn't valid JSON"),
    ] {
        let output = redthread(&database, &["server"])
            .env("PUBLIC_URL", PUBLIC_URL)
            .env("JWT_KEY", JWT_KEY)
            .env(name, value)
            .output()
            .await
            .unwrap();
        assert!(!output.status.success());
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.contains(name) && text.contains(reason), "{text}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_commands_create_an_admin_on_an_empty_database(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    add_ada(&database).await;
    for (arguments, password, reason) in [
        (&["workspace", "create", "Team"][..], "", "taken"),
        (&["user", "add", "ADA@example.com"], PASSWORD, "already"),
        (
            &["user", "add", "bob@example.com"],
            "too short",
            "at least 12",
        ),
        (&["user", "add", "bob"], PASSWORD, "email address"),
        (
            &["user", "set-role", "bob@example.com", "Team", "view"],
            "",
            "no user",
        ),
        (
            &["user", "set-role", "ada@example.com", "Other", "view"],
            "",
            "no workspace",
        ),
        (
            &["user", "set-role", "ada@example.com", "Team", "owner"],
            "",
            "view, edit or admin",
        ),
        (
            &[
                "user",
                "set-role",
                "ada@example.com",
                "Team",
                "view",
                "--project",
                "Checkout",
            ],
            "",
            "no project",
        ),
    ] {
        let (done, text) = manage(&database, arguments, password).await;
        assert!(!done && text.contains(reason), "{arguments:?}: {text}");
    }

    let mut server = Running::start(&database, "server", &[]).await;
    let client = &mut server.client;
    assert_eq!(client.log_in("ada@example.com", PASSWORD).await.status, 204);
    let workspaces = client.get("/api/workspaces").await.json();
    assert_eq!(workspaces[0]["name"], "Team");
    assert_eq!(workspaces[0]["role"], "admin");

    let new = "a new long password";
    must(
        &database,
        &["user", "reset-password", "ada@example.com"],
        new,
    )
    .await;
    assert_eq!(client.refresh().await.status, 401);
    assert_eq!(client.log_in("ada@example.com", new).await.status, 204);
    server.stop().await;
}

#[sqlx::test(migrations = false)]
async fn two_servers_work_as_one(_: PgPoolOptions, database: PgConnectOptions) {
    // Both start on an empty database, so both try to migrate it.
    let (mut one, mut two) = tokio::join!(
        Running::start(&database, "all", &[]),
        Running::start(&database, "all", &[]),
    );
    add_ada(&database).await;
    assert_eq!(
        one.client.log_in("ada@example.com", PASSWORD).await.status,
        204
    );
    two.client.cookies = one.client.cookies.clone();
    assert_eq!(two.client.get("/api/me").await.status, 200);
    assert_eq!(two.client.refresh().await.status, 204);

    for attempt in 0..5 {
        let server = if attempt % 2 == 0 { &mut one } else { &mut two };
        let reply = server.client.log_in("ada@example.com", "wrong").await;
        assert_eq!(reply.status, 401);
    }
    for server in [&mut one, &mut two] {
        let reply = server.client.log_in("ada@example.com", PASSWORD).await;
        assert_eq!(reply.status, 429);
    }
    tokio::join!(one.stop(), two.stop());
}

#[sqlx::test(migrations = false)]
async fn a_killed_workers_job_is_finished_by_another(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let settings = [("WORKER_RECOVERY_SECONDS", "5")];
    let mut first = Running::start(&database, "worker", &settings).await;
    add_ada(&database).await;
    let pool = options.connect_with(database.clone()).await.unwrap();
    sqlx::query(
        "INSERT INTO sessions (id, user_id, label, token_hash, expires_at)
         SELECT gen_random_uuid(), id, days::text, '', now() - days * interval '1 day'
         FROM users, unnest(ARRAY[5, 20]) AS days",
    )
    .execute(&pool)
    .await
    .unwrap();

    // The job can't finish while this transaction holds the table.
    let mut held = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE sessions IN SHARE MODE")
        .execute(&mut *held)
        .await
        .unwrap();
    // Only then are the queue's own tables complete.
    first.logs("worker started").await;
    sqlx::query("SELECT graphile_worker.add_job('clean_up', '{}')")
        .execute(&pool)
        .await
        .unwrap();
    let locked = "SELECT count(*) FROM graphile_worker._private_jobs WHERE locked_by IS NOT NULL";
    eventually("the first worker takes the job", async || {
        count(&pool, locked).await == 1
    })
    .await;
    first.child.kill().await.unwrap();
    held.rollback().await.unwrap();
    assert_eq!(count(&pool, "SELECT count(*) FROM sessions").await, 2);

    let settings = [settings[0], ("SESSION_RETENTION_DAYS", "10")];
    let second = Running::start(&database, "worker", &settings).await;
    eventually("the second worker finishes it", async || {
        count(&pool, "SELECT count(*) FROM sessions WHERE label = '20'").await == 0
            && count(&pool, "SELECT count(*) FROM graphile_worker._private_jobs").await == 0
    })
    .await;
    let kept = count(&pool, "SELECT count(*) FROM sessions WHERE label = '5'").await;
    assert_eq!(kept, 1, "the period comes from the settings");
    let hourly = "SELECT count(*) FROM graphile_worker._private_known_crontabs
                  WHERE identifier = 'clean_up'";
    assert_eq!(count(&pool, hourly).await, 1);
    let log = second.stop().await;
    assert!(log.contains("job done"), "{log}");
}

#[sqlx::test(migrations = false)]
async fn losing_postgres_stops_neither_the_server_nor_the_worker(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut running = Running::start(&database, "all", &[]).await;
    add_ada(&database).await;
    running.logs("worker started").await;

    // From another database, since this one will refuse everybody.
    let name = database.get_database().unwrap().to_owned();
    let elsewhere = options
        .connect_with(database.clone().database("postgres"))
        .await
        .unwrap();
    let allow = async |allowed: bool| {
        let sql = format!("ALTER DATABASE \"{name}\" ALLOW_CONNECTIONS {allowed}");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&elsewhere)
            .await
            .unwrap();
    };
    allow(false).await;
    sqlx::query("SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = $1")
        .bind(&name)
        .execute(&elsewhere)
        .await
        .unwrap();
    running.logs("the worker stopped").await;
    assert_eq!(running.client.get("/healthz").await.status, 200);
    assert_eq!(running.client.get("/readyz").await.status, 503);

    allow(true).await;
    let pool = PgPool::connect_with(database).await.unwrap();
    sqlx::query("SELECT graphile_worker.add_job('clean_up', '{}')")
        .execute(&pool)
        .await
        .unwrap();
    running.logs("job done").await;
    let reply = running.client.log_in("ada@example.com", PASSWORD).await;
    assert_eq!(reply.status, 204);
    pool.close().await;
    running.stop().await;
}

#[sqlx::test(migrations = false)]
async fn telemetry_holds_no_secrets(_: PgPoolOptions, database: PgConnectOptions) {
    let collector = Collector::start().await;
    let settings = [(
        "OTEL_EXPORTER_OTLP_ENDPOINT",
        &*format!("http://{}", collector.address),
    )];
    let mut server = Running::start(&database, "all", &settings).await;
    let (email, password) = ("marked-email@example.com", "marked-password-1");
    must(&database, &["user", "add", email], password).await;

    let client = &mut server.client;
    client.log_in("marked-stranger@example.com", password).await;
    client.log_in(email, "marked-wrong-password").await;
    assert_eq!(client.log_in(email, password).await.status, 204);
    let mut secrets: Vec<String> = client.cookies.values().cloned().collect();
    assert_eq!(client.refresh().await.status, 204);
    secrets.extend(client.cookies.values().cloned());
    client.get("/api/me").await;
    client.get("/api/sessions").await;
    client.get("/api/marked-path?marked-query").await;
    let body = serde_json::json!({ "current": password, "new": "marked-password-2" });
    let reply = client.send("PUT", "/api/me/password", Some(body)).await;
    assert_eq!(reply.status, 204);
    client.post("/api/auth/logout").await;

    let log = server.stop().await;
    let sent = collector.received();
    // One text that only a trace, a metric and a log hold.
    for mark in [
        "POST /api/auth/login",
        "http.server.request.duration",
        "request done",
    ] {
        assert!(sent.contains(mark), "the collector never received {mark}");
    }
    for (place, text) in [("the log", &log), ("the telemetry", &sent)] {
        // Proves that the text was really read.
        assert!(text.contains("/api/auth/login"), "no route in {place}");
        assert!(!text.contains("marked-"), "{place} holds marked text");
        for secret in &secrets {
            let secret = secret.rsplit('.').next().unwrap();
            assert!(!text.contains(secret), "{place} holds a token");
        }
    }
    assert!(!log.contains("\"ERROR\""), "{log}");
    let requests = log.lines().filter(|line| line.contains("request done"));
    for line in requests {
        let entry: serde_json::Value = serde_json::from_str(line).unwrap();
        let trace = entry["span"]["trace_id"].as_str().unwrap();
        assert!(trace.len() == 32 && trace.contains(|c| c != '0'), "{line}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_command_gives_a_role_on_one_project(_: PgPoolOptions, database: PgConnectOptions) {
    add_ada(&database).await;
    must(&database, &["user", "add", "bob@example.com"], PASSWORD).await;
    let mut server = Running::start(&database, "server", &[]).await;
    let client = &mut server.client;
    client.log_in("ada@example.com", PASSWORD).await;
    let team = client.get("/api/workspaces").await.json();
    let projects = format!(
        "/api/workspaces/{}/projects",
        team[0]["id"].as_str().unwrap()
    );
    let body = serde_json::json!({ "name": "Checkout" });
    assert_eq!(client.send("POST", &projects, Some(body)).await.status, 201);

    client.log_in("bob@example.com", PASSWORD).await;
    assert_eq!(client.get("/api/projects").await.body, "[]");
    let command = [
        "user",
        "set-role",
        "bob@example.com",
        "Team",
        "edit",
        "--project",
        "Checkout",
    ];
    must(&database, &command, "").await;
    let found = client.get("/api/projects").await.json();
    assert_eq!(found[0]["name"], "Checkout");
    assert_eq!(found[0]["role"], "edit");
    assert_eq!(client.get("/api/workspaces").await.body, "[]");
    server.stop().await;
}

/// A file whose name, injector and content are marked, sent through two servers in turn.
#[sqlx::test(migrations = false)]
#[ignore = "needs an S3 storage: node scripts/storage.mjs"]
async fn a_file_goes_through_two_servers_and_s3(_: PgPoolOptions, database: PgConnectOptions) {
    let collector = Collector::start().await;
    let otlp = format!("http://{}", collector.address);
    let names = [
        "S3_ENDPOINT",
        "S3_BUCKET",
        "S3_ACCESS_KEY_ID",
        "S3_SECRET_ACCESS_KEY",
    ];
    let storage = names.map(|name| (name, std::env::var(name).unwrap()));
    let mut settings: Vec<(&str, &str)> = storage
        .iter()
        .map(|(name, value)| (*name, &**value))
        .collect();
    settings.push(("OTEL_EXPORTER_OTLP_ENDPOINT", &otlp));
    let mut one = Running::start(&database, "server", &settings).await;
    let mut two = Running::start(&database, "server", &settings).await;
    add_ada(&database).await;
    for client in [&mut one.client, &mut two.client] {
        assert_eq!(client.log_in("ada@example.com", PASSWORD).await.status, 204);
    }

    let workspaces = one.client.get("/api/workspaces").await.json();
    let workspace = workspaces[0]["id"].as_str().unwrap();
    let mut parent = format!("/api/workspaces/{workspace}/projects");
    for (kind, body) in [
        ("projects", serde_json::json!({ "name": "Shop" })),
        ("campaigns", serde_json::json!({ "name": "Spring" })),
        ("runs", serde_json::json!({ "name": null, "kind": null })),
    ] {
        let made = one.client.send("POST", &parent, Some(body)).await;
        let id = made.json()["id"].as_str().unwrap().to_owned();
        let next = match kind {
            "projects" => "campaigns",
            "campaigns" => "runs",
            _ => "files",
        };
        parent = format!("/api/{kind}/{id}/{next}");
    }

    let part = 8 * 1024 * 1024;
    let content: Vec<u8> = b"<html>marked-content"
        .iter()
        .copied()
        .cycle()
        .take(2 * part + 77)
        .collect();
    let about = serde_json::json!({ "name": "marked-name.jtl", "size": content.len(), "injector": "marked-injector", "settings": desk::as_it_comes() });
    let file = one.client.send("POST", &parent, Some(about)).await.json();
    let file = format!("/api/files/{}", file["id"].as_str().unwrap());
    for (index, piece) in content.chunks(part).enumerate().rev() {
        let client = if index % 2 == 0 {
            &mut one.client
        } else {
            &mut two.client
        };
        let path = format!("{file}/parts/{}", index + 1);
        assert_eq!(client.send_bytes("PUT", &path, piece).await.status, 204);
    }
    for client in [&mut one.client, &mut two.client] {
        assert_eq!(client.post(&format!("{file}/complete")).await.status, 200);
    }
    let (reply, back) = two.client.download(&format!("{file}/download")).await;
    assert_eq!(reply.status, 200);
    assert!(back == content, "the copy differs");

    let results = "timeStamp,elapsed,label,responseCode,success,URL\n\
                   1772528400000,12,marked-label,200,true,https://marked-host.example.com/\n";
    let script = r#"<jmeterTestPlan version="1.2"><hashTree><TestPlan testname="marked-plan"/><hashTree>
        <ThreadGroup testname="marked-group"/><hashTree>
        <HTTPSamplerProxy testname="marked-request"/><hashTree/>
        </hashTree></hashTree></hashTree></jmeterTestPlan>"#;
    let mut second = String::new();
    for (name, content) in [
        ("marked-script.jmx", script),
        ("marked-results.jtl", results),
    ] {
        let about = serde_json::json!({ "name": name, "size": content.len(),
            "injector": null, "settings": desk::as_it_comes() });
        let made = one.client.send("POST", &parent, Some(about)).await.json();
        second = format!("/api/files/{}", made["id"].as_str().unwrap());
        let path = format!("{second}/parts/1");
        let content = content.as_bytes();
        let reply = one.client.send_bytes("PUT", &path, content).await;
        assert_eq!(reply.status, 204);
        let reply = one.client.post(&format!("{second}/complete")).await;
        assert_eq!(reply.status, 200);
    }

    let worker = Running::start(&database, "worker", &settings).await;
    let run = parent.trim_end_matches("/files");
    eventually("the worker has read all three", async || {
        let found = one.client.get(run).await.json();
        let files = found["files"].as_array().unwrap().iter();
        let states: Vec<_> = files.map(|f| &f["state"]).collect();
        let analysis = one.client.get(&format!("{run}/analysis")).await.json();
        states == ["refused", "read", "read"]
            && found["script"]["state"] == "read"
            && analysis["state"] == "read"
    })
    .await;
    let answer = one.client.get(&format!("{run}/script")).await;
    assert!(answer.body.contains("marked-label"), "{}", answer.body);
    let answer = one.client.get(&format!("{run}/analysis")).await;
    assert!(answer.body.contains("marked-label"), "{}", answer.body);

    let bucket = &storage[1].1;
    let requests = one.stop().await + &two.stop().await;
    let work = worker.stop().await;
    for wanted in [&*second, &*file] {
        let id = wanted.rsplit('/').next().unwrap();
        let trace = |log: &str, message: &str| {
            let line = log
                .lines()
                .find(|line| line.contains(message) && line.contains(id))
                .unwrap_or_else(|| panic!("no {message:?} for {id} in {log}"));
            let entry: serde_json::Value = serde_json::from_str(line).unwrap();
            entry["span"]["trace_id"].as_str().unwrap().to_owned()
        };
        let asked = trace(&requests, "upload finished");
        assert_eq!(trace(&work, "reading started"), asked, "one trace");
        assert!(asked.contains(|c| c != '0'));
    }
    // The analysis is asked for by the last of several jobs, so by one of the uploads.
    let traces = |log: &str, message: &str| -> Vec<String> {
        let lines = log.lines().filter(|line| line.contains(message));
        let entries = lines.map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap());
        let trace =
            |entry: serde_json::Value| entry["span"]["trace_id"].as_str().map(str::to_owned);
        entries.filter_map(trace).collect()
    };
    let (uploads, analyses) = (
        traces(&requests, "upload finished"),
        traces(&work, "analysis started"),
    );
    assert!(!analyses.is_empty() && analyses.iter().all(|trace| uploads.contains(trace)));
    let logs = requests + &work;
    let sent = collector.received();
    for span in [
        "send part",
        "fetch file",
        "read file",
        "match file",
        "store result",
        "write rows",
        "query rows",
        "store analysis",
    ] {
        assert!(sent.contains(span), "no span {span}");
    }
    for metric in [
        "redthread.read.lines_per_second",
        "redthread.read.bytes",
        "redthread.files.read",
        "redthread.files.waiting",
        "redthread.s3.duration",
        "redthread.job.duration",
        "redthread.query.memory",
    ] {
        assert!(sent.contains(metric), "no metric {metric}");
    }
    for (place, text) in [("the log", &logs), ("the telemetry", &sent)] {
        for hidden in ["marked-", "/files/", bucket, &storage[2].1, &storage[3].1] {
            // The routes themselves hold /files/ too.
            let text = text.replace("/files/{id}", "").replace("/api/files/", "");
            assert!(!text.contains(hidden), "{place} holds {hidden}");
        }
    }
    assert!(!logs.contains("\"ERROR\""), "{logs}");
}
