//! Whole reports, from a board and results to the file.
#![allow(clippy::unwrap_used, reason = "tests")]

mod help;
mod leaks;
mod noise;
mod paragraphs;
mod scenarios;
mod slides;
mod verdict;

use std::path::PathBuf;

use redthread_core::ReportVersion::{Client, Internal};
use redthread_core::*;
use redthread_report::{ReportRun, Sight, Unexplained, what_matters};

use help::*;

/// `REWRITE_REPORTS=1 cargo test -p redthread-report` writes them again.
fn expect(name: &str, file: &str) {
    // Read when the test runs, not when it is built: worktrees can share a build folder.
    let folder = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let path = folder.join("tests/writer/expected").join(name);
    if std::env::var_os("REWRITE_REPORTS").is_some() {
        std::fs::write(path, file).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(file == expected, "{name} is different now:\n{file}");
}

/// Everything under a heading, up to the next one of its size.
fn part<'a>(file: &'a str, heading: &str) -> &'a str {
    let start = file.find(heading).unwrap_or_else(|| panic!("no {heading}"));
    let rest = &file[start + heading.len()..];
    let size = heading.split(' ').next().unwrap();
    let end = rest.find(&format!("\n{size} ")).unwrap_or(rest.len());
    &rest[..end]
}

fn in_order(text: &str, all: &[&str]) {
    let places: Vec<usize> = all
        .iter()
        .map(|one| {
            text.find(one)
                .unwrap_or_else(|| panic!("no {one:?} in {text}"))
        })
        .collect();
    assert!(places.is_sorted(), "{places:?} in {text}");
}

#[test]
fn a_confirmed_chain_is_one_finding_until_its_cause_is_open_again() {
    let mut desk = login_cascade();
    for id in [SYMPTOM, IDEA, CAUSE, FIX] {
        desk.publish(node(id));
    }
    desk.publish(ItemId::Link(LinkId(3)));
    let (runs, limits) = (runs(true), limits());
    for version in [Internal, Client] {
        let text = file(&desk.sight(version, &CHAIN), &runs, Some(&limits), version);
        let found = part(&text, "## Findings");
        assert_eq!(found.matches("### ").count(), 1);
        in_order(
            found,
            &[
                "1. The index on sessions is missing",
                "Login fails: errors 40%, and 1% is allowed.",
                "Every login waits",
                "Each login reads",
            ],
        );
        assert!(text.contains("We found 1 cause: The index on sessions is missing."));
        in_order(
            part(&text, "## Recommendations"),
            &[
                "Add the index",
                "Not done yet",
                "2 days",
                "It fixes: The index",
                "| Connections | 10 | 50 |",
            ],
        );
    }

    desk.act(vec![confirm(false)]).unwrap();
    // The client still sees it as it was.
    assert_eq!(Sight::new(&desk.board, Client).board.nodes().len(), 4);
    for version in [Internal, Client] {
        let text = file(&desk.sight(version, &CHAIN), &runs, Some(&limits), version);
        for gone in [
            "index",
            "waits",
            "## Findings",
            "## Recommendations",
            "We found",
        ] {
            assert!(!text.contains(gone), "{gone} in {text}");
        }
        assert!(text.contains("the error rate of POST /api/session reached 40%. 1% is allowed."));
    }
}

#[test]
fn a_limit_broken_during_the_whole_test_has_no_time() {
    let mut desk = login_cascade();
    desk.act(vec![confirm(false)]).unwrap();
    let mut runs = runs(true);
    for run in &mut runs {
        let judged = run.result.judged.as_mut().unwrap();
        for incident in &mut judged.detected.incidents {
            for sign in &mut incident.signs {
                sign.whole_test = true;
                sign.window = incident.window;
            }
        }
    }
    let text = file(&desk.sight(Client, &CHAIN), &runs, Some(&limits()), Client);
    let line = "Over the whole test, the error rate of POST /api/session was 40%.";
    assert!(text.contains(line), "{text}");
    // It doesn't belong to a shorter time.
    for run in &mut runs {
        let judged = run.result.judged.as_mut().unwrap();
        for incident in &mut judged.detected.incidents {
            for sign in &mut incident.signs {
                if matches!(sign.measure, Measure::Limit(_)) {
                    sign.window = window(0, 24 * 60 + 13);
                    sign.worst = share(170_000);
                }
            }
        }
    }
    let text = file(&desk.sight(Client, &CHAIN), &runs, Some(&limits()), Client);
    assert!(!text.contains("17%"), "{text}");
}

#[test]
fn a_client_gets_from_the_symptom_to_the_cause_across_an_internal_step() {
    let mut desk = login_cascade();
    for id in [SYMPTOM, CAUSE] {
        desk.publish(node(id));
    }
    // What the client gets instead of the two links.
    let sight = desk.sight(Client, &[(CAUSE, SYMPTOM, 0)]);
    let text = file(&sight, &runs(true), Some(&limits()), Client);
    let found = part(&text, "## Findings");
    in_order(found, &["Login fails:", "Each login reads"]);
    for hidden in [
        "pool",
        "waits",
        "Add the index",
        "## Recommendations",
        "Internal",
    ] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    // Even when the hidden card is named in a thread.
    let sight = desk.sight(Client, &CHAIN);
    let text = file(&sight, &runs(true), Some(&limits()), Client);
    assert!(!text.contains("pool"));
}

#[test]
fn the_earliest_symptom_leads_and_one_sentence_names_the_others() {
    let mut desk = login_cascade();
    desk.add(20, "Search is slow.", "", symptom(LOAD, 9));
    desk.add(21, "The page is empty", "", symptom(LOAD, 3));
    let threads = [(CAUSE, SYMPTOM, 0), (CAUSE, 20, 0), (CAUSE, 21, 0)];
    let text = file(&desk.sight(Internal, &threads), &runs(true), None, Internal);
    in_order(
        part(&text, "## Findings"),
        &[
            "The page is empty: errors 40%",
            "It also led to: Login fails and Search is slow.",
        ],
    );
}

#[test]
fn what_the_client_is_not_told_is_counted() {
    let mut desk = login_cascade();
    let runs = runs(true);
    let missing = |desk: &Desk, theirs: &[(u128, u128, u32)]| {
        let (ours, theirs) = (desk.sight(Internal, &CHAIN), desk.sight(Client, theirs));
        Unexplained::between(&ours, &theirs, &runs)
    };
    // The card names the request, and the limit is on the user action around it.
    let of = |causes, limits| Unexplained { causes, limits };
    assert_eq!(missing(&desk, &[]), of(1, 1));
    desk.publish(node(SYMPTOM));
    desk.publish(node(CAUSE));
    assert_eq!(missing(&desk, &[(CAUSE, SYMPTOM, 0)]), of(0, 0));
}

#[test]
fn only_what_matters_leaves_out_the_other_runs() {
    let desk = login_cascade();
    let mut all = runs(true);
    let mut other = all[0].clone();
    (other.id, other.kind) = (RunId(3), Some(RunKind::Other));
    all.push(other);
    let ids = |sight| -> Vec<RunId> { what_matters(&all, sight).iter().map(|it| it.id).collect() };
    assert_eq!(ids(&desk.sight(Client, &[])), [BASELINE, LOAD]);
    // A clean run after the fix is the best news.
    let mut after = all.clone();
    after[2].result = result(48 * 60, 0);
    assert_eq!(what_matters(&after, &desk.sight(Client, &[])).len(), 3);
    // Nothing is over a limit, nothing was found and there is no baseline.
    let quiet = &all[2..];
    assert_eq!(what_matters(quiet, &desk.sight(Client, &[])).len(), 1);
}

/// A load test in which the login fails, and the same one again without any failure.
fn cascade_and_clean_run() -> Vec<ReportRun> {
    let (all, clean) = (runs(true), runs(true));
    let (mut cascade, mut clean) = (all[1].clone(), clean[0].clone());
    cascade.name = Some("Login cascade".to_owned());
    (clean.id, clean.name) = (RunId(3), Some("Clean run".to_owned()));
    clean.kind = Some(RunKind::Load);
    vec![cascade, clean]
}

#[test]
fn the_summary_says_how_each_run_went_and_what_changed() {
    let desk = Desk::default();
    let mut runs = cascade_and_clean_run();
    let of = |runs: &[_]| file(&desk.sight(Internal, &[]), runs, Some(&limits()), Internal);
    let text = of(&runs);
    let summary = part(&text, "## Summary");
    // 600 of 2,600 requests. The user actions around them don't count again.
    in_order(
        summary,
        &[
            "Login cascade: limits not met. 2 of 2 checked actions went over a limit, and 23.08% of requests failed.",
            "Clean run: limits met. All 2 checked actions stayed within their limits, and 0% of requests failed.",
            "From Login cascade to Clean run, failed requests fell from 23.08% to 0% and user \
             actions over a limit fell from 2 to 0.",
        ],
    );
    assert!(!summary.contains("users"));

    for phase in &mut runs[1].result.phases {
        phase.phase.users = 1_400;
    }
    assert!(of(&runs).contains(" and users rose from 200 to 1,400."));
    // Without limits there is only the other half.
    runs[1].result.judged = None;
    let text = of(&runs);
    assert!(text.contains("couldn't be checked. 0% of requests failed."));
    assert!(!text.contains("over a limit fell"));
    // Nothing changed, so nothing is said.
    let same = vec![runs[0].clone(), runs[0].clone()];
    assert!(!of(&same).contains("From Login cascade to"));
}

#[test]
fn both_reports_say_first_what_never_reached_the_server() {
    let desk = Desk::default();
    let mut runs = runs(true);
    let line =
        "1,200 failed requests never reached the server, or not with everything they needed,";
    for version in [Internal, Client] {
        let of = |runs: &[_]| file(&desk.sight(version, &[]), runs, Some(&limits()), version);
        assert!(!of(&runs).contains("never reached"));
        runs[1].result.own_failures = 1_200;
        let text = of(&runs);
        assert_eq!(text.matches(line).count(), 1, "{text}");
        // Before everything else about that run, and not beside the other one.
        let (before, _) = text.split_once(line).unwrap();
        let heading = before.trim_end().lines().next_back().unwrap();
        assert!(heading.starts_with('#'), "{heading}");
        assert!(
            heading.contains(runs[1].name.as_deref().unwrap()),
            "{heading}"
        );
        runs[1].result.own_failures = 0;
    }
}

#[test]
fn later_failures_name_the_request_in_which_they_began() {
    let desk = Desk::default();
    let mut runs = runs(true);
    let sight = desk.sight(Internal, &[]);
    let of = |runs: &[_]| file(&sight, runs, Some(&limits()), Internal);
    let here = "It failed 120 times, most often with 503 Service Unavailable. \
                300 later requests that need it failed too.";
    assert!(of(&runs).contains(here));
    let incident = |runs: &mut [ReportRun]| {
        let judged = runs[1].result.judged.as_mut().unwrap();
        judged.detected.incidents[0].clone()
    };
    let mut slow = incident(&mut runs);
    slow.signal = Signal::Latency;
    slow.signs = vec![slowness()];
    let mut tell = |incident| {
        let judged = runs[1].result.judged.as_mut().unwrap();
        judged.detected.incidents = vec![incident];
        of(&runs)
    };
    let text = tell(slow.clone());
    assert!(
        text.contains("At the same time, POST /api/session"),
        "{text}"
    );
    assert!(text.contains("300 later requests that need it failed too."));
    // Without such a request there is no number.
    slow.began = None;
    let text = tell(slow);
    assert!(!text.contains("failed too"), "{text}");
}

#[test]
fn a_client_reads_the_user_action_in_which_later_failures_began() {
    let desk = Desk::default();
    let mut runs = runs(true);
    let judged = runs[1].result.judged.as_mut().unwrap();
    let mut slow = judged.detected.incidents[0].clone();
    slow.signal = Signal::Latency;
    slow.signs = vec![slowness()];
    judged.detected.incidents = vec![slow];
    let text = file(&desk.sight(Client, &[]), &runs, Some(&limits()), Client);
    let began = text.lines().find(|line| line.contains("At the same time,"));
    let began = began.unwrap_or_else(|| panic!("{text}"));
    assert!(began.contains("(one of its requests) failed"), "{began}");
    assert!(!began.contains("POST"), "{began}");
}

#[test]
fn a_client_gets_rows_of_user_actions_only() {
    let desk = Desk::default();
    let mut runs = cascade_and_clean_run();
    let of = |version, runs: &[_]| file(&desk.sight(version, &[]), runs, Some(&limits()), version);
    let row = "| Login \\> POST /api/session |";
    assert!(of(Internal, &runs).contains(row));
    let theirs = of(Client, &runs);
    assert!(theirs.contains("| Login |") && theirs.contains("| Pay |"));
    let is_request = |line: &&str| line.starts_with('|') && line.contains("POST");
    assert_eq!(theirs.lines().find(is_request), None);
    // A run without user actions would have no rows at all.
    for run in &mut runs {
        let figures = &mut run.result.figures;
        figures.retain(|it| it.kind == SampleKind::Request);
    }
    assert!(of(Client, &runs).lines().any(|line| is_request(&line)));
}

#[test]
fn no_sentence_names_a_phase() {
    let desk = login_cascade();
    for version in [Internal, Client] {
        let text = file(
            &desk.sight(version, &CHAIN),
            &runs(true),
            Some(&limits()),
            version,
        );
        assert!(text.contains("From 10:08 to 10:13, the error rate of"));
        for phase in ["steady", "ramp", "during", "phase", "climb"] {
            assert!(!text.contains(phase), "{phase} in {text}");
        }
    }
}

#[test]
fn time_that_is_left_out_is_named_once_per_run() {
    let mut runs = runs(true);
    let desk = Desk::default();
    let of = |runs: &[_]| file(&desk.sight(Internal, &[]), runs, Some(&limits()), Internal);
    assert!(!of(&runs).contains("not included"));
    let window = runs[1].result.phases[0].phase.window;
    runs[1].result.left_out = vec![window];
    let text = of(&runs);
    assert_eq!(text.matches("is not included in these numbers.").count(), 1);
    assert!(part(&text, "### Load test").contains("The time from "));
}

#[test]
fn each_scenario_has_its_own_table_and_sentences() {
    let mut runs = runs(true);
    let result = &mut runs[1].result;
    let totals = |samples| Totals {
        samples,
        failures: 3,
        average: Millis(1_234),
        p90: Millis(2_345),
        p95: Millis(3_456),
        p99: Millis(4_567),
    };
    let rows = |from: usize, to| {
        let figures = result.figures[from..to].iter();
        let row = figures.map(|it| ScenarioRow {
            of: it.of.clone(),
            kind: it.kind,
            totals: totals(it.samples),
            broke: vec![Limit::Average(Millis(1_000))],
        });
        row.collect::<Vec<_>>()
    };
    let scenario = |name: Option<&str>, samples, share: Option<u32>, rows| Scenario {
        name: name.map(str::to_owned),
        actions: 2,
        share: share.map(|it| Ratio::new(it).unwrap()),
        points: Vec::new(),
        all: Some(totals(samples)),
        rows,
    };
    result.scenarios = vec![
        scenario(None, 5_000, None, rows(0, 5)),
        scenario(Some("Shoppers"), 4_000, Some(750_000), rows(0, 2)),
        scenario(Some("Buyers"), 1_000, Some(250_000), rows(2, 5)),
    ];
    let desk = Desk::default();
    let text = file(&desk.sight(Internal, &[]), &runs, Some(&limits()), Internal);
    assert!(text.contains("| Shoppers | 2 | 75.0% |"));
    let run = part(&text, "### Load test");
    let failed = "23.08% of requests and 0.06% of user actions failed.";
    assert!(part(&text, "## Summary").contains(failed), "{text}");
    // The totals are never the sum of the rows, which count some samples twice.
    in_order(
        run,
        &[
            "| All user actions | 0.1 | 5,000 |",
            "| Shoppers | 0.1 | 4,000 |",
            "#### Shoppers",
        ],
    );
    let first = part(run, "#### Shoppers");
    assert!(first.contains("POST /api/session reached 40%") && !first.contains("Pay"));
    assert!(first.contains("| Login | 0.2 | 1,500 | **1.23** | 2.35 | 3.46 | 4.57 |"));
    let second = part(run, "#### Buyers");
    assert!(second.contains("Pay became slower") && !second.contains("Login"));
    assert_eq!(text.matches("POST /api/session reached").count(), 1);
    // What failed in one scenario is said beside what was slow in another at the same time.
    let judged = runs[1].result.judged.as_mut().unwrap();
    let incident = &mut judged.detected.incidents[0];
    (incident.signal, incident.signs) = (Signal::Latency, vec![slowness()]);
    let text = file(&desk.sight(Internal, &[]), &runs, Some(&limits()), Internal);
    let second = part(part(&text, "### Load test"), "#### Buyers");
    assert!(
        second.contains("POST /api/session failed 120 times"),
        "{second}"
    );
}

#[test]
fn reports_stay_as_they_were() {
    let mut found = login_cascade();
    for id in [SYMPTOM, CAUSE, FIX] {
        found.publish(node(id));
    }
    found.publish(ItemId::Link(LinkId(3)));
    let nothing = Desk::default();
    let limits = limits();
    let across = [(CAUSE, SYMPTOM, 0)];
    let ours = found.sight(Internal, &CHAIN);
    expect(
        "cause-internal.md",
        &file(&ours, &runs(true), Some(&limits), Internal),
    );
    let theirs = found.sight(Client, &across);
    expect(
        "cause-client.md",
        &file(&theirs, &runs(true), Some(&limits), Client),
    );
    let empty = nothing.sight(Client, &[]);
    expect(
        "no-cause.md",
        &file(&empty, &runs(true), Some(&limits), Client),
    );
    expect("no-limits.md", &file(&empty, &runs(false), None, Client));
    expect("no-results.md", &file(&empty, &[], None, Client));
}

#[test]
fn the_summary_says_how_much_each_run_takes() {
    let mut runs = runs(true);
    let login = runs[1].result.elements[0].id;
    runs[1].result.capacity = Some(Capacity::UpTo {
        kept: HeldLoad {
            users: 800,
            throughput: Some(46_200),
            unchecked: 1,
        },
        broke: Broke {
            users: 1_000,
            how: HowItBroke::OverLimit,
            of: vec![SampleOf::Element(login)],
        },
        kept_again: None,
    });
    let desk = Desk::default();
    let text = |runs: &[ReportRun], version| {
        file(&desk.sight(version, &[]), runs, Some(&limits()), version)
    };
    for version in [Internal, Client] {
        in_order(
            part(&text(&runs, version), "## Summary"),
            &[
                "Load test: limits not met. 2 of 2 checked actions",
                "Kept its limits up to 800 users and 46 requests/s. 1 limit couldn't be checked there. At 1,000 users, Login went over.",
            ],
        );
    }
    runs[1].load_generator_decides = true;
    let text = text(&runs, Internal);
    assert!(text.contains("because the load generator itself had problems."));
    assert!(!text.contains("800 users"));
}
