//! How far a request moves on its own, within the baseline.

use redthread_core::AgainstBaseline;
use redthread_testgen::{Scenario, generate};

use crate::incidents::{NO_LIMIT, found, results, script};

/// `A0` is 60% slower in the second half, `A1` never moves, and `A2` is 10% slower.
fn restless(seconds: i64) -> String {
    results(3, seconds, 60, |request, number, second| {
        let usual = 100 + number * 4;
        let is_late = second >= seconds / 2;
        let elapsed = match request {
            0 if is_late => usual * 16 / 10,
            2 if is_late => usual * 11 / 10,
            _ => usual,
        };
        (elapsed, true)
    })
}

/// The run after it, where `A0` is always that slow.
async fn against_restless(seconds: i64) -> AgainstBaseline {
    let slow = results(3, seconds, 60, |request, number, _| {
        let usual = 100 + number * 4;
        let elapsed = if request == 0 { usual * 16 / 10 } else { usual };
        (elapsed, true)
    });
    let script = script(3);
    let baseline = found(script.as_bytes(), restless(seconds).as_bytes(), NO_LIMIT).await;
    let run = found(script.as_bytes(), slow.as_bytes(), NO_LIMIT).await;
    run.summary.against(&baseline.summary)
}

#[tokio::test]
async fn a_difference_below_what_the_request_does_alone_says_so() {
    let comparison = against_restless(900).await;
    let [difference] = &comparison.differences[..] else {
        panic!("not one difference: {:#?}", comparison.differences);
    };
    assert!(!difference.is_better);
    assert!(
        matches!(difference.moved_alone, Some(59..=62)),
        "{difference:?}"
    );
    // The middle one of three requests.
    assert!(
        matches!(comparison.noise, Some(9..=12)),
        "{:?}",
        comparison.noise
    );
    // It never takes the difference away.
    assert_eq!(comparison.incidents.len(), 1);
}

#[tokio::test]
async fn a_short_level_says_nothing() {
    let comparison = against_restless(270).await;
    assert_eq!(comparison.noise, None);
    let mut alone = comparison.differences.iter().map(|one| one.moved_alone);
    assert!(alone.all(|one| one.is_none()));
}

#[tokio::test]
async fn a_real_regression_has_no_note() {
    let clean = generate(Scenario::CleanRun, 1).expect("a scenario");
    let clean = found(&clean.script, &clean.results, clean.slas).await;
    let slow = generate(Scenario::Regression, 1).expect("a scenario");
    let slow = found(&slow.script, &slow.results, slow.slas).await;
    let comparison = slow.summary.against(&clean.summary);
    assert!(comparison.noise.is_some());
    assert!(!comparison.differences.is_empty());
    for difference in &comparison.differences {
        assert_eq!(difference.moved_alone, None, "{difference:?}");
    }
}
