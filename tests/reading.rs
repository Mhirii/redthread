//! Reading uploaded files with a worker: results, refusals, settings, and what happens when
//! something stops halfway.

use std::io::{Cursor, Write};
use std::time::Duration;

use flate2::Compression;
use flate2::write::GzEncoder;
use redthread_core::{FileId, JmxReport, ReadOutcome};
use redthread_storage::ReadingId;
use redthread_storage::queue::Jobs;
use redthread_testgen::hostile::{self, Refusal, Target};
use redthread_testgen::messy::{self, Damage};
use redthread_testgen::{Scenario, Time, Variant, elements, generate, results, write_big};
use redthread_tests::desk::{Desk, as_it_comes};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn reading(file: &str, version: i32) -> ReadingId {
    let id: uuid::Uuid = file.rsplit('/').next().unwrap().parse().unwrap();
    ReadingId {
        file: FileId(id.as_u128()),
        version,
    }
}

fn with(name: &str, value: Value) -> Value {
    let mut settings = as_it_comes();
    settings[name] = value;
    settings
}

async fn starts(pool: &PgPool) -> i32 {
    sqlx::query_scalar("SELECT starts FROM files")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn both_scenarios_are_read_whole(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    for scenario in [Scenario::CleanRun, Scenario::LoginCascade] {
        desk.next_run().await;
        let data = generate(scenario, 1).unwrap();
        let jtl = desk.upload("results.jtl", &data.results).await;
        let jmx = desk.upload("script.jmx", &data.script).await;
        desk.server.work().await;

        let jtl = desk.file(&jtl).await;
        assert_eq!(jtl["state"], "read", "{jtl}");
        assert_eq!(jtl["bytes_read"], jtl["size"]);
        let report = &jtl["outcome"];
        let rows = elements(scenario, 1).unwrap().len();
        assert_eq!(
            (&report["rows"], &report["broken"]),
            (&json!(rows), &json!(0))
        );
        assert_eq!(
            report["layout"],
            json!({ "kind": "csv", "delimiter": ",", "header": true })
        );
        // The run starts at 09:00 UTC and lasts 20 minutes.
        let (begin, minute) = (1_772_528_400_000_i64, 60_000);
        let (first, last) = (report["first"].as_i64(), report["last"].as_i64());
        assert!(
            (begin..begin + minute).contains(&first.unwrap()),
            "{report}"
        );
        assert!(
            (begin + 19 * minute..begin + 21 * minute).contains(&last.unwrap()),
            "{report}"
        );

        let jmx = desk.file(&jmx).await;
        assert_eq!(jmx["state"], "read", "{jmx}");
        assert!(jmx["outcome"]["elements"].as_u64().unwrap() > 5, "{jmx}");
    }
}

#[sqlx::test(migrations = false)]
async fn hostile_files_are_refused_with_their_own_code(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let mut expected = Vec::new();
    for file in hostile::files().unwrap() {
        // Nobody can upload those: the size is checked at the start.
        if file.bytes.is_empty() {
            continue;
        }
        let kind = match file.target {
            Target::Jtl => "jtl",
            Target::Jmx => "jmx",
        };
        let code = match file.refusal {
            Refusal::Empty => "empty",
            Refusal::NotText => "not_text",
            Refusal::DamagedArchive => "damaged_archive",
            Refusal::ArchiveFiles => "archive_files",
            Refusal::ArchiveKind => "archive_kind",
            Refusal::TooLarge => "too_large",
            Refusal::Doctype => "doctype",
            Refusal::TooDeep => "too_deep",
            Refusal::ValueTooLong => "value_too_long",
            Refusal::BrokenXml => "broken_xml",
            Refusal::NotAJmx => "not_a_jmx",
            Refusal::NotAJtl => "not_a_jtl",
        };
        // Some hostile files are the same for both kinds, and would be duplicates in one run.
        desk.next_run().await;
        let path = desk
            .upload(&format!("{}.{kind}", file.name), &file.bytes)
            .await;
        expected.push((desk.run.clone(), path, file.name, code));
    }
    assert!(expected.len() > 15);
    desk.server.work().await;
    for (run, path, name, code) in expected {
        desk.run = run;
        let file = desk.file(&path).await;
        assert_eq!(
            (&file["state"], &file["outcome"]["code"]),
            (&json!("refused"), &json!(code)),
            "{name}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn messy_files_are_read_and_their_broken_lines_counted(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let whole = generate(Scenario::CleanRun, 1).unwrap().results;
    let mut files = vec![(messy::cut_off(&whole), 1, true)];
    for damage in [
        Damage::FewerColumns,
        Damage::MoreColumns,
        Damage::BadTime,
        Damage::BadElapsed,
        Damage::BadSuccess,
        Damage::UnclosedQuote,
    ] {
        let (file, lines) = messy::damaged(&whole, damage, 7);
        files.push((file, lines.len(), false));
    }
    let mut paths = Vec::new();
    for (index, (file, ..)) in files.iter().enumerate() {
        paths.push(desk.upload(&format!("{index}.jtl"), file).await);
    }
    desk.server.work().await;
    for (path, (_, broken, cut_off)) in paths.iter().zip(&files) {
        let file = desk.file(path).await;
        assert_eq!(file["state"], "read", "{file}");
        assert_eq!(file["outcome"]["broken"], json!(broken), "{file}");
        assert_eq!(file["outcome"]["cut_off"], json!(cut_off));
    }
}

#[sqlx::test(migrations = false)]
async fn a_file_with_many_broken_lines_can_be_used_anyway(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let whole = generate(Scenario::CleanRun, 1).unwrap().results;
    let rows = elements(Scenario::CleanRun, 1).unwrap().len();
    let (data, lines) = messy::damaged(&whole, Damage::BadTime, rows / 50);
    let file = desk.upload("results.jtl", &data).await;
    desk.server.work().await;
    let refused = desk.file(&file).await;
    let expected = json!({ "kind": "refused", "code": "too_many_broken",
        "broken": lines.len(), "total": rows, "first": lines[0] });
    assert_eq!(refused["outcome"], expected);

    let waiting = desk
        .set(&file, with("accept_broken", json!(true)), false)
        .await;
    assert_eq!(
        (&waiting["state"], &waiting["outcome"]),
        (&json!("waiting"), &Value::Null)
    );
    desk.server.work().await;
    let read = desk.file(&file).await;
    assert_eq!(read["state"], "read");
    assert_eq!(read["outcome"]["rows"], json!(rows - lines.len()));
}

#[sqlx::test(migrations = false)]
async fn a_timezone_moves_the_times(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let local = Variant {
        time: Time::Text {
            format: "%Y/%m/%d %H:%M:%S.%3f",
            offset: jiff::tz::Offset::UTC,
        },
        ..Variant::default()
    };
    let data = results(Scenario::CleanRun, 1, &local).unwrap();
    let file = desk.upload("results.jtl", &data).await;
    desk.server.work().await;
    let before = desk.file(&file).await["outcome"].clone();
    assert_eq!(before["zone_guessed"], true);

    let body = json!({ "settings": with("timezone", json!("Europe/Nowhere")), "left_out": false, "main_script": false });
    let reply = desk
        .editor
        .send("PUT", &format!("{file}/settings"), Some(body))
        .await;
    assert_eq!(
        (reply.status, reply.error()),
        (422, "unknown_timezone".into())
    );

    desk.set(&file, with("timezone", json!("Europe/Zurich")), false)
        .await;
    desk.server.work().await;
    let after = desk.file(&file).await["outcome"].clone();
    assert_eq!(after["zone_guessed"], false);
    for end in ["first", "last"] {
        let moved = before[end].as_i64().unwrap() - after[end].as_i64().unwrap();
        assert_eq!(moved, 3_600_000, "one hour east of UTC in March");
    }

    // Leaving it out changes no result, so nothing is read again.
    let out = desk
        .set(&file, with("timezone", json!("Europe/Zurich")), true)
        .await;
    assert_eq!(
        (&out["state"], &out["left_out"]),
        (&json!("read"), &json!(true))
    );
    assert_eq!(out["outcome"], after);
}

#[sqlx::test(migrations = false)]
async fn a_file_that_kills_its_worker_is_given_up(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::CleanRun, 1).unwrap().results;
    let file = desk.upload("results.jtl", &data).await;
    // Five workers start it, and none comes back.
    for start in 1..=5 {
        let row = desk.server.store.begin_reading(reading(&file, 1), 5).await;
        assert_eq!(row.unwrap().unwrap().starts, start);
        assert_eq!(desk.file(&file).await["state"], "reading");
    }
    let jobs = desk.server.jobs();
    for _ in 0..2 {
        jobs.read_file(reading(&file, 1)).await.unwrap();
        assert_eq!(desk.file(&file).await["state"], "failed");
    }
    assert_eq!(starts(&pool).await, 6);

    // Saving the same settings tries again.
    desk.set(&file, as_it_comes(), false).await;
    desk.server.work().await;
    assert_eq!(desk.file(&file).await["state"], "read");
}

#[sqlx::test(migrations = false)]
async fn a_worker_that_stops_hands_its_file_back(
    options: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let mut plain = Vec::new();
    write_big(1, 40_000_000, &mut plain).unwrap();
    let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
    gzip.write_all(&plain).unwrap();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    zip.start_file("results.jtl", options).unwrap();
    zip.write_all(&plain).unwrap();
    for (name, data) in [
        ("a.jtl", plain),
        ("a.jtl.gz", gzip.finish().unwrap()),
        ("a.jtl.zip", zip.finish().unwrap().into_inner()),
    ] {
        sqlx::query("TRUNCATE files CASCADE")
            .execute(&pool)
            .await
            .unwrap();
        let file = desk.upload(name, &data).await;
        let jobs = desk.server.jobs();
        let id = reading(&file, 1);
        let work = tokio::spawn(async move { jobs.read_file(id).await });
        // Only the parser moves it, not the copy from S3.
        while desk.file(&file).await["bytes_read"] == 0 {
            assert!(!work.is_finished(), "{name} is too small for this test");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        desk.server.stop.send_replace(true);
        work.await.unwrap().unwrap();
        desk.server.stop.send_replace(false);
        assert_eq!(desk.file(&file).await["state"], "waiting", "{name}");
        assert_eq!(starts(&pool).await, 0, "{name}");
        desk.server.work().await;
        assert_eq!(desk.file(&file).await["state"], "read", "{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_late_result_never_replaces_a_newer_one(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap().script;
    let file = desk.upload("script.jmx", &data).await;
    let store = desk.server.store.clone();
    let (old, new) = (reading(&file, 1), reading(&file, 2));
    store.begin_reading(old, 5).await.unwrap().unwrap();
    desk.set(&file, with("row_time", json!("end")), false).await;
    let late = || ReadOutcome::Jmx(JmxReport { elements: 999 });

    assert!(!store.note_progress(old, 1).await.unwrap());
    assert_eq!(store.finish_reading(old, b"x", late()).await.unwrap(), None);
    desk.server.work().await;
    // Also not from a worker that was thought dead, with the same settings.
    assert_eq!(store.finish_reading(new, b"x", late()).await.unwrap(), None);
    let found = desk.file(&file).await;
    assert_eq!(found["state"], "read");
    assert_ne!(found["outcome"]["elements"], 999);
    assert_eq!(found["settings"]["row_time"], "end");
}

#[sqlx::test(migrations = false)]
async fn the_same_file_is_stored_once_and_counted_once(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap().script;
    let first = desk.upload("script.jmx", &data).await;
    desk.server.work().await;
    let again = desk.upload("copy.jmx", &data).await;
    desk.server.work().await;
    let refused = desk.file(&again).await;
    let id = first.rsplit('/').next().unwrap();
    let expected = json!({ "kind": "refused", "code": "duplicate", "of": id });
    assert_eq!(refused["outcome"], expected);

    // Reading them again changes nothing about which one is the copy.
    for file in [&first, &again] {
        desk.set(file, with("row_time", json!("end")), false).await;
    }
    desk.server.work().await;
    assert_eq!(desk.file(&first).await["state"], "read");
    assert_eq!(desk.file(&again).await["outcome"], expected);

    // In another run of the same project it is fine.
    desk.next_run().await;
    let other = desk.upload("script.jmx", &data).await;
    desk.server.work().await;
    assert_eq!(desk.file(&other).await["state"], "read");
    // The script results have objects of their own.
    let keys = desk.server.objects.keys();
    let files = keys.iter().filter(|key| key.contains("/files/"));
    assert_eq!(files.count(), 1);
    for file in [first, again, other] {
        let (reply, content) = desk.editor.download(&format!("{file}/download")).await;
        assert_eq!(reply.status, 200);
        assert!(content == data);
    }
}

#[sqlx::test(migrations = false)]
async fn a_refused_file_never_blocks_its_own_copy(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    // The first request and its pauses end long after the second.
    let data = b"timeStamp,elapsed,label,success,IdleTime\n\
        1772528400000,5000,a,true,2000\n1772528401000,100,b,true,0\n";
    let wrong = desk.upload("results.jmx", data).await;
    desk.server.work().await;
    assert_eq!(desk.file(&wrong).await["state"], "refused");
    let right = desk.upload("results.jtl", data).await;
    desk.server.work().await;
    let found = desk.file(&right).await;
    assert_eq!(found["state"], "read", "{found}");
    let times = (&found["outcome"]["first"], &found["outcome"]["last"]);
    let expected = (json!(1_772_528_400_000_i64), json!(1_772_528_407_000_i64));
    assert_eq!(times, (&expected.0, &expected.1));
}

#[sqlx::test(migrations = false)]
async fn a_file_waits_while_s3_is_down(options: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let pool: PgPool = options.connect_with(database).await.unwrap();
    let data = generate(Scenario::CleanRun, 1).unwrap().script;
    let file = desk.upload("script.jmx", &data).await;
    let jobs = desk.server.jobs();
    // Each wait is longer than the one before, about 36 minutes in all.
    for wait in [10, 60, 300, 1800] {
        desk.server.objects.set_down(true);
        jobs.read_file(reading(&file, 1)).await.unwrap();
        assert_eq!(desk.file(&file).await["state"], "waiting");
        let seconds: f64 = sqlx::query_scalar(
            "SELECT extract(epoch FROM run_at - now())::float8 FROM graphile_worker._private_jobs",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!((f64::from(wait) - seconds).abs() < 5.0, "{seconds}");
    }
    // The queue reads it once the wait is over and S3 is back.
    desk.server.objects.set_down(false);
    sqlx::query("UPDATE graphile_worker._private_jobs SET run_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    desk.server.work().await;
    assert_eq!(desk.file(&file).await["state"], "read");

    // The fifth start is the last one.
    desk.set(&file, with("row_time", json!("end")), false).await;
    desk.server.objects.set_down(true);
    for _ in 0..5 {
        jobs.read_file(reading(&file, 2)).await.unwrap();
    }
    assert_eq!(desk.file(&file).await["state"], "failed");
    desk.server.objects.set_down(false);
    desk.set(&file, with("row_time", json!("end")), false).await;
    desk.server.work().await;
    assert_eq!(desk.file(&file).await["state"], "read");
}
