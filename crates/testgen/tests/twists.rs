//! The changed login cascades, and what the generator says about them.

use std::collections::{BTreeMap, HashMap};

use redthread_testgen::{Scenario, Truth, Twist, generate, twisted};

struct Row {
    label: String,
    thread: String,
    success: bool,
    iteration: u64,
}

fn run(twist: Twist) -> (String, Vec<Row>, Truth) {
    let (script, results, truth) = twisted(Scenario::LoginCascade, 1, twist).expect("generates");
    let mut reader = csv::Reader::from_reader(results.as_slice());
    let rows: Vec<Row> = reader
        .records()
        .zip(&truth.iterations)
        .map(|(record, iteration)| {
            let record = record.expect("record");
            Row {
                label: record[2].to_owned(),
                thread: record[5].to_owned(),
                success: &record[7] == "true",
                iteration: *iteration,
            }
        })
        .collect();
    assert_eq!(rows.len(), truth.iterations.len());
    (String::from_utf8(script).expect("text"), rows, truth)
}

/// How often each request fails.
fn failures(rows: &[Row]) -> BTreeMap<&str, u64> {
    let mut failures = BTreeMap::new();
    for row in rows.iter().filter(|row| !row.success) {
        *failures.entry(row.label.as_str()).or_default() += 1;
    }
    failures
}

#[test]
fn no_twist_changes_nothing() {
    for scenario in [Scenario::CleanRun, Scenario::LoginCascade] {
        let plain = generate(scenario, 3).expect("generates");
        let (script, results, truth) = twisted(scenario, 3, Twist::default()).expect("generates");
        assert!(script == plain.script && results == plain.results);
        assert!(truth.skipped.is_empty());
    }
}

#[test]
fn iterations_go_up_by_one_at_the_first_request() {
    let (_, rows, _) = run(Twist::default());
    let mut last: HashMap<&str, u64> = HashMap::new();
    for row in &rows {
        let last = last.entry(&row.thread).or_default();
        let first = row.label == "Set cart reference" || row.label.starts_with("GET /api/stock/");
        assert_eq!(row.iteration, *last + u64::from(first), "{}", row.label);
        *last = row.iteration;
    }
}

#[test]
fn the_next_loop_starts_after_a_failed_login() {
    let (script, rows, truth) = run(Twist {
        next_loop: true,
        ..Twist::default()
    });
    assert!(script.contains(">startnextloop<"));
    let failures = failures(&rows);
    let logins = failures["POST /api/session"];
    assert!(logins > 20);
    assert_eq!(
        failures.into_iter().collect::<Vec<_>>(),
        [("POST /api/session", logins), ("T01_Login", logins)]
    );
    // Everything after the login, and nothing before it.
    let skipped: Vec<&str> = truth
        .skipped
        .iter()
        .map(|(element, times)| {
            assert_eq!(*times, logins, "{element}");
            element.as_str()
        })
        .collect();
    assert_eq!(skipped.len(), 10);
    assert!(skipped.iter().all(|one| !one.contains("T01_Login")));
    assert!(skipped.contains(&"TG_01 - Shoppers > T02_Browse catalogue > GET /api/items"));
}

#[test]
fn an_open_account_answers_without_a_token() {
    let (_, rows, _) = run(Twist {
        open_account: true,
        ..Twist::default()
    });
    let failures = failures(&rows);
    assert!(!failures.contains_key("GET /api/me"));
    assert!(failures.contains_key("GET /api/orders?status=open&page=1"));
}

#[test]
fn a_kept_token_still_works() {
    let (script, rows, _) = run(Twist {
        keeps_token: true,
        ..Twist::default()
    });
    assert!(!script.contains("JSONPostProcessor"));
    let failures = failures(&rows);
    assert_eq!(
        failures.into_keys().collect::<Vec<_>>(),
        ["POST /api/session", "T01_Login"]
    );
}
