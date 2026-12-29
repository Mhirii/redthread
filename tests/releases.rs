//! How the same test of a project went from one run to the next.

use redthread_core::Role;
use redthread_testgen::{Scenario, generate};
use redthread_tests::desk::Desk;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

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
