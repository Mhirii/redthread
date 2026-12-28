use redthread_core::*;

use crate::help::*;
use crate::rules::full;

fn stale(campaign: &Campaign, id: u128) -> bool {
    is_stale(
        &campaign.board,
        &campaign.board.proposals()[&ProposalId(id)],
    )
}

fn status(campaign: &Campaign, id: u128) -> ProposalStatus {
    campaign.board.proposals()[&ProposalId(id)].status
}

fn confirm(id: u128) -> Op {
    Op::SetHypothesis {
        id: NodeId(id),
        verdict: Verdict::Confirmed,
    }
}

/// `full`, with Ben's AI proposing these on what it just read.
fn proposed(proposals: Vec<Vec<Op>>) -> Campaign {
    let mut campaign = full();
    let base = campaign.board.seq();
    let ids = 1..;
    let ops = ids.zip(proposals).map(|(id, ops)| propose(id, base, ops));
    campaign.try_do(&agent(BEN), ops.collect()).unwrap();
    campaign
}

#[test]
fn accepting_records_both() {
    let ops = vec![
        add(99, hypothesis()),
        add(98, evidence()),
        link(1, 98, 99, LinkKind::Contradicts),
    ];
    let mut campaign = proposed(vec![ops]);
    let count = campaign.log.len();
    campaign.accept(&person(ANA), &[1]).unwrap();
    let card = &campaign.board.nodes()[&NodeId(99)];
    assert_eq!(card.added.by, person(ANA));
    assert_eq!(card.suggested_by, Some(agent(BEN)));
    let link = &campaign.board.links()[&LinkId(1)];
    assert_eq!(link.verified.unwrap().by, ANA);
    let agent = "claude".to_owned();
    assert_eq!(link.content.side_by, Filled::Ai { agent });
    assert_eq!(status(&campaign, 1), ProposalStatus::Accepted);
    let from = campaign.log[count..].iter().map(|it| it.from_proposal);
    assert_eq!(from.collect::<Vec<_>>(), vec![Some(ProposalId(1)); 4]);

    let again = campaign.accept(&person(ANA), &[1]);
    assert_eq!(again, Err(OpError::AlreadyDecidedProposal));
}

#[test]
fn what_a_proposal_cant_hold() {
    let campaign = full();
    let base = campaign.board.seq();
    let refused = |ops: Vec<Op>, error| {
        let op = propose(1, base, ops);
        assert_eq!(campaign.clone().try_do(&agent(ANA), vec![op]), Err(error));
    };
    refused(Vec::new(), OpError::Empty);
    let decide = Op::DecideProposal {
        id: ProposalId(1),
        accepted: true,
        why: None,
        position: None,
    };
    for op in [
        Op::Verify { item: node(10) },
        propose(2, base, vec![retitle(10, "a")]),
        decide.clone(),
        Op::Restore { parts: Vec::new() },
    ] {
        refused(vec![op], OpError::NotInAProposal);
    }
    let decides = |verdict| Op::SetHypothesis {
        id: NodeId(99),
        verdict,
    };
    let reason = "Not it".to_owned();
    for op in [
        decides(Verdict::Confirmed),
        decides(Verdict::RuledOut { reason }),
    ] {
        let ops = vec![add(99, hypothesis()), op];
        refused(ops, OpError::DecidesItsOwnCard);
    }
    let confirmed = Op::SetCause {
        id: NodeId(99),
        confirmed: true,
    };
    let ops = vec![add(99, root_cause()), confirmed];
    refused(ops, OpError::DecidesItsOwnCard);
    // What nobody could accept is refused right away.
    let ops = vec![link(1, 10, 20, LinkKind::Causes)];
    refused(ops, OpError::PairNotAllowed);

    let ahead = propose(1, Seq(base.0 + 1), vec![retitle(10, "a")]);
    let result = campaign.clone().try_do(&agent(ANA), vec![ahead]);
    assert_eq!(result, Err(OpError::FromTheFuture));

    let mut existing = proposed(vec![vec![confirm(30)]]);
    let yes = existing.clone().try_do(&person(ANA), vec![decide]);
    assert_eq!(yes, Err(OpError::NotAllowed));
    existing.accept(&agent(ANA), &[1]).unwrap();
}

#[test]
fn a_request_to_publish_has_four_parts() {
    let campaign = full();
    let ask = |reason: &str, case: Option<(&str, &str)>| Op::Propose {
        id: ProposalId(1),
        base_seq: campaign.board.seq(),
        ops: vec![Op::Publish { item: node(10) }],
        reason: reason.to_owned(),
        publish_case: case.map(|(impact, if_hidden)| PublishCase {
            impact: impact.to_owned(),
            if_hidden: if_hidden.to_owned(),
        }),
        confidence: None,
        rests_on: [].into(),
    };
    for incomplete in [
        ask("a", None),
        ask(" ", Some(("b", "c"))),
        ask("a", Some(("", "c"))),
        ask("a", Some(("b", ""))),
    ] {
        let result = campaign.clone().try_do(&agent(ANA), vec![incomplete]);
        assert_eq!(result, Err(OpError::IncompletePublishRequest));
    }
    let mut campaign = campaign.clone();
    let complete = ask("a", Some(("b", "c")));
    campaign.try_do(&agent(ANA), vec![complete]).unwrap();
    let unchecked = campaign.clone().accept(&person(ANA), &[1]);
    assert_eq!(unchecked, Err(OpError::NotVerified));
    let check = Op::Verify { item: node(10) };
    campaign.try_do(&person(BEN), vec![check]).unwrap();
    let by_ai = campaign.clone().accept(&agent(ANA), &[1]);
    assert_eq!(by_ai, Err(OpError::NotAllowed));

    // Publishing leaves nothing to undo, and neither does the yes to it.
    let batch = campaign.accept(&person(ANA), &[1]).unwrap();
    assert_eq!(campaign.undo(ANA, batch), Err(UndoError::Nothing));
}

#[test]
fn a_proposal_goes_stale_when_what_it_read_changes() {
    let move_card = Op::MoveNode {
        id: NodeId(10),
        home: Home {
            problem: ProblemId(2),
            place: None,
        },
    };
    let rename = |id: u128| Op::RenameProblem {
        id: ProblemId(id),
        name: "Slow search".to_owned(),
    };
    let mut campaign = proposed(vec![
        vec![retitle(10, "a")],
        vec![link(1, 20, 30, LinkKind::Supports)],
        vec![rename(1)],
        vec![add(99, symptom(1)), retitle(99, "b")],
    ]);
    let all = |campaign: &Campaign| [1, 2, 3, 4].map(|id| stale(campaign, id));
    campaign.try_do(&person(ANA), vec![move_card]).unwrap();
    assert_eq!(all(&campaign), [false; 4]);

    let batch = campaign
        .try_do(&person(ANA), vec![retitle(10, "c")])
        .unwrap();
    assert_eq!(all(&campaign), [true, false, false, false]);
    campaign.undo(ANA, batch).unwrap();
    // The text is back, but its author can't have read it as it is now.
    assert_eq!(all(&campaign), [true, false, false, false]);
    let result = campaign.accept(&person(ANA), &[1]);
    assert_eq!(result, Err(OpError::Stale));

    campaign.try_do(&person(ANA), vec![rename(1)]).unwrap();
    assert_eq!(all(&campaign), [true, false, true, false]);
    let remove = Op::RemoveNode { id: NodeId(20) };
    campaign.try_do(&person(ANA), vec![remove]).unwrap();
    assert_eq!(all(&campaign), [true, true, true, false]);
    let deny = |id| Op::DecideProposal {
        id: ProposalId(id),
        accepted: false,
        why: None,
        position: None,
    };
    campaign.try_do(&person(ANA), vec![deny(1)]).unwrap();
    assert_eq!(status(&campaign, 1), ProposalStatus::Denied);
    let twice = campaign.try_do(&person(ANA), vec![deny(1)]);
    assert_eq!(twice, Err(OpError::AlreadyDecidedProposal));
}

#[test]
fn a_paragraph_goes_stale_with_its_cards() {
    let write = Op::WriteParagraph {
        id: ParagraphId(1),
        base_seq: Seq(0),
        version: ReportVersion::Internal,
        section: Section::Summary,
        order: 0,
        text: "It was slow.".to_owned(),
        fixed: None,
        rests_on: [NodeId(10)].into(),
    };
    let campaign = proposed(vec![vec![write.clone()]]);
    assert!(!stale(&campaign, 1));
    let after = |op: Op| {
        let mut copy = campaign.clone();
        copy.try_do(&person(ANA), vec![op]).unwrap();
        stale(&copy, 1)
    };
    assert!(after(retitle(10, "a")));
    assert!(after(write));
    assert!(!after(retitle(11, "a")));
}

#[test]
fn several_are_accepted_together_or_not_at_all() {
    // Alone, the first would make the second stale.
    let mut campaign = proposed(vec![
        vec![retitle(10, "a")],
        vec![Op::RemoveNode { id: NodeId(10) }],
        vec![retitle(10, "b")],
    ]);
    let before = campaign.board.clone();
    let result = campaign.accept(&person(ANA), &[1, 2, 3]);
    assert_eq!(result, Err(OpError::NotFound));
    assert_eq!(campaign.board, before);
    let twice = campaign.accept(&person(ANA), &[1, 1]);
    assert_eq!(twice, Err(OpError::AlreadyDecidedProposal));
    let none = campaign.accept(&person(ANA), &[]);
    assert_eq!(none, Err(OpError::Empty));

    let batch = campaign.accept(&person(ANA), &[1, 2]).unwrap();
    campaign.undo(ANA, batch).unwrap();
    for id in [1, 2] {
        assert_eq!(status(&campaign, id), ProposalStatus::Pending);
        // Its own acceptance and undo don't count as a change.
        assert!(!stale(&campaign, id));
    }
    campaign.accept(&person(ANA), &[1]).unwrap();
}

/// Undoing a yes makes a proposal wait again, but not forget what others changed.
#[test]
fn an_undone_yes_stays_stale_when_others_changed_the_card() {
    let move_card = Op::MoveNode {
        id: NodeId(10),
        home: Home {
            problem: ProblemId(2),
            place: None,
        },
    };
    let mut campaign = proposed(vec![vec![move_card]]);
    let batch = campaign.accept(&person(ANA), &[1]).unwrap();
    campaign
        .try_do(&person(BEN), vec![retitle(10, "a")])
        .unwrap();
    campaign.undo(ANA, batch).unwrap();
    assert!(stale(&campaign, 1));
}

#[test]
fn an_undone_no_doesnt_make_an_old_proposal_fresh() {
    let mut campaign = proposed(vec![vec![retitle(10, "a")]]);
    campaign
        .try_do(&person(BEN), vec![retitle(10, "b")])
        .unwrap();
    let no = Op::DecideProposal {
        id: ProposalId(1),
        accepted: false,
        why: None,
        position: None,
    };
    let batch = campaign.try_do(&person(ANA), vec![no]).unwrap();
    campaign.undo(ANA, batch).unwrap();
    assert_eq!(status(&campaign, 1), ProposalStatus::Pending);
    assert!(stale(&campaign, 1));
}

#[test]
fn only_the_owner_decides_about_something_private() {
    let mut campaign = full();
    let hide = |id: u128| Op::SetLevel {
        item: node(id),
        level: Level::Private,
    };
    let mut note = add(99, NodeKind::Note);
    if let Op::AddNode { level, .. } = &mut note {
        *level = Some(Level::Private);
    }
    campaign.try_do(&person(ANA), vec![hide(10)]).unwrap();
    let base = campaign.board.seq();
    let ops = vec![
        propose(1, base, vec![retitle(10, "a")]),
        propose(2, base, vec![note]),
        propose(3, base, vec![hide(11)]),
        propose(4, base, vec![retitle(11, "a")]),
        propose(5, base, vec![retitle(32, "a")]),
    ];
    campaign.try_do(&agent(ANA), ops).unwrap();
    // Nobody can tell any more whether the card of 5 was private.
    let remove = Op::RemoveNode { id: NodeId(32) };
    campaign.try_do(&person(ANA), vec![remove]).unwrap();
    let no = |id| Op::DecideProposal {
        id: ProposalId(id),
        accepted: false,
        why: None,
        position: None,
    };
    for id in [1, 2, 3, 5] {
        let accepted = campaign.clone().accept(&person(BEN), &[id]);
        assert_eq!(accepted, Err(OpError::NotFound));
        let denied = campaign.clone().try_do(&person(BEN), vec![no(id)]);
        assert_eq!(denied, Err(OpError::NotFound));
        campaign.clone().try_do(&person(ANA), vec![no(id)]).unwrap();
    }
    campaign.accept(&person(BEN), &[4]).unwrap();
    campaign.accept(&person(ANA), &[2]).unwrap();
    let owner = &campaign.board.nodes()[&NodeId(99)].visibility;
    assert_eq!(*owner, Visibility::Private { owner: ANA });
}

#[test]
fn a_proposal_works_on_what_it_adds() {
    let rename = Op::RenameProblem {
        id: ProblemId(3),
        name: "Slow search".to_owned(),
    };
    let edit = Op::EditLink {
        id: LinkId(1),
        rationale: "Same minute".to_owned(),
    };
    let supports = link(1, 20, 30, LinkKind::Supports);
    let mut campaign = proposed(vec![vec![add_problem(3), rename, supports, edit]]);
    assert!(!stale(&campaign, 1));
    campaign.accept(&person(ANA), &[1]).unwrap();
    assert_eq!(
        campaign.board.problems()[&ProblemId(3)].name.text,
        "Slow search"
    );
}

/// Whoever owns the card decides, also when it was made private after the proposal.
#[test]
fn a_card_made_private_takes_its_proposals_along() {
    for author in [agent(BEN), algorithm(None)] {
        let mut campaign = full();
        let ops = vec![
            propose(1, Seq(14), vec![retitle(10, "a")]),
            propose(2, Seq(14), vec![retitle(11, "a")]),
        ];
        campaign.try_do(&author, ops).unwrap();
        let hide = Op::SetLevel {
            item: node(10),
            level: Level::Private,
        };
        campaign.try_do(&person(ANA), vec![hide]).unwrap();
        let no = Op::DecideProposal {
            id: ProposalId(1),
            accepted: false,
            why: None,
            position: None,
        };
        let denied = campaign.clone().try_do(&person(BEN), vec![no.clone()]);
        assert_eq!(denied, Err(OpError::NotFound));
        let accepted = campaign.clone().accept(&person(BEN), &[1]);
        assert_eq!(accepted, Err(OpError::NotFound));
        campaign.clone().try_do(&person(ANA), vec![no]).unwrap();
        campaign.accept(&person(ANA), &[1]).unwrap();
        campaign.accept(&person(BEN), &[2]).unwrap();
    }
}

#[test]
fn a_removed_paragraph_is_not_brought_back() {
    let write = |id| Op::WriteParagraph {
        id: ParagraphId(id),
        base_seq: Seq(0),
        version: ReportVersion::Internal,
        section: Section::Summary,
        order: 0,
        text: "It was slow.".to_owned(),
        fixed: None,
        rests_on: [].into(),
    };
    let mut campaign = full();
    campaign.try_do(&agent(BEN), vec![write(1)]).unwrap();
    let base = campaign.board.seq();
    let ops = vec![
        propose(1, base, vec![write(1)]),
        propose(2, base, vec![write(2)]),
    ];
    campaign.try_do(&agent(BEN), ops).unwrap();
    let cut = Op::RemoveParagraph { id: ParagraphId(1) };
    campaign.try_do(&person(ANA), vec![cut]).unwrap();
    assert!(stale(&campaign, 1));
    assert!(!stale(&campaign, 2));
    campaign.accept(&person(BEN), &[2]).unwrap();
}

/// Nobody can have checked what the same proposal changes, so it could never be accepted.
#[test]
fn a_request_to_publish_changes_nothing_else_on_the_item() {
    let ask = |ops| match propose(1, Seq(1), ops) {
        Op::Propose {
            id,
            base_seq,
            ops,
            reason,
            ..
        } => Op::Propose {
            id,
            base_seq,
            ops,
            reason,
            publish_case: Some(PublishCase {
                impact: "They see it".to_owned(),
                if_hidden: "They ask".to_owned(),
            }),
            confidence: None,
            rests_on: [].into(),
        },
        op => op,
    };
    let rename = Op::RenameProblem {
        id: ProblemId(1),
        name: "New".to_owned(),
    };
    let mut campaign = full();
    let edit = Op::EditLink {
        id: LinkId(1),
        rationale: "New".to_owned(),
    };
    let arrow = link(1, 10, 11, LinkKind::Recurs);
    let on = |id| publish(ItemId::Link(LinkId(id)));
    for ops in [
        vec![retitle(10, "New"), publish(node(10))],
        vec![add(99, symptom(1)), publish(node(99))],
        vec![rename, publish(ItemId::Problem(ProblemId(1)))],
        vec![arrow.clone(), edit, on(1)],
    ] {
        let refused = campaign.clone().try_do(&agent(ANA), vec![ask(ops)]);
        assert_eq!(refused, Err(OpError::NotVerified));
    }
    // What changed just before the request is fine.
    let edit = Op::EditLink {
        id: LinkId(1),
        rationale: "New".to_owned(),
    };
    let rename = Op::RenameProblem {
        id: ProblemId(1),
        name: "New".to_owned(),
    };
    let mut linked = campaign.clone();
    linked.try_do(&person(ANA), vec![arrow.clone()]).unwrap();
    for (change, item) in [
        (retitle(10, "New"), node(10)),
        (rename, ItemId::Problem(ProblemId(1))),
        (edit, ItemId::Link(LinkId(1))),
    ] {
        let mut campaign = linked.clone();
        campaign.try_do(&person(ANA), vec![change]).unwrap();
        let request = ask(vec![publish(item)]);
        campaign.try_do(&agent(ANA), vec![request]).unwrap();
    }
    // Accepting a new link is its check.
    let cards = [10, 11].map(|id| vec![verify(node(id)), publish(node(id))]);
    campaign.try_do(&person(ANA), cards.concat()).unwrap();
    let ops = vec![retitle(20, "New"), arrow, on(1)];
    let mut request = ask(ops);
    if let Op::Propose { base_seq, .. } = &mut request {
        *base_seq = campaign.board.seq();
    }
    campaign.try_do(&agent(ANA), vec![request]).unwrap();
    campaign.accept(&person(ANA), &[1]).unwrap();
}

#[test]
fn only_who_said_no_says_why() {
    let mut campaign = proposed(vec![
        vec![retitle(10, "a")],
        vec![retitle(10, "b")],
        vec![retitle(10, "c")],
    ]);
    let why = |text: Option<&str>| Op::ExplainNo {
        id: ProposalId(1),
        why: text.map(str::to_owned),
    };
    let ana = person(ANA);
    let early = campaign.try_do(&ana, vec![why(Some("a"))]);
    assert_eq!(early, Err(OpError::NotAllowed));
    let no = campaign.try_do(&ana, vec![deny(1, None)]).unwrap();
    let decided = campaign.board.proposals()[&ProposalId(1)].decided.clone();
    assert_eq!(decided.as_ref().unwrap().seq, campaign.board.seq());
    assert_eq!(decided.as_ref().unwrap().by, ana);
    for other in [person(BEN), agent(ANA), algorithm(Some(ANA))] {
        let result = campaign.clone().try_do(&other, vec![why(Some("a"))]);
        assert_eq!(result, Err(OpError::NotAllowed));
    }
    let blank = campaign.try_do(&ana, vec![why(Some(" "))]);
    assert_eq!(blank, Err(OpError::EmptyText));
    let said = campaign
        .try_do(&ana, vec![why(Some("It is fixed"))])
        .unwrap();
    let denied = &campaign.board.proposals()[&ProposalId(1)];
    assert_eq!(denied.why_not.as_deref(), Some("It is fixed"));
    // The words came later than the no.
    assert_eq!(denied.decided, decided);
    campaign.undo(ANA, said).unwrap();
    campaign.undo(ANA, no).unwrap();
    let waits = &campaign.board.proposals()[&ProposalId(1)];
    assert_eq!(waits.status, ProposalStatus::Pending);
    assert_eq!((&waits.decided, &waits.why_not), (&None, &None));

    // An AI says it with its no, and `core` says where that was.
    let mut by_ai = deny(2, Some("Not in this run"));
    if let Op::DecideProposal { position, .. } = &mut by_ai {
        *position = Some(Seq(1));
    }
    campaign.try_do(&agent(ANA), vec![by_ai]).unwrap();
    let denied = &campaign.board.proposals()[&ProposalId(2)];
    assert_eq!(denied.why_not.as_deref(), Some("Not in this run"));
    assert_eq!(denied.decided.as_ref().unwrap().seq, campaign.board.seq());
    campaign.accept(&ana, &[3]).unwrap();
    let accepted = &campaign.board.proposals()[&ProposalId(3)];
    assert_eq!(accepted.decided.as_ref().unwrap().seq, campaign.board.seq());
}

#[test]
fn a_suggestion_rests_on_cards_its_author_sees() {
    let mut campaign = full();
    let hide = level(node(30), Level::Private);
    campaign.try_do(&person(ANA), vec![hide]).unwrap();
    let base = campaign.board.seq();
    let suggest = |cards: &[u128]| {
        let ops = vec![retitle(10, "a"), add(99, hypothesis())];
        vec![resting_on(propose(1, base, ops), cards)]
    };
    for (cards, by) in [
        (&[11, 30][..], agent(BEN)),
        (&[98], agent(ANA)),
        (&[99], agent(ANA)),
    ] {
        let result = campaign.clone().try_do(&by, suggest(cards));
        assert_eq!(result, Err(OpError::NotFound));
    }
    campaign.try_do(&agent(ANA), suggest(&[11, 30])).unwrap();
    // What it rests on may change: that is for whoever decides.
    campaign
        .try_do(&person(ANA), vec![retitle(11, "b")])
        .unwrap();
    assert!(!stale(&campaign, 1));
}
