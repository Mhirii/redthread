//! What a rule says about the failures of an incident.

use redthread_core::*;

use crate::help::*;
use crate::incidents::*;

/// The login fails, with these codes. Those with `true` failed because of it.
fn failed(codes: &[(&str, u64, bool)]) -> Findings {
    let mut found = login();
    let codes = codes.iter().map(|(code, failures, later)| FailureCode {
        code: (*code).to_owned(),
        message: String::new(),
        failures: *failures,
        is_consequence: *later,
    });
    found.incidents[0].codes = codes.collect();
    found
}

/// Its card on the board, and what is suggested about it.
fn suggested(found: &Findings) -> (Campaign, Vec<Op>) {
    let mut campaign = Campaign::default();
    let mut ids = 10_000;
    let mut new_id = || {
        ids += 1;
        ids
    };
    let cards = cards_for_incidents(&campaign.board, ANA, found, &[], &[], &words(), &mut new_id);
    campaign.try_do(&algorithm(Some(ANA)), cards.ops).unwrap();
    let ops = hypotheses_for(
        &campaign.board,
        ANA,
        found,
        &cards.cards,
        &words(),
        &mut new_id,
    );
    if !ops.is_empty() {
        campaign.try_do(&algorithm(Some(ANA)), ops.clone()).unwrap();
        let again = hypotheses_for(
            &campaign.board,
            ANA,
            found,
            &cards.cards,
            &words(),
            &mut new_id,
        );
        assert_eq!(again, [], "it is suggested once");
    }
    (campaign, ops)
}

/// The title, what was seen, and how sure it is.
fn only(found: &Findings) -> Option<(String, String, Confidence)> {
    let (_, ops) = suggested(found);
    match &ops[..] {
        [] => None,
        [
            Op::Propose {
                ops,
                reason,
                confidence,
                ..
            },
        ] => {
            let [Op::AddNode { content, .. }, Op::AddLink { .. }] = &ops[..] else {
                panic!("not a linked card: {ops:?}");
            };
            assert_eq!(&content.body, reason);
            Some((content.title.clone(), reason.clone(), confidence.unwrap()))
        }
        more => panic!("more than one: {more:?}"),
    }
}

fn says(title: &str, seen: &str, sure: Confidence) -> Option<(String, String, Confidence)> {
    Some((title.to_owned(), seen.to_owned(), sure))
}

const BIND: &str = "Non HTTP response code: java.net.BindException";
const MEMORY: &str = "Non HTTP response code: java.lang.OutOfMemoryError";

#[test]
fn each_kind_of_failure_gives_its_hypothesis() {
    let mut slow = failed(&[("500", 10, false)]);
    slow.incidents[0].timeouts = vec![Timeout {
        of: SampleOf::Element(SESSION),
        after: Millis(30_021),
    }];
    assert_eq!(
        only(&slow),
        says("Gives up", "POST /api/session took 30 s", Confidence::High)
    );
    assert_eq!(
        only(&failed(&[
            (BIND, 6, false),
            (MEMORY, 2, false),
            ("500", 4, false)
        ])),
        says(
            "No room",
            "8 of 12: BindException, OutOfMemoryError",
            Confidence::High
        )
    );
    assert_eq!(
        only(&failed(&[("429", 5, false), ("500", 5, false)])),
        says("Refuses", "5 of 10: 429", Confidence::High)
    );
    assert_eq!(
        only(&failed(&[("502", 4, false), ("504", 6, false)])),
        says("Gateway", "10 of 10: 502, 504", Confidence::Medium)
    );
    assert_eq!(
        only(&failed(&[("503", 7, false)])),
        says("Overloaded", "7 of 7: 503", Confidence::Low)
    );
}

#[test]
fn other_failures_say_nothing_about_the_cause() {
    assert_eq!(only(&failed(&[("500", 10, false)])), None);
    assert_eq!(only(&failed(&[("500", 6, false), ("503", 5, false)])), None);
    // It only failed because the login did.
    assert_eq!(only(&failed(&[("500", 1, false), ("503", 90, true)])), None);
    assert_eq!(only(&login()), None);
}

#[test]
fn a_504_after_a_fixed_time_is_one_suggestion() {
    let mut found = failed(&[("504", 10, false)]);
    found.incidents[0].timeouts = vec![Timeout {
        of: SampleOf::Element(SESSION),
        after: Millis(30_000),
    }];
    let (campaign, ops) = suggested(&found);
    assert_eq!(ops.len(), 1);
    assert_eq!(campaign.board.proposals().len(), 1);
}

#[test]
fn a_new_one_takes_the_place_of_one_that_went_stale() {
    let found = failed(&[("504", 10, false)]);
    let (mut campaign, _) = suggested(&found);
    let symptom = *campaign.board.nodes().keys().next().unwrap();
    let was = *campaign.board.proposals().keys().next().unwrap();
    let edit = Op::EditNode {
        id: symptom,
        title: Some("The login is broken".to_owned()),
        body: None,
    };
    campaign.try_do(&person(ANA), vec![edit]).unwrap();
    let path = ["Shoppers", "T01_Login", "POST /api/session"];
    let card = IncidentCard {
        card: symptom,
        run: found.run,
        path: path.map(str::to_owned).into(),
        signal: Signal::Errors,
        window: found.incidents[0].window,
    };
    let mut ids = 20_000;
    let new_id = || {
        ids += 1;
        ids
    };
    let ops = hypotheses_for(&campaign.board, ANA, &found, &[card], &words(), new_id);
    // Another algorithm may have suggested the old one.
    let reconcile = Actor::Algorithm {
        name: "reconcile".to_owned(),
        version: "1".to_owned(),
        started_by: Some(ANA),
    };
    campaign.try_do(&reconcile, ops).unwrap();
    let proposals = campaign.board.proposals();
    assert_eq!(proposals[&was].status, ProposalStatus::Withdrawn);
    let new: Vec<_> = proposals.values().filter(|it| it.id != was).collect();
    assert_eq!(new.len(), 1);
    assert!(!is_stale(&campaign.board, new[0]));
}

/// Every 10 s from 0 to 20 minutes.
fn every_10_s(value: impl Fn(i64) -> f64) -> Vec<(Timestamp, f64)> {
    let at = |step: i64| (Timestamp::from_millis(step * 10_000), value(step * 10));
    (0..=120).map(at).collect()
}

/// The login is slow from minute 10 on, and this was measured beside it.
fn slow_beside(metrics: &[(&str, Vec<(Timestamp, f64)>)], users: impl Fn(i64) -> u64) -> Findings {
    let mut found = findings(vec![incident(
        vec![fails(SESSION)],
        window(600_000, 1_200_000),
    )]);
    let metric = |(name, points): &(&str, Vec<(Timestamp, f64)>)| Metric {
        name: (*name).to_owned(),
        points: points.clone(),
    };
    found.beside = Beside {
        metrics: metrics.iter().map(metric).collect(),
        users: (0..=20)
            .map(|minute| (Timestamp::from_millis(minute * 60_000), users(minute)))
            .collect(),
    };
    found
}

/// Full from this second on.
fn fills_at(second: i64) -> Vec<(Timestamp, f64)> {
    every_10_s(move |at| if at >= second { 20.0 } else { 6.0 })
}

#[test]
fn a_metric_that_is_full_before_it_gets_slow_is_a_hypothesis() {
    let same = |_| 50;
    assert_eq!(
        only(&slow_beside(&[("connections", fills_at(560))], same)),
        says(
            "connections may be full",
            "connections at 20, 40 s before",
            Confidence::Medium
        )
    );
    assert_eq!(
        only(&slow_beside(&[("connections", fills_at(600))], same)),
        says(
            "connections may be full",
            "connections at 20, at the same time",
            Confidence::Low
        )
    );
}

#[test]
fn small_values_and_long_names_fit() {
    let share = every_10_s(|at| if at >= 560 { 0.0412 } else { 0.01 });
    let long = "pool".repeat(100);
    let (title, seen, _) = only(&slow_beside(&[(&long, share)], |_| 50)).unwrap();
    assert!(title.chars().count() <= 200, "{title}");
    assert!(seen.contains("at 0.0412,"), "{seen}");
}

#[test]
fn other_metrics_say_nothing() {
    let same = |_| 50;
    let counter = every_10_s(|at| at as f64);
    let always = every_10_s(|_| 20.0);
    let none = every_10_s(|_| 0.0);
    let much_earlier = fills_at(200);
    let later = fills_at(700);
    let step = every_10_s(|at| match at {
        ..560 => 10.0,
        560..900 => 20.0,
        _ => 50.0,
    });
    let peak = every_10_s(|at| if (590..=600).contains(&at) { 20.0 } else { 6.0 });
    for (name, points) in [
        ("counter", counter),
        ("always", always),
        ("none", none),
        ("much earlier", much_earlier),
        ("later", later),
        ("peak", peak),
        ("not the highest of the run", step),
    ] {
        assert_eq!(only(&slow_beside(&[(name, points)], same)), None, "{name}");
    }
    let more_users = |minute| if minute >= 9 { 50 } else { 20 };
    let full = [("connections", fills_at(560))];
    assert_eq!(only(&slow_beside(&full, more_users)), None);
}
