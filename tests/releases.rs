//! How the same test of a project went from one run to the next.

use std::io::{Cursor, Write};

use redthread_core::Role;
use redthread_testgen::{Scenario, generate};
use redthread_tests::desk::Desk;
use serde_json::json;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// The results of a run that began so many days later.
fn later(results: &[u8], days: u64) -> Vec<u8> {
    let text = std::str::from_utf8(results).unwrap();
    let lines = text.lines().map(|line| {
        let (start, rest) = line.split_once(',').unwrap();
        match start.parse::<u64>() {
            Ok(start) => format!("{},{rest}\n", start + days * 86_400_000),
            Err(_) => format!("{line}\n"),
        }
    });
    lines.collect::<String>().into_bytes()
}

#[sqlx::test(migrations = false)]
async fn runs_of_one_test_stand_in_the_order_in_which_they_ran(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let path = format!("{}/releases", desk.project().await);
    let mut runs = Vec::new();
    // Uploaded in another order.
    for days in [2, 0, 1] {
        if !runs.is_empty() {
            desk.next_run().await;
        }
        desk.upload("script.jmx", &data.script).await;
        desk.upload("results.jtl", &later(&data.results, days))
            .await;
        runs.push(desk.run.rsplit('/').next().unwrap().to_owned());
    }
    let waiting = desk.editor.get(&path).await.json();
    assert_eq!(waiting["tests"].as_array().unwrap().len(), 0);
    desk.server.work().await;

    let found = desk.editor.get(&path).await.json();
    assert_eq!(found["left_out"], 0);
    let ran = found["tests"][0]["runs"].as_array().unwrap().iter();
    let ran: Vec<&str> = ran.map(|run| run["id"].as_str().unwrap()).collect();
    assert_eq!(ran, [&runs[1], &runs[2], &runs[0]]);
    assert!(!found["tests"][0]["lines"].as_array().unwrap().is_empty());

    let mut viewer = desk.member("viewer", Role::View).await;
    assert_eq!(viewer.get(&path).await.status, 404);
}

#[sqlx::test(migrations = false)]
async fn a_script_out_of_a_zip_is_the_same_as_a_loose_one(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let data = generate(Scenario::CleanRun, 1).unwrap();
    let path = format!("{}/releases", desk.project().await);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("script.jmx", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&data.script).unwrap();
    let packed = zip.finish().unwrap().into_inner();
    let ramp = "ThreadGroup.ramp_time\">";
    let script = std::str::from_utf8(&data.script).unwrap();
    let other = script.replacen(ramp, &format!("{ramp}1"), 1);
    assert_ne!(script, other);

    let average = json!({ "average": 600_000, "percentiles": {}, "error_rate": null });
    let limits = json!({ "default": average, "overrides": {} });
    let sla = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &sla, Some(limits)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let baseline = json!({ "name": null, "kind": "baseline" });
    let run = desk.run.clone();
    let reply = desk.editor.send("PUT", &run, Some(baseline)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let scripts = [
        ("script.jmx", data.script.as_slice()),
        ("script.jmx.zip", &packed),
        ("script.jmx", &data.script),
        ("script.jmx", other.as_bytes()),
    ];
    let mut runs = Vec::new();
    for (days, (name, script)) in (0..).zip(scripts) {
        if days > 0 {
            desk.next_run().await;
        }
        desk.upload(name, script).await;
        desk.upload("results.jtl", &later(&data.results, days))
            .await;
        runs.push(desk.run.clone());
    }
    desk.server.work().await;

    let mut same = Vec::new();
    for run in &runs[1..] {
        desk.run.clone_from(run);
        let found = desk.analysis().await;
        let against = &found["result"]["judged"]["against"];
        same.push(against["same_scripts"].as_bool().unwrap());
    }
    assert_eq!(same, [true, true, false]);
    let found = desk.editor.get(&path).await.json();
    let ran = found["tests"][0]["runs"].as_array().unwrap().iter();
    let new: Vec<bool> = ran
        .map(|run| run["has_new_script"].as_bool().unwrap())
        .collect();
    assert_eq!(new, [false, false, false, true]);
}
