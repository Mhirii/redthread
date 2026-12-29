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
