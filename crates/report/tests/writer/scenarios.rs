//! The same user action in several scenarios, and how many users each of them has.

use redthread_core::ReportVersion::{Client, Internal};
use redthread_core::*;
use redthread_report::ReportRun;

use crate::help::*;
use crate::part;

const SLOW: Limit = Limit::Percentile(Percentile::P90, Millis(8_000));

fn submit(scenario: u128) -> ElementId {
    ElementId(300 + scenario)
}

/// Four scenarios that number the same user action differently, each with its p90.
fn run(times: [u64; 4]) -> Vec<ReportRun> {
    let mut run = runs(true).remove(1);
    let result = &mut run.result;
    let judged = result.judged.as_mut().unwrap();
    judged.verdicts.verdicts.clear();
    result.elements.clear();
    result.scenarios.clear();
    let start = result.phases[0].phase.window.start();
    let names = ["Staff", "Buyers", "Partners", "Guests"];
    for (at, (name, millis)) in (0..).zip(names.into_iter().zip(times)) {
        let login = ElementId(400 + at);
        let mut rows = Vec::new();
        for (id, action, millis) in [
            (login, format!("{}01 - Login", &name[..1]), 20_000),
            (
                submit(at),
                format!("{}{}_Submit order", &name[..1], 3 + at),
                millis,
            ),
        ] {
            result.elements.push(NamedElement {
                id,
                names: vec![name.to_owned(), action],
                is_transaction: true,
            });
            let outcome = if millis > 8_000 {
                Outcome::Broken
            } else {
                Outcome::Kept
            };
            judged
                .verdicts
                .verdicts
                .push(verdict(id, SLOW, time(millis), outcome));
            rows.push(ScenarioRow {
                of: SampleOf::Element(id),
                kind: SampleKind::UserAction,
                totals: Totals {
                    samples: 100,
                    failures: 0,
                    average: Millis(millis),
                    p90: Millis(millis),
                    p95: Millis(millis),
                    p99: Millis(millis),
                },
                broke: Vec::new(),
            });
        }
        let users = [60, 25, 10, 5][usize::try_from(at).unwrap()];
        result.scenarios.push(Scenario {
            name: Some(name.to_owned()),
            actions: 2,
            share: None,
            points: vec![ScenarioPoint {
                at: start,
                users: Some(users),
                average: None,
                samples: 0,
                failures: 0,
            }],
            all: None,
            rows,
        });
    }
    vec![run]
}

/// A lookup without an index, which makes this user action slow.
fn desk(titles: &[&str]) -> (Desk, Vec<(u128, u128, u32)>) {
    let mut desk = login_cascade();
    let mut threads = Vec::new();
    for (id, title) in (50..).zip(titles) {
        let mut kind = symptom(LOAD, 3 + i64::try_from(id).unwrap() - 50);
        if let NodeKind::Symptom {
            measured, affected, ..
        } = &mut kind
        {
            let measured = measured.as_mut().unwrap();
            measured.metric = "p90".to_owned();
            (measured.value, measured.limit) = (time(11_400), Some(time(8_000)));
            *affected = vec!["B01 - Login".to_owned(), "B4_Submit order".to_owned()];
        }
        desk.add(id, title, "", kind);
        desk.publish(node(id));
        threads.push((CAUSE, id, 0));
    }
    desk.publish(node(CAUSE));
    (desk, threads)
}

fn findings(
    desk: &(Desk, Vec<(u128, u128, u32)>),
    runs: &[ReportRun],
    version: ReportVersion,
) -> String {
    let text = file(
        &desk.0.sight(version, &desk.1),
        runs,
        Some(&limits()),
        version,
    );
    part(&text, "## Findings").to_owned()
}

#[test]
fn a_finding_names_every_scenario_in_which_the_user_action_was_over_its_limit() {
    let desk = desk(&["Submit order is slow"]);
    for version in [Internal, Client] {
        let found = findings(&desk, &run([9_100, 10_900, 9_800, 5_000]), version);
        let says = "Over the whole test, p90 of Submit order was over its limit in 3 \
                    scenarios: Buyers 10.9 s, Partners 9.8 s and Staff 9.1 s.";
        assert!(found.contains(says), "{found}");
        assert_eq!(found.matches("### ").count(), 1);
        assert!(!found.contains("Login"));
        // Only one of them says nothing new.
        let found = findings(&desk, &run([9_100, 5_000, 5_000, 5_000]), version);
        assert!(!found.contains("Over the whole test"));
        // Another limit is further over, but only in one of them.
        let mut runs = run([9_100, 10_900, 9_800, 5_000]);
        let judged = runs[0].result.judged.as_mut().unwrap();
        let average = Limit::Average(Millis(1_000));
        let over = verdict(submit(1), average, time(4_000), Outcome::Broken);
        judged.verdicts.verdicts.push(over);
        assert!(findings(&desk, &runs, version).contains(says));
    }
    // Someone called the card something else.
    let desk = self::desk(&["The evening was slow"]);
    let found = findings(&desk, &run([9_100, 10_900, 9_800, 5_000]), Internal);
    assert!(!found.contains("Over the whole test"));
}

#[test]
fn a_finding_names_each_title_once() {
    let runs = run([9_100, 10_900, 9_800, 5_000]);
    let same = desk(&[
        "Submit order is slow",
        "Submit order is slow",
        "Submit order is slow.",
    ]);
    let found = findings(&same, &runs, Internal);
    assert_eq!(found.matches("Submit order is slow").count(), 1);
    assert!(!found.contains("It also led to"));
    let more = desk(&["Submit order is slow", "Search is slow", "Search is slow"]);
    let found = findings(&more, &runs, Internal);
    assert!(found.contains("It also led to: Search is slow."), "{found}");
}

#[test]
fn the_share_of_users_is_measured_when_the_script_does_not_say_it() {
    let mut runs = run([1, 1, 1, 1]);
    let desk = Desk::default();
    let of = |runs: &[ReportRun]| file(&desk.sight(Client, &[]), runs, None, Client);
    let text = of(&runs);
    for row in [
        "| Staff | 2 | 60.0% |",
        "| Buyers | 2 | 25.0% |",
        "| Guests | 2 | 5.0% |",
    ] {
        assert!(text.contains(row), "{text}");
    }
    // One that never ran had no users.
    let mut fewer = runs.clone();
    fewer[0].result.scenarios[3].rows.clear();
    fewer[0].result.scenarios[3].points.clear();
    let text = of(&fewer);
    assert!(text.contains("| Buyers | 2 | 26.3% |"), "{text}");
    assert!(text.contains("| Guests | 2 | – |"), "{text}");
    // Shares of two runs don't add up, so all of them are those of the newest.
    let mut two = runs.clone();
    two.extend(runs.clone());
    two[1].result.scenarios.remove(0);
    let text = of(&two);
    assert!(text.contains("| Staff | 2 | – |"), "{text}");
    assert!(text.contains("| Buyers | 2 | 62.5% |"), "{text}");
    // Planned ones are never mixed with measured ones.
    runs[0].result.scenarios[0].share = Some(Ratio::new(500_000).unwrap());
    let text = of(&runs);
    assert!(text.contains("| Staff | 2 | 50.0% |") && text.contains("| Buyers | 2 | – |"));
    for scenario in &mut runs[0].result.scenarios {
        scenario.share = None;
        scenario.points.clear();
    }
    let text = of(&runs);
    assert!(text.contains("| Staff | 2 |\n") && !text.contains("Share of users"));
}
