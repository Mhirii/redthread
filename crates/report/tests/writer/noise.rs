//! What a client doesn't have to read: requests inside a user action, the limits of something else,
//! and slow moments that are far below every limit.

use redthread_core::ReportVersion::{Client, Internal};
use redthread_core::*;
use redthread_report::ReportRun;

use crate::help::*;

const P90: Measure = Measure::Percentile(Percentile::P90);
const SLOW: Limit = Limit::Percentile(Percentile::P90, Millis(8_000));

/// A load test with this incident. Both user actions have a limit of 8 s.
fn with_incident(signs: Vec<Sign>, course: Course, breaks: Breaks) -> Vec<ReportRun> {
    let mut run = runs(true).remove(1);
    let judged = run.result.judged.as_mut().unwrap();
    judged.verdicts.verdicts = vec![
        verdict(LOGIN, SLOW, time(9_000), Outcome::Broken),
        verdict(PAY, SLOW, time(7_000), Outcome::Kept),
    ];
    judged.detected.notes.clear();
    judged.against = None;
    let incident = &mut judged.detected.incidents[0];
    incident.signal = Signal::Latency;
    incident.consequences.clear();
    (incident.signs, incident.course, incident.breaks) = (signs, course, breaks);
    vec![run]
}

fn text(runs: &[ReportRun], version: ReportVersion) -> String {
    file(
        &Desk::default().sight(version, &[]),
        runs,
        Some(&limits()),
        version,
    )
}

#[test]
fn a_short_slow_moment_far_below_its_limit_is_not_for_the_client() {
    let moment = |worst, course| {
        let slow = sign(PAY_POST, P90, time(100), time(worst));
        with_incident(vec![slow], course, Breaks::Nothing)
    };
    let short = moment(390, Course::Spike);
    assert!(text(&short, Internal).contains("p90 of POST /api/orders reached 390 ms."));
    assert!(!text(&short, Client).contains("390 ms"));
    let close = moment(7_000, Course::Spike);
    let until_the_end = moment(390, Course::Shift);
    for (runs, value) in [(&close, "7 s"), (&until_the_end, "390 ms")] {
        let says = format!("p90 of Pay (one of its requests) reached {value}.");
        assert!(text(runs, Client).contains(&says), "{}", text(runs, Client));
        assert!(text(runs, Internal).contains(&format!("POST /api/orders reached {value}.")));
    }
    // Nobody can say that it is far below when it has no limit.
    let mut without = short;
    let judged = without[0].result.judged.as_mut().unwrap();
    judged.verdicts.verdicts.pop();
    assert!(text(&without, Client).contains("reached 390 ms."));
}

#[test]
fn the_limit_of_something_else_is_never_told_for_a_slow_request() {
    let request = sign(PAY_POST, P90, time(700), time(11_400));
    let login = sign(LOGIN, Measure::Limit(SLOW), time(8_000), time(9_000));
    let runs = with_incident(
        vec![request.clone(), login.clone()],
        Course::Burst,
        Breaks::Window,
    );
    for version in [Internal, Client] {
        let text = text(&runs, version);
        assert!(text.contains("reached 11.4 s."), "{text}");
        assert!(!text.contains("reached 11.4 s. 8 s is allowed."));
        assert!(!text.contains("of Login reached"));
    }
    // The user action around it was over its own.
    let pay = sign(PAY, Measure::Limit(SLOW), time(8_000), time(12_000));
    // A limit for errors is about something else.
    let errors = Limit::ErrorRate(Ratio::new(10_000).unwrap());
    let failed = sign(PAY, Measure::Limit(errors), share(10_000), share(50_000));
    let runs = with_incident(
        vec![request, login, failed, pay],
        Course::Burst,
        Breaks::Window,
    );
    for version in [Internal, Client] {
        let says = "p90 of Pay reached 12 s. 8 s is allowed.";
        assert!(text(&runs, version).contains(says));
    }
}

#[test]
fn a_client_reads_no_name_of_a_request_inside_a_user_action() {
    let mut runs = runs(true);
    let judged = runs[1].result.judged.as_mut().unwrap();
    let incident = &mut judged.detected.incidents[0];
    incident.signs = vec![
        sign(POST, Measure::Errors, share(0), share(400_000)),
        sign(LOGIN, Measure::Errors, share(0), share(390_000)),
    ];
    let slower = |of| sign(of, P90, time(900), time(1_800));
    judged.detected.notes[0].signs = vec![slower(PAY_POST), slower(POST), slower(LOGIN)];
    let comparison = &mut judged.against.as_mut().unwrap().comparison;
    for (difference, of) in comparison.differences.iter_mut().zip([PAY_POST, POST]) {
        difference.of = SampleOf::Element(of);
        difference.kind = SampleKind::Request;
    }
    let ours = text(&runs, Internal);
    let theirs = text(&runs, Client);
    for says in [
        "the error rate of Login reached 39%.",
        "Pay (one of its requests) and Login became slower with more users",
        "Pay (one of its requests) was 34% slower.",
    ] {
        assert!(theirs.contains(says), "{says} in {theirs}");
    }
    for name in ["POST /api/session", "POST /api/orders"] {
        assert!(ours.contains(name));
        assert!(!theirs.contains(name), "{name} in {theirs}");
    }
    // The client agreed to this one by its name.
    let judged = runs[1].result.judged.as_mut().unwrap();
    let own = verdict(PAY_POST, SLOW, time(700), Outcome::Kept);
    judged.verdicts.verdicts.push(own);
    assert!(text(&runs, Client).contains("POST /api/orders was 34% slower."));
}
