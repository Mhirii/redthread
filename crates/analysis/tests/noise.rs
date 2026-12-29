//! How far a request moves on its own, within the baseline.

use redthread_core::{AgainstBaseline, AsAWhole};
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
async fn runs_that_differ_as_a_whole_have_no_noise() {
    // The baseline moves a lot on its own, by more than what follows.
    let run = async |elapsed: &dyn Fn(usize, i64) -> i64| {
        let results = results(4, 900, 60, |request, _, second| {
            (elapsed(request, second), true)
        });
        found(script(4).as_bytes(), results.as_bytes(), NO_LIMIT).await
    };
    let restless = |_, second| if second < 600 { 1_000 } else { 9_000 };
    let baseline = run(&restless).await;
    let same = run(&restless).await.summary.against(&baseline.summary);
    assert!(same.noise.is_some_and(|noise| noise >= 700));
    assert_eq!(same.as_a_whole, None);

    let against = async |elapsed: &dyn Fn(usize, i64) -> i64| {
        let comparison = run(elapsed).await.summary.against(&baseline.summary);
        assert_eq!(comparison.noise, None);
        let mut alone = comparison.differences.iter().map(|one| one.moved_alone);
        assert!(alone.all(|one| one.is_none()));
        assert!(!comparison.differences.is_empty());
        comparison.as_a_whole
    };
    assert_eq!(against(&|_, _| 300).await, Some(AsAWhole::Faster));
    assert_eq!(against(&|_, _| 3_000).await, Some(AsAWhole::Slower));
    let mixed = |request, _| if request < 2 { 300 } else { 3_000 };
    assert_eq!(against(&mixed).await, Some(AsAWhole::Mixed));
}

#[tokio::test]
async fn a_few_milliseconds_are_no_other_run() {
    let run = async |elapsed: i64| {
        let results = results(4, 900, 60, |_, _, _| (elapsed, true));
        found(script(4).as_bytes(), results.as_bytes(), NO_LIMIT).await
    };
    let comparison = run(13).await.summary.against(&run(10).await.summary);
    assert_eq!(comparison.as_a_whole, None);
    assert!(comparison.noise.is_some());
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
