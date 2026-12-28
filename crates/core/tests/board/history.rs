//! What a card's history tells each person. `properties.rs` makes the random boards.

use proptest::prelude::*;
use redthread_core::*;

use crate::help::*;
use crate::properties::{steps, walk};

const EVERYONE: [Viewer; 3] = [Viewer::Team(ANA), Viewer::Team(BEN), Viewer::Client];

fn told(campaign: &Campaign, viewer: Viewer, card: u128) -> Vec<Happened> {
    let entries = history(&campaign.log, viewer, NodeId(card)).unwrap();
    let entries = entries.unwrap();
    entries.into_iter().map(|entry| entry.what).collect()
}

fn level(id: u128, level: Level) -> Op {
    Op::SetLevel {
        item: node(id),
        level,
    }
}

#[test]
fn a_card_that_was_private_starts_with_appeared_for_everyone_but_its_owner() {
    let mut campaign = Campaign::default();
    let ana = person(ANA);
    campaign.try_do(&ana, vec![add_problem(1)]).unwrap();
    let mut private = add(2, hypothesis());
    if let Op::AddNode { level, .. } = &mut private {
        *level = Some(Level::Private);
    }
    campaign.try_do(&ana, vec![private]).unwrap();
    campaign.try_do(&ana, vec![retitle(2, "Hidden")]).unwrap();
    assert_eq!(
        history(&campaign.log, Viewer::Team(BEN), NodeId(2)).unwrap(),
        None
    );
    campaign
        .try_do(&ana, vec![level(2, Level::Internal)])
        .unwrap();
    campaign
        .try_do(&person(BEN), vec![retitle(2, "Seen")])
        .unwrap();

    use Happened::*;
    assert_eq!(
        told(&campaign, Viewer::Team(ANA), 2),
        [Added, Edited, MadeInternal, Edited]
    );
    let entries = history(&campaign.log, Viewer::Team(BEN), NodeId(2)).unwrap();
    let entries = entries.unwrap();
    assert_eq!(told(&campaign, Viewer::Team(BEN), 2), [Appeared, Edited]);
    assert_eq!(entries[0].number, 1);
    assert_eq!(entries[1].who, person(BEN));
}

#[test]
fn an_action_is_one_entry_and_a_hidden_link_is_none() {
    let mut campaign = Campaign::default();
    let ana = person(ANA);
    let start = vec![add_problem(1), add(2, symptom(1)), add(3, hypothesis())];
    campaign.try_do(&ana, start).unwrap();
    let mut hidden = link(10, 3, 2, LinkKind::Causes);
    if let Op::AddLink { level, .. } = &mut hidden {
        *level = Level::Private;
    }
    campaign.try_do(&ana, vec![hidden]).unwrap();
    let confirm = Op::SetHypothesis {
        id: NodeId(3),
        verdict: Verdict::Confirmed,
    };
    let done = campaign
        .try_do(&ana, vec![confirm, Op::Verify { item: node(3) }])
        .unwrap();
    campaign.undo(ANA, done).unwrap();
    let rule_out = Op::SetHypothesis {
        id: NodeId(3),
        verdict: Verdict::RuledOut {
            reason: "Too short".to_owned(),
        },
    };
    campaign.try_do(&ana, vec![rule_out]).unwrap();

    use Happened::*;
    let last = [
        Confirmed,
        Undone,
        RuledOut {
            reason: "Too short".to_owned(),
        },
    ];
    let own = told(&campaign, Viewer::Team(ANA), 3);
    assert_eq!(own[..2], [Added, Linked]);
    assert_eq!(own[2..], last);
    let other = told(&campaign, Viewer::Team(BEN), 3);
    assert_eq!(other[..1], [Added]);
    assert_eq!(other[1..], last);
}

#[test]
fn a_suggested_card_has_a_history_before_and_after_the_yes() {
    let mut campaign = Campaign::default();
    let ana = person(ANA);
    campaign.try_do(&ana, vec![add_problem(1)]).unwrap();
    let suggested = propose(5, campaign.board.seq(), vec![add(2, hypothesis())]);
    campaign.try_do(&agent(BEN), vec![suggested]).unwrap();
    use Happened::*;
    assert_eq!(told(&campaign, Viewer::Team(ANA), 2), [Suggested]);
    campaign.accept(&ana, &[5]).unwrap();
    let base = campaign.board.seq();
    let suggested = propose(6, base, vec![retitle(2, "Another")]);
    campaign.try_do(&agent(BEN), vec![suggested]).unwrap();
    let no = Op::DecideProposal {
        id: ProposalId(6),
        accepted: false,
        why: None,
        position: None,
    };
    campaign.try_do(&ana, vec![no]).unwrap();
    assert_eq!(
        told(&campaign, Viewer::Team(ANA), 2),
        [Suggested, Accepted, Suggested, Denied]
    );
}

#[test]
fn the_history_says_how_sure_an_ai_was_what_led_to_it_and_why_not() {
    let mut campaign = Campaign::default();
    let ana = person(ANA);
    let start = vec![add_problem(1), add(2, symptom(1)), add(3, symptom(2))];
    campaign.try_do(&ana, start).unwrap();
    let ai = Actor::Agent {
        name: "claude".to_owned(),
        model: Some("big-3".to_owned()),
        on_behalf_of: BEN,
    };
    let suggest = |id, base| {
        let mut op = resting_on(propose(id, base, vec![retitle(2, "Slower")]), &[3]);
        if let Op::Propose { confidence, .. } = &mut op {
            *confidence = Some(Confidence::Medium);
        }
        op
    };
    let ops = [5, 6].map(|id| suggest(id, campaign.board.seq())).to_vec();
    campaign.try_do(&ai, ops).unwrap();
    campaign.try_do(&ana, vec![deny(5, None)]).unwrap();
    let explain = Op::ExplainNo {
        id: ProposalId(5),
        why: Some("It is fixed".to_owned()),
    };
    let said = campaign.try_do(&ana, vec![explain]).unwrap();
    let take_back = Op::WithdrawProposal { id: ProposalId(6) };
    campaign
        .try_do(&algorithm(Some(BEN)), vec![take_back])
        .unwrap();
    let entries = |campaign: &Campaign| {
        let entries = history(&campaign.log, Viewer::Team(ANA), NodeId(2));
        entries.unwrap().unwrap()
    };
    let told = entries(&campaign);
    use Happened::*;
    let what: Vec<_> = told.iter().map(|entry| entry.what.clone()).collect();
    assert_eq!(what, [Added, Suggested, Suggested, Denied, Withdrawn]);
    assert_eq!(told[1].who, ai);
    assert_eq!(told[1].confidence, Some(Confidence::Medium));
    assert_eq!(told[1].rests_on, [NodeId(3)].into());
    assert_eq!(told[3].why_not.as_deref(), Some("It is fixed"));
    assert_eq!((told[3].confidence, told[3].rests_on.len()), (None, 0));
    // Taking the words back takes them from the no.
    campaign.undo(ANA, said).unwrap();
    assert_eq!(entries(&campaign)[3].why_not, None);
}

#[test]
fn a_client_hears_of_people_and_only_of_what_was_shown() {
    let mut campaign = Campaign::default();
    let ana = person(ANA);
    campaign
        .try_do(&ana, vec![add_problem(1), add(2, symptom(1))])
        .unwrap();
    let show = vec![Op::Verify { item: node(2) }, Op::Publish { item: node(2) }];
    campaign.try_do(&ana, show).unwrap();
    campaign
        .try_do(&person(BEN), vec![retitle(2, "Not checked")])
        .unwrap();
    use Happened::*;
    assert_eq!(told(&campaign, Viewer::Client, 2), [Appeared]);
    campaign
        .try_do(&person(BEN), vec![Op::Verify { item: node(2) }])
        .unwrap();
    assert_eq!(told(&campaign, Viewer::Client, 2), [Appeared, Changed]);
    let entries = history(&campaign.log, Viewer::Client, NodeId(2)).unwrap();
    let who: Vec<Actor> = entries.unwrap().into_iter().map(|it| it.who).collect();
    assert_eq!(who, [person(ANA), person(BEN)]);
}

#[test]
fn a_card_that_was_private_when_it_went_is_gone_for_whoever_suggested_it() {
    let mut campaign = Campaign::default();
    let ana = person(ANA);
    campaign.try_do(&ana, vec![add_problem(1)]).unwrap();
    let added = propose(5, campaign.board.seq(), vec![add(2, hypothesis())]);
    campaign.try_do(&agent(BEN), vec![added]).unwrap();
    campaign.accept(&ana, &[5]).unwrap();
    let edited = propose(6, campaign.board.seq(), vec![retitle(2, "Another")]);
    campaign.try_do(&agent(BEN), vec![edited]).unwrap();
    campaign
        .try_do(&ana, vec![level(2, Level::Private)])
        .unwrap();
    campaign
        .try_do(&ana, vec![Op::RemoveNode { id: NodeId(2) }])
        .unwrap();
    let board = visible_to(&campaign.board, Viewer::Team(BEN));
    assert!(!has_card(&board, NodeId(2)));
    let entries = history(&campaign.log, Viewer::Team(BEN), NodeId(2)).unwrap();
    assert_eq!(entries, None);
}

#[test]
fn a_client_reads_that_a_card_was_moved() {
    let mut campaign = Campaign::default();
    let ana = person(ANA);
    let start = vec![add_problem(1), add_problem(3), add(2, symptom(1))];
    campaign.try_do(&ana, start).unwrap();
    let show = vec![Op::Verify { item: node(2) }, Op::Publish { item: node(2) }];
    campaign.try_do(&ana, show).unwrap();
    let merge = Op::MergeProblems {
        from: ProblemId(1),
        into: ProblemId(3),
    };
    campaign.try_do(&ana, vec![merge]).unwrap();
    use Happened::*;
    assert_eq!(told(&campaign, Viewer::Client, 2), [Appeared, Moved]);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Who sees a card gets a history of it that starts at 1, has no gap and names nothing hidden.
    #[test]
    fn everyone_who_sees_a_card_gets_its_history(steps in steps()) {
        let campaign = walk(&steps, |_, _| {});
        for viewer in EVERYONE {
            let board = visible_to(&campaign.board, viewer);
            for id in campaign.board.nodes().keys() {
                let entries = history(&campaign.log, viewer, *id).unwrap();
                prop_assert_eq!(entries.is_some(), has_card(&board, *id));
                if board.nodes().contains_key(id) {
                    let entries = entries.unwrap();
                    prop_assert!(!entries.is_empty());
                    for (index, entry) in entries.iter().enumerate() {
                        prop_assert_eq!(entry.number as usize, index + 1);
                        let person = matches!(entry.who, Actor::Person { .. });
                        prop_assert!(viewer != Viewer::Client || person);
                    }
                }
            }
        }
    }
}
