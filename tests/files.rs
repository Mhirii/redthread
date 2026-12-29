//! Uploading files in parts, and downloading them.

use redthread_core::{PART_SIZE, Role};
use redthread_storage::queue::Jobs;
use redthread_tests::desk::{Desk, as_it_comes, part, path_of, send};
use redthread_tests::{JTL_LIMIT, PASSWORD, TestServer};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tokio::task::JoinSet;
use uuid::Uuid;

/// Three parts, the last one short. No two parts are the same.
fn sample() -> Vec<u8> {
    let size = usize::try_from(2 * PART_SIZE).unwrap() + 1234;
    (0..size).map(|n| (n % 251) as u8).collect()
}

#[sqlx::test(migrations = false)]
async fn parts_in_any_order_over_two_servers_come_back_identical(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let second = desk.server.start_another(&database).await;
    let mut there = desk.editor.clone();
    there.server = second.address;
    let data = sample();

    let file = desk.announce("checkout.jtl", data.len()).await;
    assert_eq!(file["missing"], json!([1, 2, 3]));
    assert_eq!(file["part_size"], PART_SIZE);
    assert_eq!(
        (&file["kind"], &file["state"]),
        (&json!("jtl"), &json!("uploading"))
    );
    let path = path_of(&file);
    send(&mut desk.editor, &path, 3, part(&data, 3)).await;
    send(&mut there, &path, 1, part(&data, 1)).await;

    // The connection is lost here. The page asks what is still missing, and any server knows.
    assert_eq!(desk.files().await[0]["missing"], json!([2]));
    let early = there.post(&format!("{path}/complete")).await;
    assert_eq!((early.status, early.error()), (409, "parts_missing".into()));
    assert_eq!(early.json()["missing"], json!([2]));
    let early = there.get(&format!("{path}/download")).await;
    assert_eq!((early.status, early.error()), (409, "parts_missing".into()));

    send(&mut there, &path, 2, part(&data, 2)).await;
    let done = desk.editor.post(&format!("{path}/complete")).await;
    assert_eq!(done.status, 200);
    assert_eq!(done.json(), desk.files().await[0]);
    assert_eq!(done.json()["missing"], json!([]));

    let (reply, content) = there.download(&format!("{path}/download")).await;
    assert_eq!(reply.status, 200);
    assert!(content == data, "the file changed on the way");
    assert_eq!(reply.headers["content-length"], data.len().to_string());
}

#[sqlx::test(migrations = false)]
async fn sending_a_part_twice_is_harmless(options: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = sample();
    let path = path_of(&desk.announce("checkout.jtl", data.len()).await);

    let mut together = JoinSet::new();
    for number in [1, 1, 1, 2, 2, 2] {
        let mut client = desk.editor.clone();
        let (path, part) = (
            format!("{path}/parts/{number}"),
            part(&data, number).to_vec(),
        );
        together.spawn(async move {
            let reply = client.send_bytes("PUT", &path, &part).await;
            assert!(
                reply.status == 204 || reply.error() == "part_busy",
                "{}",
                reply.body
            );
        });
    }
    together.join_all().await;
    assert_eq!(desk.files().await[0]["missing"], json!([3]));
    // The first one stays.
    let other = vec![0; PART_SIZE.try_into().unwrap()];
    send(&mut desk.editor, &path, 2, &other).await;

    // Another server is sending the last part. Once it has been silent for long, it has died.
    let pool = options.connect_with(database).await.unwrap();
    sqlx::query(
        "INSERT INTO file_parts (file_id, workspace_id, number) SELECT id, workspace_id, 3 FROM files",
    )
    .execute(&pool)
    .await
    .unwrap();
    let third = format!("{path}/parts/3");
    let reply = desk.editor.send_bytes("PUT", &third, part(&data, 3)).await;
    assert_eq!((reply.status, reply.error()), (409, "part_busy".into()));
    let reply = desk.editor.post(&format!("{path}/complete")).await;
    assert_eq!((reply.status, reply.error()), (409, "parts_missing".into()));
    let old = "UPDATE file_parts SET claimed_at = now() - interval '3 minutes' WHERE number = 3";
    sqlx::query(old).execute(&pool).await.unwrap();
    send(&mut desk.editor, &path, 3, part(&data, 3)).await;

    let reply = desk.editor.post(&format!("{path}/complete")).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    // Late, after a lost answer.
    send(&mut desk.editor, &path, 1, part(&data, 1)).await;
    let (_, content) = desk.editor.download(&format!("{path}/download")).await;
    assert!(content == data);
}

#[sqlx::test(migrations = false)]
async fn finishing_again_gives_one_file(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = sample();
    let path = path_of(&desk.announce("checkout.jtl", data.len()).await);
    for number in 1..=3 {
        send(&mut desk.editor, &path, number, part(&data, number)).await;
    }
    // The server dies after S3 answered and before Postgres knows.
    desk.server.objects.finish_everything();
    assert_eq!(desk.files().await[0]["state"], "uploading");

    let mut together = JoinSet::new();
    for _ in 0..5 {
        let (mut client, path) = (desk.editor.clone(), format!("{path}/complete"));
        together.spawn(async move { client.post(&path).await });
    }
    for reply in together.join_all().await {
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert_eq!(reply.json()["state"], "waiting");
    }
    assert_eq!(desk.server.objects.held(), (0, 1));
    assert_eq!(desk.files().await.as_array().unwrap().len(), 1);
    let (_, content) = desk.editor.download(&format!("{path}/download")).await;
    assert!(content == data);

    // And five at once from the start.
    let path = path_of(&desk.announce("plan.jmx", 4).await);
    send(&mut desk.editor, &path, 1, b"plan").await;
    let mut together = JoinSet::new();
    for _ in 0..5 {
        let (mut client, path) = (desk.editor.clone(), format!("{path}/complete"));
        together.spawn(async move { client.post(&path).await.status });
    }
    assert_eq!(together.join_all().await, [200; 5]);
    assert_eq!(desk.server.objects.held(), (0, 2));
}

#[sqlx::test(migrations = false)]
async fn limits_hold_even_when_the_size_was_a_lie(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let path = format!("{}/files", desk.run);
    for (name, size, status, error) in [
        ("a.jtl", JTL_LIMIT, 201, ""),
        ("a.jtl", JTL_LIMIT + 1, 422, "file_too_big"),
        ("a.jtl.gz", u64::MAX, 422, "file_too_big"),
        ("a.jmx", 50 * 1024 * 1024, 201, ""),
        ("a.jmx", 50 * 1024 * 1024 + 1, 422, "file_too_big"),
        ("a.jtl", 0, 422, "empty_file"),
        ("metrics.csv", 50 * 1024 * 1024, 201, ""),
        ("metrics.csv", 50 * 1024 * 1024 + 1, 422, "file_too_big"),
        ("jmeter.log", 10, 201, ""),
        ("notes.txt", 10, 422, "unsupported_file"),
        ("shot.png", 10 * 1024 * 1024, 201, ""),
        ("shot.png", 10 * 1024 * 1024 + 1, 422, "file_too_big"),
        ("shot.gif", 10, 422, "unsupported_file"),
        ("results.zip", 10, 422, "unsupported_file"),
        ("", 10, 422, "bad_name"),
        ("two\nlines.jtl", 10, 422, "bad_name"),
    ] {
        let body =
            json!({ "name": name, "size": size, "injector": null, "settings": as_it_comes() });
        let reply = desk.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, status, "{name:?} of {size}: {}", reply.body);
        assert!(status == 201 || reply.error() == error, "{}", reply.body);
    }
    for body in [
        json!({ "name": "a.jtl", "size": -1, "injector": null, "settings": as_it_comes() }),
        json!({ "name": "a.jtl", "size": 1 }),
    ] {
        assert_eq!(
            desk.editor.send("POST", &path, Some(body)).await.status,
            400
        );
    }

    let file = path_of(&desk.announce("small.jtl", 10).await);
    for (number, content) in [
        ("1", &b"eleven byte"[..]),
        ("1", b"nine byte"),
        ("1", b""),
        ("2", b"x"),
        ("0", b"x"),
    ] {
        let part = format!("{file}/parts/{number}");
        let reply = desk.editor.send_bytes("PUT", &part, content).await;
        assert_eq!(
            (reply.status, reply.error()),
            (422, "bad_part".into()),
            "{number}"
        );
    }
    for number in ["-1", "x", "99999999999"] {
        let part = format!("{file}/parts/{number}");
        assert_eq!(desk.editor.send_bytes("PUT", &part, b"x").await.status, 404);
    }
    send(&mut desk.editor, &file, 1, b"ten bytes!").await;
    assert_eq!(
        desk.editor.post(&format!("{file}/complete")).await.status,
        200
    );
}

#[sqlx::test(migrations = false)]
async fn a_download_is_never_a_page(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let page = b"<html><script>alert(1)</script></html>";
    let path = desk.upload("\u{e9}\"; x=<b>.html.jtl", page).await;
    let (reply, content) = desk.editor.download(&format!("{path}/download")).await;
    assert_eq!(content, page);
    let headers = &reply.headers;
    assert_eq!(headers["content-type"], "application/octet-stream");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(
        headers["content-disposition"],
        "attachment; filename*=UTF-8''%C3%A9%22%3B%20x%3D%3Cb%3E.html.jtl"
    );
}

async fn clean_up(server: &TestServer) {
    server.jobs().clean_up().await.unwrap();
}

async fn age(pool: &PgPool, days: i32) {
    sqlx::query("UPDATE files SET last_part_at = now() - make_interval(days => $1)")
        .bind(days)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn abandoned_uploads_leave_nothing(options: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let pool = options.connect_with(database).await.unwrap();
    let kept = desk.upload("kept.jtl", b"kept").await;
    let data = sample();
    let gone = path_of(&desk.announce("gone.jtl", data.len()).await);
    send(&mut desk.editor, &gone, 1, part(&data, 1)).await;

    age(&pool, 6).await;
    clean_up(&desk.server).await;
    assert_eq!(desk.server.objects.held(), (1, 1), "too early");

    // S3 is down at the first try. The file is hidden, and its data goes the next time.
    age(&pool, 8).await;
    desk.server.objects.set_down(true);
    clean_up(&desk.server).await;
    desk.server.objects.set_down(false);
    assert_eq!(desk.files().await.as_array().unwrap().len(), 1);
    let part = format!("{gone}/parts/2");
    assert_eq!(desk.editor.send_bytes("PUT", &part, b"x").await.status, 404);
    assert_eq!(desk.server.objects.held(), (1, 1));
    clean_up(&desk.server).await;
    assert_eq!(desk.server.objects.held(), (0, 1));

    // Put together in S3 while Postgres never heard of it.
    let lost = path_of(&desk.announce("lost.jtl", 4).await);
    send(&mut desk.editor, &lost, 1, b"lost").await;
    desk.server.objects.finish_everything();
    age(&pool, 8).await;
    clean_up(&desk.server).await;

    assert_eq!(desk.server.objects.held(), (0, 1));
    let rows: (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM files), (SELECT count(*) FROM file_parts)")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rows, (1, 0));
    let (_, content) = desk.editor.download(&format!("{kept}/download")).await;
    assert_eq!(content, b"kept");
}

#[sqlx::test(migrations = false)]
async fn without_s3_the_rest_keeps_working(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let done = desk.upload("done.jtl", b"done").await;
    let open = path_of(&desk.announce("open.jtl", 4).await);
    desk.server.objects.set_down(true);

    let down = |reply: redthread_tests::Reply| {
        assert_eq!(
            (reply.status, reply.error()),
            (503, "files_unavailable".into())
        );
    };
    let body = json!({ "name": "new.jtl", "size": 4, "injector": null, "settings": as_it_comes() });
    let path = format!("{}/files", desk.run);
    down(desk.editor.send("POST", &path, Some(body)).await);
    let first = format!("{open}/parts/1");
    down(desk.editor.send_bytes("PUT", &first, b"open").await);
    down(desk.editor.get(&format!("{done}/download")).await);
    assert_eq!(desk.editor.get("/readyz").await.status, 200);
    assert_eq!(desk.editor.refresh().await.status, 204);
    assert_eq!(desk.files().await.as_array().unwrap().len(), 2);

    // The failed part can be sent again at once.
    desk.server.objects.set_down(false);
    send(&mut desk.editor, &open, 1, b"open").await;
    desk.server.objects.set_down(true);
    down(desk.editor.post(&format!("{open}/complete")).await);
    desk.server.objects.set_down(false);
    assert_eq!(
        desk.editor.post(&format!("{open}/complete")).await.status,
        200
    );
}

#[sqlx::test(migrations = false)]
async fn a_viewer_never_learns_about_files(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let operator = &desk.server.operator;
    operator
        .add_user("client@example.com", PASSWORD)
        .await
        .unwrap();
    operator
        .set_project_role(
            "client@example.com",
            "editor's workspace",
            "Checkout",
            Role::View,
        )
        .await
        .unwrap();
    let mut client = desk.server.client();
    client.log_in("client@example.com", PASSWORD).await;
    let file = desk.upload("MARKER.jtl", b"MARKER").await;
    let unknown = format!("/api/files/{}", uuid::Uuid::new_v4());

    let body = json!({ "name": "a.jtl", "size": 1, "injector": null, "settings": as_it_comes() });
    let nothing = |reply: redthread_tests::Reply| {
        assert_eq!((reply.status, reply.error()), (404, "not_found".into()));
    };
    nothing(client.get(&desk.run).await);
    nothing(
        client
            .send("POST", &format!("{}/files", desk.run), Some(body))
            .await,
    );
    for file in [&file, &unknown] {
        nothing(client.get(&format!("{file}/download")).await);
        nothing(client.post(&format!("{file}/complete")).await);
        nothing(
            client
                .send_bytes("PUT", &format!("{file}/parts/1"), b"x")
                .await,
        );
        let body = json!({ "settings": as_it_comes(), "left_out": true, "main_script": false });
        nothing(
            client
                .send("PUT", &format!("{file}/settings"), Some(body))
                .await,
        );
    }
}

#[sqlx::test(migrations = false)]
async fn keys_start_with_the_project_and_hold_no_name(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let file = desk.upload("secret name.jtl", b"x").await;
    let projects = desk.editor.get("/api/projects").await.json();
    let project = projects[0]["id"].as_str().unwrap();
    let id = file.rsplit('/').next().unwrap();
    assert_eq!(
        desk.server.objects.keys(),
        [format!("{project}/files/{id}")]
    );
}

#[sqlx::test(migrations = false)]
async fn the_list_of_runs_counts_their_files(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let list = format!("{}/runs", desk.campaign);
    let results = b"timeStamp,elapsed,label,success\n1772528400000,12,Pay,true\n";
    let files = async |desk: &mut Desk| -> Value {
        desk.editor.get(&list).await.json()[0]["files"].clone()
    };

    desk.announce("half.jtl", 4).await;
    let good = desk.upload("good.jtl", results).await;
    desk.upload("bad.jtl", b"not results").await;
    let expected = json!({ "working": 3, "read": 0, "stopped": 0 });
    assert_eq!(files(&mut desk).await, expected);
    desk.server.work().await;
    let expected = json!({ "working": 1, "read": 1, "stopped": 1 });
    assert_eq!(files(&mut desk).await, expected);
    desk.set(&good, as_it_comes(), true).await;
    let expected = json!({ "working": 1, "read": 0, "stopped": 1 });
    assert_eq!(files(&mut desk).await, expected);
}

/// Evidence on a new hypothesis, which shows this file.
async fn evidence(desk: &mut Desk, campaign: &str, file: &str) -> String {
    let [problem, card, batch] = [(); 3].map(|()| Uuid::new_v4().to_string());
    let run = desk.run.rsplit('/').next().unwrap().to_owned();
    let file = file.rsplit('/').next().unwrap();
    let ops = json!([
        { "type": "add_problem", "id": problem, "name": "Slow checkout", "place": null },
        { "type": "add_node", "id": card, "home": null, "level": null, "content": {
            "title": "Dashboard", "body": "", "by_person": [], "kind": {
                "type": "evidence", "run": run, "time": null, "strokes": [],
                "content": { "type": "file", "file": file }, "body_by": { "type": "open" },
            },
        } },
    ]);
    let path = format!("{campaign}/board/changes");
    let body = json!({ "batch": batch, "ops": ops });
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    format!("{campaign}/board/cards/{card}/reading")
}

#[sqlx::test(migrations = false)]
async fn a_picture_changes_nothing_about_its_run(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool = options.connect_with(database).await.unwrap();
    let results = b"timeStamp,elapsed,label,success\n1772528400000,12,Pay,true\n";
    let results = desk.upload("results.jtl", results).await;
    desk.server.work().await;
    let versions = async || -> Vec<i32> {
        let found = sqlx::query_scalar("SELECT version FROM analyses");
        found.fetch_all(&pool).await.unwrap()
    };
    let run = desk.editor.get(&desk.run).await.json();
    let before = (versions().await, desk.analysis().await);
    let list = format!("{}/runs", desk.campaign);
    let runs = desk.editor.get(&list).await.json();

    let data = b"\x89PNG\r\n\x1a\nmade up";
    let picture = path_of(&desk.announce("dashboard.png", data.len()).await);
    send(&mut desk.editor, &picture, 1, data).await;
    let reply = desk.editor.post(&format!("{picture}/complete")).await;
    assert_eq!(
        (reply.status, reply.json()["state"].clone()),
        (200, json!("read"))
    );
    desk.server.work().await;

    assert_eq!(desk.editor.get(&desk.run).await.json(), run);
    assert_eq!(desk.editor.get(&list).await.json(), runs);
    assert_eq!((versions().await, desk.analysis().await), before);
    let body = json!({ "settings": as_it_comes(), "left_out": true, "main_script": false });
    let path = format!("{picture}/settings");
    let reply = desk.editor.send("PUT", &path, Some(body)).await;
    assert_eq!(reply.error(), "unsupported_file");

    // A card shows it, and only it: the results are no picture.
    let campaign = desk.campaign.clone();
    let shown = evidence(&mut desk, &campaign, &picture).await;
    let id = picture.rsplit('/').next().unwrap();
    let expected = json!({ "type": "picture", "file": id });
    assert_eq!(desk.editor.get(&shown).await.json(), expected);
    let (_, content) = desk.editor.download(&format!("{picture}/download")).await;
    assert!(content == data);
    let other = evidence(&mut desk, &campaign, &results).await;
    assert_eq!(
        desk.editor.get(&other).await.json(),
        json!({ "type": "missing" })
    );
    let mut viewer = desk.member("viewer", Role::View).await;
    assert_eq!(viewer.get(&shown).await.status, 404);

    let body = json!({
        "name": "big.png", "size": 10 * 1024 * 1024 + 1, "injector": null, "settings": as_it_comes(),
    });
    let path = format!("{}/files", desk.run);
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.error(), "file_too_big");
}
