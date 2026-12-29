//! What each run is called: its limits met or not, and what that means.

use redthread_core::ReportVersion::{Client, Internal};
use redthread_core::*;
use redthread_report::{ReportRun, RunFacts, Stat, stats};

use crate::help::*;
use crate::{in_order, part};

fn held(users: u64, unchecked: usize) -> HeldLoad {
    HeldLoad {
        users,
        throughput: None,
        unchecked,
    }
}

fn broke(how: HowItBroke) -> Broke {
    Broke {
        users: 500,
        how,
        of: vec![runs(false)[0].result.elements[0].id]
            .into_iter()
            .map(SampleOf::Element)
            .collect(),
    }
}

fn up_to(how: HowItBroke) -> Option<Capacity> {
    Some(Capacity::UpTo {
        kept: held(300, 0),
        broke: broke(how),
        kept_again: None,
    })
}

const fn at_least(users: u64, unchecked: usize) -> Option<Capacity> {
    Some(Capacity::AtLeast {
        kept: HeldLoad {
            users,
            throughput: None,
            unchecked,
        },
        is_highest: true,
    })
}

/// A load test that keeps its limits, or breaks them. Each has two checked user actions.
fn run(is_over: bool, capacity: Option<Capacity>) -> ReportRun {
    let mut runs = runs(true);
    let mut run = runs.remove(usize::from(is_over));
    (run.id, run.name) = (LOAD, Some("Evening".to_owned()));
    run.kind = Some(RunKind::Load);
    run.result.capacity = capacity;
    run
}

fn verdicts(run: &mut ReportRun) -> &mut SlaVerdicts {
    &mut run.result.judged.as_mut().unwrap().verdicts
}

fn summary(run: &ReportRun, version: ReportVersion) -> String {
    let text = file(
        &Desk::default().sight(version, &[]),
        std::slice::from_ref(run),
        Some(&limits()),
        version,
    );
    part(&text, "## Summary").to_owned()
}

#[test]
fn each_run_says_whether_it_met_its_limits() {
    let kept = "All 2 checked actions stayed within their limits, and 0% of requests failed.";
    let over = "2 of 2 checked actions went over a limit, and 23.08% of requests failed.";
    let handled = "The application handled this load of 200 users within the agreed limits.";
    let not_handled =
        "The application didn't handle this load, up to 500 users, within the agreed limits.";
    let with = |is_over, capacity, change: &dyn Fn(&mut ReportRun)| {
        let mut run = run(is_over, capacity);
        change(&mut run);
        run
    };
    let same = |_: &mut ReportRun| {};
    let few = |run: &mut ReportRun| {
        for it in &mut verdicts(run).verdicts {
            it.run.outcome = Outcome::TooFew;
        }
    };
    let never_ran = |run: &mut ReportRun| {
        let id = run.result.elements[4].id;
        verdicts(run).without_samples = vec![id];
    };
    let highest = at_least(200, 0);
    let cases: Vec<(ReportRun, String)> = vec![
        (
            with(false, highest.clone(), &|run| run.load_generator_decides = true),
            "can't be judged, because the load generator itself had problems. 0% of requests failed.".to_owned(),
        ),
        (
            with(true, highest.clone(), &|run| run.result.own_failures_decide = true),
            "can't be judged, because the load generator itself had problems. 23.08% of requests failed.".to_owned(),
        ),
        (
            with(false, None, &few),
            "can't be judged, because there were too few samples. 0% of requests failed.".to_owned(),
        ),
        (
            with(false, None, &|run| run.result.judged = None),
            "can't be judged, because the limits couldn't be checked. 0% of requests failed.".to_owned(),
        ),
        (
            with(true, highest.clone(), &same),
            format!("limits not met over the whole test. {over}"),
        ),
        (
            with(true, up_to(HowItBroke::OverLimit), &same),
            format!("limits not met. {over} {not_handled}"),
        ),
        (
            with(true, up_to(HowItBroke::Drift), &same),
            format!("limits not met. {over}"),
        ),
        (with(true, None, &same), format!("limits not met. {over}")),
        (
            with(true, up_to(HowItBroke::OverLimit), &|run| run.kind = Some(RunKind::Stress)),
            format!("limits not met. {over}"),
        ),
        (
            with(true, None, &|run| run.kind = Some(RunKind::Baseline)),
            format!("limits not met. {over} The limits were already broken in the run that the others are compared with."),
        ),
        (
            with(false, up_to(HowItBroke::OverLimit), &same),
            format!("limits met over the whole test, but not at every load. {kept}"),
        ),
        (
            with(false, up_to(HowItBroke::Drift), &same),
            format!("limits met over the whole test. {kept}"),
        ),
        (
            with(false, highest.clone(), &never_ran),
            format!("limits met, as far as they could be checked. {kept}"),
        ),
        (
            with(false, highest.clone(), &same),
            format!("limits met. {kept} {handled}"),
        ),
        (
            with(false, at_least(200, 1), &same),
            format!("limits met. {kept}"),
        ),
        (with(false, None, &same), format!("limits met. {kept}")),
    ];
    for (run, says) in cases {
        for version in [Internal, Client] {
            let text = summary(&run, version);
            let line = text.lines().find(|it| it.starts_with("Evening:"));
            assert_eq!(line, Some(format!("Evening: {says}").as_str()));
        }
    }
}

#[test]
fn a_run_that_fails_quickly_handled_nothing() {
    let mut run = run(false, at_least(200, 0));
    run.result.figures[1].failures = 600;
    // Its limit for errors was checked.
    assert!(summary(&run, Client).contains("handled this load"));
    verdicts(&mut run)
        .verdicts
        .retain(|it| !matches!(it.limit, Limit::ErrorRate(_)));
    let text = summary(&run, Client);
    assert!(text.contains("Evening: limits met.") && !text.contains("handled this load"));
    // Results can have user actions only.
    for figure in &mut run.result.figures {
        figure.kind = SampleKind::UserAction;
    }
    let text = summary(&run, Client);
    assert!(text.contains("Evening: limits met.") && !text.contains("handled this load"));
    // And a run without a share of failed requests still has its line.
    run.load_generator_decides = true;
    assert!(summary(&run, Client).contains("Evening: can't be judged"));
}

#[test]
fn nothing_speaks_about_the_limits_of_a_run_that_cannot_be_judged() {
    let mut runs = runs(true);
    runs[1].load_generator_decides = true;
    let desk = Desk::default();
    let sight = desk.sight(Internal, &[]);
    let text = file(&sight, &runs, Some(&limits()), Internal);
    let summary = part(&text, "## Summary");
    assert!(summary.contains("All 2 checked actions stayed within the agreed limits."));
    assert!(summary.contains("failed requests rose from 0% to 23.08%."));
    assert!(!summary.contains("over a limit"));
    in_order(
        part(&text, "### Load test"),
        &["Can't be judged, because the load generator itself had problems."],
    );
    let limits = limits();
    let zone = jiff::tz::TimeZone::UTC;
    let facts = redthread_report::Facts {
        project: "",
        campaign: "",
        sight: &sight,
        runs: &runs[1..],
        limits: Some(&limits),
        calculation: 1,
        zone: &zone,
    };
    let strip = RunFacts::of(&runs[1], &facts, &words());
    assert!(strip.cannot_be_judged && strip.over.is_none());
    let stats = stats(&facts, &words());
    assert!(
        stats
            .iter()
            .all(|Stat { name, .. }| !name.contains("limit"))
    );
}
