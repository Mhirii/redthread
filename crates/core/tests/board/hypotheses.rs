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
        failures: 9,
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
        failures: 10,
    }];
    let (campaign, ops) = suggested(&found);
    assert_eq!(ops.len(), 1);
    assert_eq!(campaign.board.proposals().len(), 1);
}

/// So many failures of a request took 30 s.
fn gave_up(of: ElementId, failures: u64) -> Timeout {
    Timeout {
        of: SampleOf::Element(of),
        after: Millis(30_000),
        failures,
    }
}

/// The title of the card that each suggestion is linked to, and what was seen.
fn linked(found: &Findings) -> Vec<(String, String)> {
    let (campaign, ops) = suggested(found);
    let all = ops.iter().map(|op| {
        let Op::Propose { ops, reason, .. } = op else {
            panic!("not a suggestion: {op:?}");
        };
        let [_, Op::AddLink { to, .. }] = &ops[..] else {
            panic!("no link: {ops:?}");
        };
        let title = campaign.board.nodes()[to].content.title.clone();
        (title, reason.clone())
    });
    all.collect()
}

#[test]
fn a_timeout_of_a_few_failures_does_not_explain_the_others() {
    // The login is refused, and 9 of 10 failures of the page took 30 s.
    let mut found = findings(vec![incident(
        vec![fails(SESSION), fails(ME)],
        window(100, 200),
    )]);
    found.incidents[0].codes = failed(&[("401", 130, false), ("504", 10, false)]).incidents[0]
        .codes
        .clone();
    found.incidents[0].timeouts = vec![gave_up(ME, 9)];
    assert_eq!(linked(&found), []);
    let (campaign, _) = suggested(&found);
    let card = campaign.board.nodes().values().next().unwrap();
    let NodeKind::Symptom { cut_off, .. } = card.content.kind else {
        panic!("not a symptom: {card:?}");
    };
    assert_eq!(cut_off, None);

    // The page has a card of its own at that time.
    found
        .incidents
        .push(incident(vec![slow(ME)], window(100, 200)));
    let [(card, seen)] = &linked(&found)[..] else {
        panic!("not one suggestion");
    };
    assert!(card.contains("slow"), "{card}");
    assert!(seen.contains("took 30 s"), "{seen}");
}

#[test]
fn requests_that_give_up_after_the_same_time_count_together() {
    let mut found = failed(&[("504", 100, false)]);
    found.incidents[0].signs.push(fails(ME));
    found.incidents[0].timeouts = vec![gave_up(SESSION, 30), gave_up(ME, 30)];
    assert_eq!(linked(&found).len(), 1);
}

#[test]
fn the_same_cause_is_suggested_for_one_card_only() {
    let mut found = findings(vec![
        incident(vec![fails(SESSION)], window(100, 200)),
        incident(vec![fails(ME)], window(300, 400)),
    ]);
    for (nth, failures) in [(0, 5), (1, 50)] {
        let of = [SESSION, ME][nth];
        found.incidents[nth].samples = failures;
        found.incidents[nth].timeouts = vec![gave_up(of, failures)];
    }
    // `suggested` also checks that nothing is added the second time.
    let (campaign, ops) = suggested(&found);
    let [Op::Propose { ops, .. }] = &ops[..] else {
        panic!("not one suggestion: {ops:?}");
    };
    let [_, Op::AddLink { to, .. }] = &ops[..] else {
        panic!("no link: {ops:?}");
    };
    let NodeKind::Symptom { time, .. } = &campaign.board.nodes()[to].content.kind else {
        panic!("not a symptom");
    };
    assert_eq!(time.unwrap().window, window(300, 400));
}

#[test]
fn the_same_cause_in_a_later_run_is_suggested_too() {
    let first = failed(&[("503", 20, false)]);
    let (mut campaign, ops) = suggested(&first);
    assert_eq!(ops.len(), 1);
    let mut later = failed(&[("503", 5_000, false)]);
    later.run = RunId(first.run.0 + 1);
    later.runs[0].run = later.run;
    let mut ids = 20_000;
    let mut new_id = || {
        ids += 1;
        ids
    };
    let cards = cards_for_incidents(
        &campaign.board,
        ANA,
        &later,
        &[],
        &[],
        &words(),
        &mut new_id,
    );
    campaign.try_do(&algorithm(Some(ANA)), cards.ops).unwrap();
    let ops = hypotheses_for(&campaign.board, ANA, &later, &cards.cards, &words(), new_id);
    assert_eq!(ops.len(), 1);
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
        clues: Vec::new(),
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

fn clue(seen: Seen, from: i64, to: i64) -> Clue {
    Clue {
        seen,
        window: Some(window(from, to)),
        confidence: Confidence::High,
    }
}

/// The login fails from minute 10 to 20, and its page is slow from minute 30 to 32.
fn failed_with(clues: Vec<Clue>) -> Findings {
    let mut found = findings(vec![
        incident(vec![fails(SESSION)], window(600_000, 1_200_000)),
        incident(vec![slow(ME)], window(1_800_000, 1_920_000)),
    ]);
    found.beside.clues = clues;
    found
}

fn from_generator(name: &str) -> Seen {
    Seen::Shared {
        by: SharedBy::LoadGenerator {
            name: name.to_owned(),
        },
        of: SampleOf::Element(SESSION),
        window: window(0, 1),
        failed: true,
        among_them: Ratio::new(940_000).unwrap(),
        among_all: Ratio::new(480_000).unwrap(),
    }
}

/// Its title, what was seen, and how sure it is.
type Wanted = Option<(String, String, Confidence)>;

fn each_clue() -> [(Seen, Wanted); 8] {
    let shared = |by| match from_generator("") {
        Seen::Shared {
            of,
            window,
            failed,
            among_them,
            among_all,
            ..
        } => Seen::Shared {
            by,
            of,
            window,
            failed,
            among_them,
            among_all,
        },
        other => other,
    };
    [
        (
            Seen::HiddenLimit {
                throughput: 9_620,
                users: 40,
                most_users: 60,
            },
            says("Something is full", "40 to 60 users: 9.6", Confidence::Low),
        ),
        (
            from_generator("load-a"),
            says(
                "Load generator",
                "94% from load-a, 48% of all",
                Confidence::Medium,
            ),
        ),
        (
            shared(SharedBy::File { number: 2 }),
            says(
                "Load generator",
                "94% from file 2, 48% of all",
                Confidence::Medium,
            ),
        ),
        (
            shared(SharedBy::Recorded {
                column: "pod".to_owned(),
                value: "shop-3".to_owned(),
            }),
            None,
        ),
        (
            shared(SharedBy::Users {
                names: vec!["Shoppers 1-1".to_owned()],
            }),
            None,
        ),
        (
            Seen::Rhythm {
                shortest: Millis(110_000),
                longest: Millis(130_000),
                times: 9,
                first: Timestamp::from_millis(0),
            },
            says("A job", "9 times, every 120 s", Confidence::Medium),
        ),
        (
            Seen::FailureRhythm {
                of: SampleOf::Element(SESSION),
                shortest: Millis(410_000),
                longest: Millis(430_000),
                at: [0, 420_000, 840_000].map(Timestamp::from_millis).into(),
                failures: 36,
                codes: Vec::new(),
            },
            says(
                "A job fails it",
                "Login: 3 times, every 7 min",
                Confidence::Medium,
            ),
        ),
        (
            Seen::Drift {
                of: SampleOf::Element(SESSION),
                from: Millis(210),
                to: Millis(270),
                window: window(0, 1),
                others: 3,
            },
            says("Fills up", "POST /api/session: 210 to 270", Confidence::Low),
        ),
    ]
}

#[test]
fn each_clue_at_the_time_of_a_symptom_gives_its_hypothesis() {
    for (seen, wanted) in each_clue() {
        let found = failed_with(vec![clue(seen.clone(), 0, 1_800_000)]);
        assert_eq!(only(&found), wanted, "{seen:?}");
    }
}

#[test]
fn a_clue_is_linked_to_the_symptom_that_it_overlaps_most() {
    for (from, to, wanted) in [
        (0, 1_810_000, Signal::Errors),
        (1_190_000, 2_000_000, Signal::Latency),
    ] {
        let found = failed_with(vec![clue(from_generator("load-a"), from, to)]);
        let (campaign, ops) = suggested(&found);
        let [Op::Propose { ops, .. }] = &ops[..] else {
            panic!("not one suggestion: {ops:?}");
        };
        let Op::AddLink { to, .. } = &ops[1] else {
            panic!("no link: {ops:?}");
        };
        let title = &campaign.board.nodes()[to].content.title;
        let is_errors = title.contains("fails");
        assert_eq!(is_errors, wanted == Signal::Errors, "{title}");
    }
}

#[test]
fn a_clue_without_a_symptom_at_its_time_stays_in_its_box() {
    for (seen, _) in each_clue() {
        let before = clue(seen.clone(), 0, 600_000);
        let unknown = Clue {
            window: None,
            ..before.clone()
        };
        for clue in [before, unknown] {
            assert_eq!(only(&failed_with(vec![clue])), None, "{seen:?}");
        }
    }
}

#[test]
fn a_rule_and_a_clue_both_suggest_and_none_of_them_twice() {
    let mut found = failed(&[("504", 10, false)]);
    let all = found.incidents[0].window;
    let of = |name| Clue {
        seen: from_generator(name),
        window: Some(all),
        confidence: Confidence::High,
    };
    found.beside.clues = vec![of("load-a"), of("load-b")];
    let (campaign, ops) = suggested(&found);
    assert_eq!(ops.len(), 2);
    assert_eq!(campaign.board.proposals().len(), 2);
}

#[test]
fn of_two_symptoms_all_the_time_a_clue_is_about_the_shorter_one() {
    let mut found = findings(vec![
        incident(vec![fails(SESSION)], window(0, 1_800_000)),
        incident(vec![slow(ME)], window(600_000, 900_000)),
    ]);
    found.beside.clues = vec![clue(from_generator("load-a"), 600_000, 900_000)];
    let (campaign, ops) = suggested(&found);
    let [Op::Propose { ops, .. }] = &ops[..] else {
        panic!("not one suggestion: {ops:?}");
    };
    let Op::AddLink { to, .. } = &ops[1] else {
        panic!("no link: {ops:?}");
    };
    let title = &campaign.board.nodes()[to].content.title;
    assert!(title.contains("slow"), "{title}");
}
