//! Deleting a project for good: what starts it, and that nothing is left but one line.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::{PART_SIZE, Role};
use redthread_storage::queue::Jobs;
use redthread_testgen::{Scenario, generate};
use redthread_tests::Client;
use redthread_tests::desk::{Desk, path_of, send};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

/// In every text of the project that is deleted.
const MARK: &str = "marked-7f3a";

fn id_of(path: &str) -> String {
    path.rsplit('/').next().unwrap().to_owned()
}

/// How many rows hold one of these texts, in every table there is, also those of the queue.
async fn rows_with(pool: &PgPool, texts: &[String]) -> BTreeMap<String, i64> {
    let tables: Vec<(String, String)> = sqlx::query_as(
        "SELECT schemaname::text, tablename::text FROM pg_tables
         WHERE schemaname NOT IN ('pg_catalog', 'information_schema')",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(tables.iter().any(|(schema, _)| schema == "graphile_worker"));
    let patterns: Vec<String> = texts.iter().map(|text| format!("%{text}%")).collect();
    let mut found = BTreeMap::new();
    for (schema, table) in tables {
        let query = format!(
            "SELECT count(*) FROM \"{schema}\".\"{table}\" t WHERE to_jsonb(t)::text LIKE ANY($1)"
        );
        let count: i64 = sqlx::query_scalar(AssertSqlSafe(query))
            .bind(&patterns)
            .fetch_one(pool)
            .await
            .unwrap();
        if count > 0 {
            found.insert(table, count);
        }
    }
    found
}

/// The tables that can hold something of a project.
async fn tables_of_projects(pool: &PgPool) -> BTreeSet<String> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT table_name::text FROM information_schema.columns
         WHERE table_schema = 'public'
             AND column_name IN ('project_id', 'campaign_id', 'run_id', 'file_id')
             AND table_name <> 'obliterations'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    tables.into_iter().chain(["projects".to_owned()]).collect()
}

async fn obliterate(client: &mut Client, project: &str, name: &str) -> (u16, String) {
    let body = json!({ "name": name });
    let path = format!("{project}/obliteration");
    let reply = client.send("POST", &path, Some(body)).await;
    (reply.status, reply.body)
}

async fn progress(client: &mut Client, project: &str) -> Value {
    let reply = client.get(&format!("{project}/obliteration")).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    reply.json()
}

/// Neither there nor banished.
async fn is_hidden(client: &mut Client, project: &str) {
    assert_eq!(client.get(project).await.status, 404);
    assert_eq!(client.get(&format!("{project}/contents")).await.status, 404);
    let back = format!("{project}/banished");
    assert_eq!(client.send("DELETE", &back, None).await.status, 404);
    let id = id_of(project);
    for path in ["/api/projects", "/api/banished"] {
        assert!(!client.get(path).await.body.contains(&id), "{path}");
    }
}

/// Fills every table with something of the desk's project, and leaves a file waiting.
async fn fill(desk: &mut Desk, pool: &PgPool) -> Vec<String> {
    let project = desk.project().await;
    let name = json!({ "name": MARK });
    let about = json!({ "name": MARK, "kind": "load" });
    for (path, body) in [
        (&project, &name),
        (&desk.campaign, &name),
        (&desk.run, &about),
    ] {
        let reply = desk.editor.send("PUT", path, Some(body.clone())).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }
    desk.server.add_person("guest").await;
    let operator = &desk.server.operator;
    let role =
        operator.set_project_role("guest@example.com", "editor's workspace", MARK, Role::Edit);
    role.await.unwrap();

    let data = generate(Scenario::LoginCascade, 1).unwrap();
    let mut ids = vec![id_of(&project), id_of(&desk.campaign), id_of(&desk.run)];
    ids.push(id_of(
        &desk.upload(&format!("{MARK}.jtl"), &data.results).await,
    ));
    ids.push(id_of(
        &desk.upload(&format!("{MARK}.jmx"), &data.script).await,
    ));
    desk.server.work().await;
    assert_eq!(desk.analysis().await["state"], "read");

    let card = desk.add_card(MARK, "private").await;
    let path = format!("{}/board/cards/{card}/messages", desk.campaign);
    let body = json!({ "id": Uuid::new_v4(), "body": MARK });
    assert_eq!(
        desk.editor.send("POST", &path, Some(body)).await.status,
        200
    );
    for query in [
        "INSERT INTO label_choices (run_id, workspace_id, label, element_id, created_by)
         SELECT id, workspace_id, $2, gen_random_uuid(), created_by FROM runs WHERE id = $1",
        "INSERT INTO dependency_answers (run_id, workspace_id, dependency_id, holds, created_by)
         SELECT id, workspace_id, gen_random_uuid(), $2 <> '', created_by FROM runs WHERE id = $1",
        "INSERT INTO script_answers (project_id, workspace_id, content_hash, reads, sets, created_by)
         SELECT c.project_id, r.workspace_id, 'a1', '{}', ARRAY[$2], r.created_by
         FROM runs r JOIN campaigns c ON c.id = r.campaign_id WHERE r.id = $1",
        "INSERT INTO phase_edges (run_id, workspace_id, moved, made_for, created_by)
         SELECT id, workspace_id, to_jsonb($2), '[]', created_by FROM runs WHERE id = $1",
        "INSERT INTO incident_cards
             (campaign_id, workspace_id, node_id, run_id, path, signal, starts_at, ends_at)
         SELECT campaign_id, workspace_id, gen_random_uuid(), id, ARRAY[$2], 'errors', now(), now()
         FROM runs WHERE id = $1",
        "INSERT INTO agent_requests (id, campaign_id, workspace_id, requested_by, kind, prompt, claim)
         SELECT gen_random_uuid(), campaign_id, workspace_id, created_by, 'ask', $2, 1
         FROM runs WHERE id = $1",
        "INSERT INTO board_runs (run_id, workspace_id, version)
         SELECT id, workspace_id, length($2) FROM runs WHERE id = $1",
        "INSERT INTO reconciles
             (id, campaign_id, workspace_id, started_by, has_changes, proposals, facts)
         SELECT gen_random_uuid(), campaign_id, workspace_id, created_by, false, '{}', to_jsonb($2)
         FROM runs WHERE id = $1",
        "INSERT INTO reports (campaign_id, workspace_id, timezone)
         SELECT campaign_id, workspace_id, $2 FROM runs WHERE id = $1",
    ] {
        let done = sqlx::query(query)
            .bind(id_of(&desk.run).parse::<Uuid>().unwrap())
            .bind(MARK)
            .execute(pool)
            .await
            .unwrap();
        assert_eq!(done.rows_affected(), 1);
    }

    // Half of an upload, and a file that nobody has read yet.
    let part = vec![b'x'; PART_SIZE.try_into().unwrap()];
    let half = desk
        .announce(&format!("{MARK}-2.jtl"), part.len() + 1)
        .await;
    let half = path_of(&half);
    send(&mut desk.editor, &half, 1, &part).await;
    ids.push(id_of(&half));
    ids.push(id_of(
        &desk.upload(&format!("{MARK}-3.jtl"), b"waiting").await,
    ));
    ids
}

#[sqlx::test(migrations = false)]
async fn only_one_line_is_left(options: PgPoolOptions, database: PgConnectOptions) {
    let pool = options.connect_with(database.clone()).await.unwrap();
    let mut desk = Desk::new(&database).await;
    // The neighbour has the same file, and keeps everything.
    let (project, campaign, run) = (
        desk.project().await,
        desk.campaign.clone(),
        desk.run.clone(),
    );
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    desk.next_project("Neighbour").await;
    let kept = desk.upload("results.jtl", &data.results).await;
    desk.add_card("Stays", "internal").await;
    desk.server.work().await;
    let neighbour = desk.project().await;
    let its_ids = [
        id_of(&neighbour),
        id_of(&desk.campaign),
        id_of(&desk.run),
        id_of(&kept),
    ];
    let its_rows = rows_with(&pool, &its_ids).await;
    let its_objects: BTreeSet<_> = desk.server.objects.keys().into_iter().collect();
    let (its_campaign, its_run) = (desk.campaign.clone(), desk.run.clone());

    (desk.campaign, desk.run) = (campaign, run);
    let mut texts = fill(&mut desk, &pool).await;
    texts.push(MARK.to_owned());
    let filled = rows_with(&pool, &texts).await;
    for table in tables_of_projects(&pool).await {
        assert!(filled.contains_key(&table), "nothing to delete in {table}");
    }
    assert!(filled.contains_key("_private_jobs"), "{filled:?}");
    assert!(desk.server.objects.held().0 > 0, "no unfinished upload");
    assert!(desk.server.objects.keys().len() > its_objects.len());

    let mut editor = desk.editor.clone();
    assert_eq!(obliterate(&mut editor, &project, MARK).await.0, 202);
    let running = json!({ "state": "running", "left": null });
    assert_eq!(progress(&mut editor, &project).await, running);
    is_hidden(&mut editor, &project).await;
    desk.server.work().await;
    let done = json!({ "state": "done", "left": null });
    assert_eq!(progress(&mut editor, &project).await, done);
    is_hidden(&mut editor, &project).await;

    let left = rows_with(&pool, &texts).await;
    assert_eq!(left, BTreeMap::from([("obliterations".to_owned(), 1)]));
    let line: (Uuid, String, bool, bool) = sqlx::query_as(
        "SELECT project_id, email, asked_at <= done_at, failed FROM obliterations
         JOIN users ON users.id = asked_by",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let project_id = id_of(&project).parse().unwrap();
    let email = "editor@example.com".to_owned();
    assert_eq!(line, (project_id, email, true, false));

    let objects: BTreeSet<_> = desk.server.objects.keys().into_iter().collect();
    assert_eq!(objects, its_objects);
    assert_eq!(desk.server.objects.held().0, 0);
    assert_eq!(rows_with(&pool, &its_ids).await, its_rows);
    (desk.campaign, desk.run) = (its_campaign, its_run);
    assert_eq!(desk.analysis().await["state"], "read");
    let (reply, content) = editor.download(&format!("{kept}/download")).await;
    assert!(reply.status == 200 && content == data.results);

    // Twice is fine. Nobody else hears of it.
    let id = serde_json::from_value(json!(id_of(&project))).unwrap();
    desk.server.jobs().obliterate_project(id).await.unwrap();
    assert_eq!(progress(&mut editor, &project).await, done);
    let mut admin = desk.member("admin", Role::Admin).await;
    let reply = admin.get(&format!("{project}/obliteration")).await;
    assert_eq!((reply.status, reply.error()), (404, "not_found".to_owned()));
}

#[sqlx::test(migrations = false)]
async fn it_goes_on_once_s3_is_back(options: PgPoolOptions, database: PgConnectOptions) {
    let pool = options.connect_with(database.clone()).await.unwrap();
    let mut desk = Desk::new(&database).await;
    let project = desk.project().await;
    for name in ["a.jtl", "b.jtl", "c.jtl"] {
        desk.upload(name, name.as_bytes()).await;
    }
    let mut editor = desk.editor.clone();
    desk.server.objects.go_down_after(1);
    assert_eq!(obliterate(&mut editor, &project, "Checkout").await.0, 202);
    desk.server.work().await;

    let failed = progress(&mut editor, &project).await;
    assert_eq!(failed["state"], "failed");
    assert_eq!(failed["left"]["files"], 2);
    assert!(failed["left"]["rows"].as_i64().unwrap() > 0, "{failed}");
    assert_eq!(desk.server.objects.held().1, 2);
    is_hidden(&mut editor, &project).await;

    // Still away: nobody can count the files.
    let due = "UPDATE graphile_worker._private_jobs SET run_at = now()";
    let again = sqlx::query(due).execute(&pool).await.unwrap();
    assert_eq!(again.rows_affected(), 1);
    desk.server.work().await;
    let failed = json!({ "state": "failed", "left": null });
    assert_eq!(progress(&mut editor, &project).await, failed);
    is_hidden(&mut editor, &project).await;

    desk.server.objects.set_down(false);
    sqlx::query(due).execute(&pool).await.unwrap();
    desk.server.work().await;
    let done = json!({ "state": "done", "left": null });
    assert_eq!(progress(&mut editor, &project).await, done);
    assert_eq!(desk.server.objects.held(), (0, 0));
    let left = rows_with(&pool, &[id_of(&project)]).await;
    assert_eq!(left, BTreeMap::from([("obliterations".to_owned(), 1)]));
}

#[sqlx::test(migrations = false)]
async fn a_worker_that_reads_a_file_of_it_stops(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let pool = options.connect_with(database.clone()).await.unwrap();
    let mut desk = Desk::new(&database).await;
    let project = desk.project().await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let file = desk.upload("results.jtl", &data.results).await;
    let mut editor = desk.editor.clone();
    desk.server.objects.hold_reads(true);
    let texts = [id_of(&project), id_of(&desk.run), id_of(&file)];
    let meanwhile = async {
        let reading = "SELECT EXISTS (SELECT FROM files WHERE reading = 'reading')";
        while !sqlx::query_scalar::<_, bool>(reading)
            .fetch_one(&pool)
            .await
            .unwrap()
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(obliterate(&mut editor, &project, "Checkout").await.0, 202);
    };
    tokio::join!(desk.server.work(), meanwhile);
    assert_eq!(progress(&mut editor, &project).await["state"], "done");
    assert_eq!(desk.server.objects.held(), (0, 0));
    let left = rows_with(&pool, &texts).await;
    assert_eq!(left, BTreeMap::from([("obliterations".to_owned(), 1)]));
}

#[sqlx::test(migrations = false)]
async fn the_hourly_job_takes_only_what_is_overdue(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let pool = options.connect_with(database.clone()).await.unwrap();
    let mut desk = Desk::new(&database).await;
    let old = desk.project().await;
    desk.next_project("Younger").await;
    let younger = desk.project().await;
    desk.next_project("Never banished").await;
    let never = desk.project().await;
    let mut banisher = desk.member("banisher", Role::Admin).await;
    for (project, hours) in [(&old, 30 * 24 + 1), (&younger, 29 * 24 + 1)] {
        let path = format!("{project}/banished");
        assert_eq!(banisher.send("PUT", &path, None).await.status, 204);
        let query = "UPDATE projects SET banished_at = now() - make_interval(hours => $2)
                     WHERE id = $1";
        sqlx::query(query)
            .bind(id_of(project).parse::<Uuid>().unwrap())
            .bind(hours)
            .execute(&pool)
            .await
            .unwrap();
    }
    desk.server.jobs().clean_up().await.unwrap();
    desk.server.work().await;

    assert_eq!(progress(&mut banisher, &old).await["state"], "done");
    is_hidden(&mut banisher, &old).await;
    let banished = desk.editor.get("/api/banished").await.json();
    assert_eq!(banished.as_array().unwrap().len(), 1);
    assert_eq!(banished[0]["name"], "Younger");
    assert_eq!(banished[0]["days_left"], 1);
    let back = format!("{younger}/banished");
    assert_eq!(desk.editor.send("DELETE", &back, None).await.status, 204);
    assert_eq!(desk.editor.get(&never).await.status, 200);
    let lines: i64 = sqlx::query_scalar("SELECT count(*) FROM obliterations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(lines, 1);
}

#[sqlx::test(migrations = false)]
async fn only_an_admin_with_the_exact_name_starts_it(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let pool = options.connect_with(database.clone()).await.unwrap();
    let mut desk = Desk::new(&database).await;
    let project = desk.project().await;
    let mut editor = desk.member("colleague", Role::Edit).await;
    let refused = obliterate(&mut editor, &project, "Checkout").await;
    assert_eq!((refused.0, refused.1.contains("forbidden")), (403, true));
    for wrong in ["", "checkout", "Checkout ", "Another"] {
        let (status, body) = obliterate(&mut desk.editor, &project, wrong).await;
        assert_eq!((status, body.as_str()), (400, r#"{"error":"wrong_name"}"#));
    }
    assert_eq!(desk.editor.get(&project).await.status, 200);
    let nothing: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM obliterations)
             + (SELECT count(*) FROM graphile_worker._private_jobs)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(nothing, 0);

    // Also for a banished one.
    let path = format!("{project}/banished");
    assert_eq!(desk.editor.send("PUT", &path, None).await.status, 204);
    let (status, _) = obliterate(&mut desk.editor, &project, "Checkout").await;
    assert_eq!(status, 202);
    let (status, _) = obliterate(&mut desk.editor, &project, "Checkout").await;
    assert_eq!(status, 404, "asked for already");
}
