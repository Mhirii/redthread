//! Undo between people. Most of these sequences came from checking the plan.

use redthread_core::*;

use crate::help::*;
use crate::rules::{full, suggested};

fn remove(id: u128) -> Op {
    Op::RemoveNode { id: NodeId(id) }
}

fn changed(item: Subject, by: Actor) -> impl Fn(&UndoError) -> bool {
    move |error| {
        let UndoError::ChangedSince {
            item: it, by: who, ..
        } = error
        else {
            return false;
        };
        (*it, &**who) == (item, &by)
    }
}

fn needed(item: Subject, by: Actor) -> UndoError {
    let by = Box::new(by);
    UndoError::NeededBy { item, by }
}

/// Ana does this, then Ben that, and Ana undoes hers.
fn between(ana: Vec<Op>, ben: Vec<Op>) -> (Campaign, Result<BatchId, UndoError>) {
    let mut campaign = full();
    let batch = campaign.try_do(&person(ANA), ana).unwrap();
    campaign.try_do(&person(BEN), ben).unwrap();
    let before = campaign.board.clone();
    let result = campaign.undo(ANA, batch);
    if result.is_err() {
        assert_eq!(campaign.board, before);
    }
    (campaign, result)
}

fn title(campaign: &Campaign, id: u128) -> &str {
    &campaign.board.nodes()[&NodeId(id)].content.title
}

fn move_to(id: u128, problem: u128) -> Op {
    Op::MoveNode {
        id: NodeId(id),
        home: Home {
            problem: ProblemId(problem),
            place: None,
        },
    }
}

#[test]
fn it_stops_only_on_the_same_part() {
    let card = Subject::Node(NodeId(10));
    let (campaign, result) = between(vec![retitle(10, "a")], vec![move_to(10, 2)]);
    result.unwrap();
    assert_eq!(title(&campaign, 10), "A title");

    for theirs in [retitle(10, "b"), verify(node(10)), remove(10)] {
        let (_, result) = between(vec![retitle(10, "a")], vec![theirs]);
        let error = result.unwrap_err();
        assert!(changed(card, person(BEN))(&error), "{error:?}");
    }
    // Undoing an "add" would lose whatever someone did to it.
    let (_, result) = between(vec![add(99, symptom(1))], vec![move_to(99, 2)]);
    let card = Subject::Node(NodeId(99));
    assert!(changed(card, person(BEN))(&result.unwrap_err()));
}

#[test]
fn a_change_that_was_undone_is_not_in_the_way() {
    let mut campaign = full();
    let mine = campaign
        .try_do(&person(ANA), vec![retitle(10, "a")])
        .unwrap();
    let theirs = campaign
        .try_do(&person(BEN), vec![retitle(10, "b")])
        .unwrap();
    let undone = campaign.undo(BEN, theirs).unwrap();
    campaign.clone().undo(ANA, mine).unwrap();
    campaign.undo(BEN, undone).unwrap();
    let error = campaign.undo(ANA, mine).unwrap_err();
    assert!(changed(Subject::Node(NodeId(10)), person(BEN))(&error));
}

#[test]
fn it_never_takes_away_what_others_built_on() {
    let supports = link(1, 20, 99, LinkKind::Supports);
    let (_, result) = between(vec![add(99, hypothesis())], vec![supports]);
    let arrow = Subject::Link(LinkId(1));
    assert_eq!(result, Err(needed(arrow, person(BEN))));

    let mut card = add(99, symptom(1));
    if let Op::AddNode { home, .. } = &mut card {
        *home = Some(Home {
            problem: ProblemId(3),
            place: None,
        });
    }
    let card_id = Subject::Node(NodeId(99));
    let (_, result) = between(vec![add_problem(3)], vec![card]);
    assert_eq!(result, Err(needed(card_id, person(BEN))));
    let (_, result) = between(vec![add_problem(3)], vec![move_to(10, 3)]);
    let moved = Subject::Node(NodeId(10));
    assert_eq!(result, Err(needed(moved, person(BEN))));

    // A role that a new link depends on.
    let role = Op::SetRole {
        id: NodeId(30),
        role: CardRole::RootCause,
    };
    let fix = link(1, 50, 30, LinkKind::Fixes);
    let (_, result) = between(vec![role], vec![fix]);
    assert_eq!(result, Err(needed(arrow, person(BEN))));
}

#[test]
fn a_merge_is_not_redone_over_a_new_card() {
    let mut campaign = full();
    let merge = Op::MergeProblems {
        from: ProblemId(1),
        into: ProblemId(2),
    };
    let batch = campaign.try_do(&person(ANA), vec![merge]).unwrap();
    let undone = campaign.undo(ANA, batch).unwrap();
    campaign.clone().undo(ANA, undone).unwrap();
    let card = add(99, symptom(1));
    campaign.try_do(&person(BEN), vec![card]).unwrap();
    let result = campaign.undo(ANA, undone);
    let card = Subject::Node(NodeId(99));
    assert_eq!(result, Err(needed(card, person(BEN))));
}

#[test]
fn a_link_doesnt_come_back_without_its_card() {
    let mut campaign = full();
    let supports = link(1, 20, 30, LinkKind::Supports);
    campaign.try_do(&person(ANA), vec![supports]).unwrap();
    let cut = Op::RemoveLink { id: LinkId(1) };
    let batch = campaign.try_do(&person(ANA), vec![cut]).unwrap();
    let mut gone = campaign.clone();
    gone.try_do(&person(BEN), vec![remove(20)]).unwrap();
    let error = gone.undo(ANA, batch).unwrap_err();
    assert!(changed(Subject::Node(NodeId(20)), person(BEN))(&error));

    campaign.undo(ANA, batch).unwrap();
    assert!(campaign.board.links().contains_key(&LinkId(1)));
}

#[test]
fn it_never_closes_a_circle_or_repeats_a_link() {
    let mut campaign = full();
    let causes = link(1, 30, 31, LinkKind::Causes);
    campaign.try_do(&person(ANA), vec![causes]).unwrap();
    let cut = Op::RemoveLink { id: LinkId(1) };
    let batch = campaign.try_do(&person(ANA), vec![cut]).unwrap();
    for (from, to, error) in [(31, 30, OpError::Circle), (30, 31, OpError::DuplicateLink)] {
        let mut copy = campaign.clone();
        let theirs = link(2, from, to, LinkKind::Causes);
        copy.try_do(&person(BEN), vec![theirs]).unwrap();
        let result = copy.undo(ANA, batch);
        assert_eq!(result, Err(UndoError::Refused(error)));
    }
}

/// What is hidden from someone is never named to them.
#[test]
fn it_says_nothing_about_hidden_items() {
    let mut campaign = full();
    let bens = add(99, hypothesis());
    campaign.try_do(&person(BEN), vec![bens]).unwrap();
    let hide = level(node(99), Level::Private);
    for then in [vec![], vec![retitle(99, "b")], vec![remove(99)]] {
        let mut copy = campaign.clone();
        let mine = vec![retitle(99, "a")];
        let batch = copy.try_do(&person(ANA), mine).unwrap();
        let theirs = [vec![hide.clone()], then].concat();
        copy.try_do(&person(BEN), theirs).unwrap();
        assert_eq!(copy.undo(ANA, batch), Err(UndoError::Hidden));
    }

    // A private link to a card that Ana adds and then takes back.
    let mut private = link(1, 20, 98, LinkKind::Supports);
    if let Op::AddLink { level, .. } = &mut private {
        *level = Level::Private;
    }
    let (_, result) = between(vec![add(98, hypothesis())], vec![private]);
    assert_eq!(result, Err(UndoError::Hidden));

    // A link that came back would join a card that Ana can no longer see.
    let mut copy = campaign.clone();
    let supports = link(1, 20, 99, LinkKind::Supports);
    copy.try_do(&person(ANA), vec![supports]).unwrap();
    let cut = Op::RemoveLink { id: LinkId(1) };
    let batch = copy.try_do(&person(ANA), vec![cut]).unwrap();
    copy.try_do(&person(BEN), vec![hide]).unwrap();
    assert_eq!(copy.undo(ANA, batch), Err(UndoError::Hidden));
}

/// Others' private items that moved or went along with a change come back with it.
#[test]
fn it_brings_back_hidden_items_without_a_word() {
    let mut campaign = full();
    let mut arrow = link(1, 20, 30, LinkKind::Supports);
    if let Op::AddLink { level, .. } = &mut arrow {
        *level = Level::Private;
    }
    let ops = vec![arrow, add(99, symptom(1)), level(node(99), Level::Private)];
    campaign.try_do(&person(BEN), ops).unwrap();
    let merge = Op::MergeProblems {
        from: ProblemId(1),
        into: ProblemId(2),
    };
    let before = campaign.board.clone();
    let ops = vec![merge, remove(20)];
    let batch = campaign.try_do(&person(ANA), ops).unwrap();
    assert!(campaign.board.links().is_empty());
    campaign.undo(ANA, batch).unwrap();
    let homes = |board: &Board| board.nodes()[&NodeId(99)].home;
    assert_eq!(homes(&campaign.board), homes(&before));
    let link = &campaign.board.links()[&LinkId(1)];
    assert_eq!(link.visibility, Visibility::Private { owner: BEN });
}

#[test]
fn what_is_public_is_not_undone() {
    let mut campaign = full();
    let added = campaign
        .try_do(&person(ANA), vec![add(99, symptom(1))])
        .unwrap();
    let ops = vec![verify(node(99)), publish(node(99))];
    let published = campaign.try_do(&person(ANA), ops).unwrap();
    // Taking back the check changes nothing: viewers still see a checked version.
    campaign.undo(ANA, published).unwrap();
    let card = &campaign.board.nodes()[&NodeId(99)];
    assert!(matches!(card.visibility, Visibility::Public { .. }));
    assert!(card.verified.is_some());
    let result = campaign.undo(ANA, added);
    assert_eq!(result, Err(UndoError::Public(node(99))));

    // It comes back internal, and has to be published on purpose.
    let removed = campaign.try_do(&person(ANA), vec![remove(99)]).unwrap();
    campaign.undo(ANA, removed).unwrap();
    let card = &campaign.board.nodes()[&NodeId(99)];
    assert_eq!(card.visibility, Visibility::Internal);
    campaign.undo(ANA, added).unwrap();
}

#[test]
fn a_level_is_not_undone_on_a_public_item() {
    let mut campaign = full();
    let hide = level(node(10), Level::Private);
    campaign.try_do(&person(ANA), vec![hide]).unwrap();
    let show = level(node(10), Level::Internal);
    let batch = campaign.try_do(&person(ANA), vec![show]).unwrap();
    let ops = vec![verify(node(10)), publish(node(10))];
    campaign.try_do(&person(ANA), ops).unwrap();
    let result = campaign.undo(ANA, batch);
    assert_eq!(result, Err(UndoError::Public(node(10))));
}

#[test]
fn an_undone_edit_is_checked_only_if_viewers_see_it() {
    let mut campaign = full();
    let ops = vec![verify(node(10)), publish(node(10))];
    campaign.try_do(&person(ANA), ops).unwrap();
    let first = campaign
        .try_do(&person(ANA), vec![retitle(10, "a")])
        .unwrap();
    let mut back = campaign.clone();
    back.undo(ANA, first).unwrap();
    assert!(back.board.nodes()[&NodeId(10)].verified.is_some());

    // Ana's own check shows "a" to viewers. Undo leaves that, and the old title waits.
    let check = vec![verify(node(10))];
    campaign.try_do(&person(ANA), check).unwrap();
    campaign.undo(ANA, first).unwrap();
    let card = &campaign.board.nodes()[&NodeId(10)];
    assert_eq!(card.content.title, "A title");
    assert_eq!(card.verified, None);
    let Visibility::Public { shown, .. } = &card.visibility else {
        panic!()
    };
    assert_eq!(shown.title, "a");
}

#[test]
fn you_undo_your_own_changes_and_those_of_your_ai() {
    let mut campaign = full();
    let started = campaign
        .try_do(&algorithm(Some(ANA)), vec![add(99, symptom(1))])
        .unwrap();
    let alone = campaign
        .try_do(&algorithm(None), vec![add(98, symptom(1))])
        .unwrap();
    let note = campaign
        .try_do(&agent(ANA), vec![add(97, NodeKind::Note)])
        .unwrap();
    for id in [started, alone, note] {
        assert_eq!(campaign.clone().undo(BEN, id), Err(UndoError::NotYours));
    }
    assert_eq!(next_undo(&campaign.log, ANA), Some(note));
    assert_eq!(next_undo(&campaign.log, BEN), None);
    let undone = campaign.undo(ANA, note).unwrap();
    assert_eq!(
        campaign.clone().undo(ANA, note),
        Err(UndoError::AlreadyUndone)
    );
    assert_eq!(next_undo(&campaign.log, ANA), Some(started));
    assert_eq!(next_redo(&campaign.log, ANA), Some(undone));
    assert_eq!(campaign.clone().undo(ANA, alone), Err(UndoError::NotYours));
    let redone = campaign.undo(ANA, undone).unwrap();
    assert_eq!(next_undo(&campaign.log, ANA), Some(redone));
    assert_eq!(next_redo(&campaign.log, ANA), None);

    // An AI can't undo, not even its own changes.
    let batch = campaign.batch(&agent(ANA));
    let (last, earlier) = campaign.log.split_last().unwrap();
    assert!(!earlier.is_empty());
    let result = undo(&campaign.board, &batch, std::slice::from_ref(last), &[]);
    assert_eq!(result.map(|_| ()), Err(UndoError::NotYours));
}

#[test]
fn a_new_change_ends_redo_and_a_suggestion_doesnt() {
    let mut campaign = full();
    let batch = campaign
        .try_do(&person(ANA), vec![retitle(10, "a")])
        .unwrap();
    let undone = campaign.undo(ANA, batch).unwrap();
    let base = campaign.board.seq();
    let suggestion = propose(1, base, vec![retitle(11, "b")]);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    assert_eq!(next_redo(&campaign.log, ANA), Some(undone));
    campaign
        .try_do(&person(ANA), vec![retitle(11, "c")])
        .unwrap();
    assert_eq!(next_redo(&campaign.log, ANA), None);
}

/// Checking a public card records nothing to undo, and is still a change to its content.
#[test]
fn it_stops_when_someone_showed_the_change_to_viewers() {
    let mut campaign = full();
    let ops = vec![verify(node(10)), publish(node(10))];
    campaign.try_do(&person(ANA), ops).unwrap();
    let batch = campaign
        .try_do(&person(ANA), vec![retitle(10, "a")])
        .unwrap();
    campaign
        .try_do(&person(BEN), vec![verify(node(10))])
        .unwrap();
    let error = campaign.undo(ANA, batch).unwrap_err();
    let card = Subject::Node(NodeId(10));
    assert!(changed(card, person(BEN))(&error), "{error:?}");
}

#[test]
fn it_stops_when_someone_published_since() {
    let hide = level(node(10), Level::Private);
    let mut campaign = full();
    campaign.try_do(&person(ANA), vec![hide]).unwrap();
    let show = level(node(10), Level::Internal);
    let batch = campaign.try_do(&person(ANA), vec![show.clone()]).unwrap();
    let ops = vec![verify(node(10)), publish(node(10)), show];
    campaign.try_do(&person(BEN), ops).unwrap();
    // Internal again, but Ben decided that.
    let error = campaign.undo(ANA, batch).unwrap_err();
    let card = Subject::Node(NodeId(10));
    assert!(changed(card, person(BEN))(&error), "{error:?}");
}

/// Names a link that someone removed only to who could see it.
#[test]
fn a_removed_link_is_named_to_who_saw_it() {
    let supports = |id, from| link(id, from, 30, LinkKind::Supports);
    let mut campaign = full();
    let ops = vec![supports(1, 20), supports(2, 21)];
    campaign.try_do(&person(ANA), ops).unwrap();
    let edit = |id, rationale: &str| Op::EditLink {
        id: LinkId(id),
        rationale: rationale.to_owned(),
    };
    let first = campaign.try_do(&person(ANA), vec![edit(1, "a")]).unwrap();
    let second = campaign.try_do(&person(ANA), vec![edit(2, "a")]).unwrap();
    let cut = |id| Op::RemoveLink { id: LinkId(id) };
    let mut plain = campaign.clone();
    let ops = vec![cut(1), cut(2), remove(20)];
    plain.try_do(&person(BEN), ops).unwrap();
    for (batch, id) in [(first, 1), (second, 2)] {
        let error = plain.clone().undo(ANA, batch).unwrap_err();
        let arrow = Subject::Link(LinkId(id));
        assert!(changed(arrow, person(BEN))(&error), "{error:?}");
    }

    // Here Ana could no longer see either end.
    let bens = vec![add(98, hypothesis())];
    campaign.try_do(&person(BEN), bens).unwrap();
    let arrow = link(3, 20, 98, LinkKind::Supports);
    campaign.try_do(&person(ANA), vec![arrow]).unwrap();
    let batch = campaign.try_do(&person(ANA), vec![edit(3, "a")]).unwrap();
    let hide = level(node(98), Level::Private);
    let ops = vec![hide, cut(3), cut(1), remove(98)];
    campaign.try_do(&person(BEN), ops).unwrap();
    assert_eq!(campaign.undo(ANA, batch), Err(UndoError::Hidden));
}

#[test]
fn an_old_text_brought_back_counts_as_new() {
    let mut campaign = full();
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
    campaign.try_do(&agent(ANA), vec![write.clone()]).unwrap();
    let cut = Op::RemoveParagraph { id: ParagraphId(1) };
    let batch = campaign.try_do(&person(ANA), vec![cut]).unwrap();
    let base = campaign.board.seq();
    campaign.undo(ANA, batch).unwrap();
    let paragraph = &campaign.board.paragraphs()[&ParagraphId(1)];
    assert!(paragraph.content_seq > base);
    assert!(paragraph.written_from < base);
}

#[test]
fn a_paragraph_that_was_given_back_stays_so() {
    let mut campaign = full();
    let write = |text: &str, fixed: &str| Op::WriteParagraph {
        id: ParagraphId(1),
        base_seq: Seq(0),
        version: ReportVersion::Internal,
        section: Section::Summary,
        order: 0,
        text: text.to_owned(),
        fixed: Some(fixed.to_owned()),
        rests_on: [NodeId(10)].into(),
    };
    let now = |campaign: &Campaign| {
        assert_eq!(campaign.replayed(), campaign.board);
        let paragraph = campaign.board.paragraphs()[&ParagraphId(1)].clone();
        (
            paragraph.text,
            paragraph.fixed.unwrap(),
            paragraph.edited_by,
        )
    };
    let is = |text: &str, fixed: &str, by| (text.to_owned(), fixed.to_owned(), by);
    let by_algorithm = |text: &str| vec![write(text, text)];
    campaign
        .try_do(&algorithm(None), by_algorithm("It was slow."))
        .unwrap();
    assert_eq!(now(&campaign), is("It was slow.", "It was slow.", None));

    let own = vec![write("Far too slow.", "It was slow.")];
    campaign.try_do(&person(ANA), own).unwrap();
    let edited = is("Far too slow.", "It was slow.", Some(ANA));
    assert_eq!(now(&campaign), edited);
    let result = campaign
        .clone()
        .try_do(&algorithm(None), by_algorithm("It got slower."));
    assert_eq!(result, Err(OpError::EnteredByAPerson));

    // Also when the sentence is another one by now, and when someone else does it.
    let back = campaign
        .try_do(&person(BEN), by_algorithm("It took 4 s."))
        .unwrap();
    let given_back = is("It took 4 s.", "It took 4 s.", None);
    assert_eq!(now(&campaign), given_back);
    let undone = campaign.undo(BEN, back).unwrap();
    assert_eq!(now(&campaign), edited);
    campaign.undo(BEN, undone).unwrap();
    assert_eq!(now(&campaign), given_back);
    campaign
        .try_do(&algorithm(None), by_algorithm("It got slower."))
        .unwrap();
    assert_eq!(now(&campaign), is("It got slower.", "It got slower.", None));
}

#[test]
fn it_says_nothing_about_a_problem_that_became_hidden() {
    let mut campaign = full();
    let own = Op::AddNode {
        id: NodeId(98),
        home: Some(Home {
            problem: ProblemId(2),
            place: None,
        }),
        level: Some(Level::Internal),
        content: content(symptom(1)),
    };
    campaign.try_do(&person(BEN), vec![own]).unwrap();
    let id = ProblemId(2);
    let rename = Op::RenameProblem {
        id,
        name: "New".to_owned(),
    };
    let put = Op::PlaceProblem {
        id,
        place: Some(Place { x: 1, y: 1 }),
    };
    let mut undone = campaign.clone();
    for op in [rename, put] {
        let mut campaign = campaign.clone();
        let batch = campaign.try_do(&person(ANA), vec![op]).unwrap();
        campaign.clone().undo(ANA, batch).unwrap();
        let hide = vec![level(node(98), Level::Private)];
        campaign.try_do(&person(BEN), hide).unwrap();
        assert_eq!(campaign.undo(ANA, batch), Err(UndoError::Hidden));
    }
    // Hers alone hides it, or brings it back.
    let away = Op::MoveNode {
        id: NodeId(10),
        home: Home {
            problem: ProblemId(1),
            place: None,
        },
    };
    let here = Op::MoveNode {
        id: NodeId(10),
        home: Home {
            problem: id,
            place: None,
        },
    };
    let rename = Op::RenameProblem {
        id,
        name: "New".to_owned(),
    };
    let mut own = campaign.clone();
    own.try_do(&person(ANA), vec![here.clone()]).unwrap();
    let hide = vec![level(node(98), Level::Private)];
    own.try_do(&person(BEN), hide.clone()).unwrap();
    let before = own.board.problems().clone();
    let batch = own
        .try_do(&person(ANA), vec![rename.clone(), away])
        .unwrap();
    own.undo(ANA, batch).unwrap();
    assert_eq!(own.board.problems()[&id].name, before[&id].name);
    let mut own = campaign.clone();
    let batch = own
        .try_do(&person(ANA), vec![rename, here.clone()])
        .unwrap();
    own.try_do(&person(BEN), hide.clone()).unwrap();
    own.undo(ANA, batch).unwrap();

    // Also when the same batch added it.
    let mut own = campaign.clone();
    own.try_do(&person(ANA), vec![here]).unwrap();
    own.try_do(&person(BEN), hide).unwrap();
    let ops = vec![
        add_problem(9),
        Op::PlaceProblem {
            id: ProblemId(9),
            place: Some(Place { x: 1, y: 1 }),
        },
        Op::MergeProblems {
            from: id,
            into: ProblemId(9),
        },
        remove(10),
    ];
    let batch = own.try_do(&person(ANA), ops).unwrap();
    own.undo(ANA, batch).unwrap();

    // A problem that is gone isn't hidden.
    let batch = undone.try_do(&person(ANA), vec![add_problem(9)]).unwrap();
    undone.undo(ANA, batch).unwrap();
}

/// Redo needs to know that it was checked before.
#[test]
fn undoing_a_check_can_be_redone() {
    let mut campaign = full();
    let checked = |campaign: &Campaign| campaign.board.nodes()[&NodeId(10)].verified;
    let batch = campaign
        .try_do(&person(ANA), vec![verify(node(10))])
        .unwrap();
    let before = checked(&campaign);
    let undone = campaign.undo(ANA, batch).unwrap();
    assert_eq!(checked(&campaign), None);
    campaign.undo(ANA, undone).unwrap();
    assert!(before.is_some());
    assert_eq!(checked(&campaign), before);
}

/// What the first batch replaced doesn't say that it was checked since.
#[test]
fn after_a_redo_only_the_redo_can_be_undone() {
    let mut campaign = suggested();
    let removed = campaign.try_do(&person(ANA), vec![remove(10)]).unwrap();
    let back = campaign.undo(ANA, removed).unwrap();
    let check = campaign
        .try_do(&person(BEN), vec![verify(node(10))])
        .unwrap();
    campaign.undo(BEN, check).unwrap();
    let again = campaign.undo(ANA, back).unwrap();
    let old = campaign.clone().undo(ANA, removed);
    assert_eq!(old, Err(UndoError::AlreadyUndone));
    assert_eq!(next_undo(&campaign.log, ANA), Some(again));
    campaign.undo(ANA, again).unwrap();
    assert!(campaign.board.nodes()[&NodeId(10)].was_checked);
}

/// What an AI fills in belongs to the change before it, also with someone's change in between.
#[test]
fn what_an_ai_fills_in_is_one_undo_with_its_change() {
    let mut campaign = full();
    let before = campaign.board.clone();
    let earlier = next_undo(&campaign.log, ANA);
    let (file, arrow) = (99, 9);
    let mut about = link(arrow, file, 30, LinkKind::About);
    if let Op::AddLink { content, .. } = &mut about {
        content.side_by = Filled::Open;
    }
    let added = campaign
        .try_do(&person(ANA), vec![add(file, evidence()), about])
        .unwrap();
    campaign
        .try_do(&person(BEN), vec![retitle(10, "b")])
        .unwrap();
    let id = LinkId(arrow);
    let side = Side::For;
    for op in [body(file), when(file), Op::SetSide { id, side }] {
        campaign.try_do(&agent(ANA), vec![op]).unwrap();
        assert_eq!(next_undo(&campaign.log, ANA), Some(added));
    }
    let filled = campaign.board.clone();

    let undone = campaign.undo(ANA, added).unwrap();
    assert_eq!(campaign.board.nodes().len(), before.nodes().len());
    assert_eq!(campaign.board.links(), before.links());
    assert_eq!(title(&campaign, 10), "b");
    assert_eq!(next_undo(&campaign.log, ANA), earlier);
    assert_eq!(next_redo(&campaign.log, ANA), Some(undone));

    let redone = campaign.undo(ANA, undone).unwrap();
    let content = |board: &Board| {
        let node = board.nodes()[&NodeId(file)].content.clone();
        (node, board.links()[&LinkId(arrow)].content.clone())
    };
    assert_eq!(content(&campaign.board), content(&filled));
    assert_eq!(next_undo(&campaign.log, ANA), Some(redone));
    assert_eq!(campaign.replayed(), campaign.board);
    // Undoing it once more takes all of it back again.
    campaign.undo(ANA, redone).unwrap();
    assert_eq!(campaign.board.nodes().len(), before.nodes().len());
}

fn body(id: u128) -> Op {
    let (title, body) = (None, Some("What it shows".to_owned()));
    let id = NodeId(id);
    Op::EditNode { id, title, body }
}

fn when(id: u128) -> Op {
    let (id, time) = (NodeId(id), time(TimeSource::Ai));
    Op::SetTime { id, time }
}

#[test]
fn a_colleague_between_a_change_and_its_fill_is_in_the_way() {
    let mut campaign = full();
    let added = campaign
        .try_do(&person(ANA), vec![add(99, evidence())])
        .unwrap();
    campaign
        .try_do(&person(BEN), vec![retitle(99, "b")])
        .unwrap();
    campaign.try_do(&agent(ANA), vec![body(99)]).unwrap();
    let error = campaign.undo(ANA, added).unwrap_err();
    let card = Subject::Node(NodeId(99));
    assert!(changed(card, person(BEN))(&error), "{error:?}");
}

#[test]
fn a_level_keeps_what_was_filled_in_after_it() {
    let mut campaign = full();
    let added = campaign
        .try_do(&person(ANA), vec![add(99, evidence())])
        .unwrap();
    let hidden = level(node(99), Level::Private);
    let hidden = campaign.try_do(&person(ANA), vec![hidden]).unwrap();
    campaign.try_do(&agent(ANA), vec![when(99)]).unwrap();
    assert_eq!(next_undo(&campaign.log, ANA), Some(hidden));
    let content = campaign.board.nodes()[&NodeId(99)].content.clone();
    let shown = campaign.undo(ANA, hidden).unwrap();
    assert_eq!(campaign.board.nodes()[&NodeId(99)].content, content);
    assert_eq!(next_undo(&campaign.log, ANA), Some(added));

    // Redo stays possible, because the AI filled in something else.
    campaign.try_do(&agent(ANA), vec![body(99)]).unwrap();
    assert_eq!(next_redo(&campaign.log, ANA), Some(shown));
    campaign.undo(ANA, shown).unwrap();
}

#[test]
fn a_move_keeps_what_was_filled_in_after_it() {
    let mut campaign = full();
    let ops = vec![add(99, symptom(1)), add_problem(98)];
    let added = campaign.try_do(&person(ANA), ops).unwrap();
    let moved = campaign
        .try_do(&person(ANA), vec![move_to(99, 98)])
        .unwrap();
    campaign.try_do(&agent(ANA), vec![when(99)]).unwrap();
    assert_eq!(next_undo(&campaign.log, ANA), Some(moved));
    let content = campaign.board.nodes()[&NodeId(99)].content.clone();
    campaign.undo(ANA, moved).unwrap();
    let card = &campaign.board.nodes()[&NodeId(99)];
    assert_eq!(card.home.unwrap().problem, ProblemId(1));
    assert_eq!(card.content, content);
    assert_eq!(next_undo(&campaign.log, ANA), Some(added));
}

#[test]
fn a_fill_ends_the_redo_of_what_it_touched() {
    let mut campaign = full();
    campaign
        .try_do(&person(ANA), vec![add(99, evidence())])
        .unwrap();
    let batch = campaign
        .try_do(&person(ANA), vec![retitle(99, "a")])
        .unwrap();
    campaign.undo(ANA, batch).unwrap();
    campaign.try_do(&agent(ANA), vec![body(99)]).unwrap();
    assert_eq!(next_redo(&campaign.log, ANA), None);
}

/// An undo by hand of what an AI filled in without a change of the same person before it.
#[test]
fn a_fill_on_someone_elses_file_is_a_step_of_its_own() {
    let mut campaign = full();
    campaign
        .try_do(&person(BEN), vec![add(99, evidence())])
        .unwrap();
    let fill = campaign.try_do(&agent(ANA), vec![body(99)]).unwrap();
    assert_eq!(next_undo(&campaign.log, ANA), Some(fill));
    campaign.undo(ANA, fill).unwrap();
    assert_eq!(campaign.board.nodes()[&NodeId(99)].content.body, "");
}
