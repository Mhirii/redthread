//! An AI never replaces what a person wrote or filled in, not even with the `approve` permission.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::*;

use crate::help::*;
use crate::rules::suggested;

/// What an AI with the `approve` permission gets when it suggests this and accepts it itself.
fn by_ai(campaign: &Campaign, op: Op) -> Result<BatchId, OpError> {
    accepted(campaign, &agent(ANA), &agent(ANA), op)
}

fn accepted(
    campaign: &Campaign,
    author: &Actor,
    accepter: &Actor,
    op: Op,
) -> Result<BatchId, OpError> {
    let mut campaign = campaign.clone();
    let suggestion = propose(500, campaign.board.seq(), vec![op]);
    campaign.try_do(author, vec![suggestion]).unwrap();
    campaign.accept(accepter, &[500])
}

/// A person entered one thing. What an AI can't change any more, and what it still can.
struct Case {
    entered: Op,
    clashes: Op,
    beside: Op,
}

fn edit(title: Option<&str>, body: Option<&str>, id: u128) -> Op {
    Op::EditNode {
        id: NodeId(id),
        title: title.map(str::to_owned),
        body: body.map(str::to_owned),
    }
}

fn settle(text: &str) -> Op {
    Op::SetWouldSettle {
        id: NodeId(30),
        text: text.to_owned(),
    }
}

fn set_runs(ids: &[u128]) -> Op {
    Op::SetRuns {
        id: NodeId(30),
        runs: runs(ids),
    }
}

fn findings(metric: Option<&str>, failed: Option<u64>) -> Op {
    let measured = metric.map(|metric| Measured {
        metric: metric.to_owned(),
        value: Amount::Time { millis: Millis(1) },
        limit: None,
        per_run: Vec::new(),
        without_consequences: None,
        normal: None,
    });
    let consequence = |failed_samples| Consequence {
        element: Some(ElementId(1)),
        name: "Login".to_owned(),
        failed_samples,
        skipped_samples: 0,
        via: Vec::new(),
    };
    Op::SetFindings {
        id: NodeId(10),
        measured,
        consequences: failed.map(consequence).into_iter().collect(),
        time: None,
        phases: None,
        affected: None,
    }
}

fn shows(run: Option<u128>, file: u128, strokes: u16) -> Op {
    Op::SetEvidence {
        id: NodeId(20),
        run: run.map(RunId),
        content: EvidenceContent::File { file: FileId(file) },
        strokes: (0..strokes)
            .map(|x| Stroke(vec![Point { x, y: 0 }]))
            .collect(),
    }
}

fn values(what: &str) -> Vec<BeforeAfter> {
    let one = BeforeAfter {
        what: what.to_owned(),
        before: "20".to_owned(),
        after: "50".to_owned(),
    };
    vec![one]
        .into_iter()
        .filter(|it| !it.what.is_empty())
        .collect()
}

fn fix(status: FixStatus, effort: &str, what: &str) -> Op {
    Op::SetRecommendation {
        id: NodeId(50),
        status,
        effort: effort.to_owned(),
        values: values(what),
    }
}

fn changed(after: Option<u128>, before: Option<u128>, what: &str) -> Op {
    Op::SetChange {
        id: NodeId(60),
        after: after.map(RunId),
        before: before.map(RunId),
        values: values(what),
    }
}

fn decide(id: u128, verdict: Verdict) -> Op {
    Op::SetHypothesis {
        id: NodeId(id),
        verdict,
    }
}

fn cause(confirmed: bool) -> Op {
    Op::SetCause {
        id: NodeId(40),
        confirmed,
    }
}

fn set_time(source: TimeSource) -> Op {
    Op::SetTime {
        id: NodeId(20),
        time: time(source),
    }
}

fn place(x: i32) -> Option<Place> {
    Some(Place { x, y: 0 })
}

fn moved(problem: u128, place: Option<Place>) -> Op {
    let home = Home {
        problem: ProblemId(problem),
        place,
    };
    Op::MoveNode {
        id: NodeId(10),
        home,
    }
}

fn answer(text: Option<&str>) -> Op {
    Op::AnswerQuestion {
        id: NodeId(70),
        text: text.map(str::to_owned),
    }
}

fn cases_on_cards() -> Vec<Case> {
    let case = |entered, clashes, beside| Case {
        entered,
        clashes,
        beside,
    };
    let left_out = Op::SetLeftOut {
        id: NodeId(31),
        left_out: Some(LeftOut {
            run: RunId(1),
            window: window(1, 2),
        }),
    };
    let ruled_out = Verdict::RuledOut {
        reason: "Too late".to_owned(),
    };
    let to_cause = Op::SetRole {
        id: NodeId(30),
        role: CardRole::RootCause,
    };
    let open = FixStatus::Open;
    let (title, body) = (Some("New"), Some("Text"));
    vec![
        // Saving the title it already has is enough.
        case(
            edit(Some("A title"), None, 11),
            edit(title, None, 11),
            edit(None, body, 11),
        ),
        case(
            edit(None, body, 11),
            edit(None, Some("Other"), 11),
            edit(title, None, 11),
        ),
        case(
            edit(None, body, 20),
            edit(None, Some("Other"), 20),
            edit(title, None, 20),
        ),
        case(set_runs(&[1, 2]), set_runs(&[1]), to_cause.clone()),
        case(settle("A longer run"), settle("Nothing"), set_runs(&[2])),
        case(settle("A longer run"), to_cause, edit(title, None, 30)),
        case(
            left_out,
            Op::RemoveNode { id: NodeId(31) },
            edit(title, None, 31),
        ),
        case(
            findings(Some("p95"), None),
            findings(Some("p99"), None),
            findings(Some("p95"), Some(3)),
        ),
        case(
            findings(None, Some(3)),
            findings(None, None),
            findings(Some("p95"), Some(3)),
        ),
        case(
            shows(Some(1), 1, 0),
            shows(Some(2), 1, 0),
            shows(Some(1), 1, 1),
        ),
        case(shows(None, 2, 0), shows(None, 3, 0), shows(Some(1), 2, 1)),
        case(shows(None, 1, 1), shows(None, 1, 2), shows(Some(1), 1, 1)),
        case(
            fix(FixStatus::Done, "", ""),
            fix(FixStatus::Worked, "", ""),
            fix(FixStatus::Done, "An hour", "Pool"),
        ),
        case(
            fix(open, "An hour", ""),
            fix(open, "A day", ""),
            fix(FixStatus::Done, "An hour", "Pool"),
        ),
        case(
            fix(open, "", "Pool"),
            fix(open, "", ""),
            fix(FixStatus::Done, "An hour", "Pool"),
        ),
        case(
            changed(Some(1), None, ""),
            changed(Some(2), None, ""),
            changed(Some(1), Some(2), "Pool"),
        ),
        case(
            changed(None, Some(1), ""),
            changed(None, Some(2), ""),
            changed(Some(2), Some(1), "Pool"),
        ),
        case(
            changed(None, None, "Pool"),
            changed(None, None, "Heap"),
            changed(Some(2), Some(1), "Pool"),
        ),
        case(
            answer(Some("Yes")),
            answer(Some("No")),
            edit(title, None, 70),
        ),
        case(answer(Some("Yes")), answer(None), edit(None, body, 70)),
        case(
            decide(32, Verdict::Confirmed),
            decide(32, Verdict::Open),
            edit(title, None, 32),
        ),
        // Not even to agree: it would no longer say who decided.
        case(
            decide(32, Verdict::Confirmed),
            decide(32, Verdict::Confirmed),
            edit(title, None, 32),
        ),
        case(
            decide(32, ruled_out),
            decide(32, Verdict::Confirmed),
            edit(title, None, 32),
        ),
        case(cause(true), cause(false), edit(title, None, 40)),
        case(
            set_time(TimeSource::Human),
            Op::SetTime {
                id: NodeId(20),
                time: None,
            },
            // The same time stays hers.
            set_time(TimeSource::Data),
        ),
        case(
            moved(1, place(1)),
            moved(1, place(2)),
            edit(title, None, 10),
        ),
        case(moved(1, place(1)), moved(2, None), edit(title, None, 10)),
        case(
            moved(1, place(1)),
            Op::MergeProblems {
                from: ProblemId(1),
                into: ProblemId(2),
            },
            edit(title, None, 10),
        ),
    ]
}

fn card_of(op: &Op) -> NodeId {
    match op {
        Op::EditNode { id, .. }
        | Op::MoveNode { id, .. }
        | Op::SetHypothesis { id, .. }
        | Op::SetCause { id, .. }
        | Op::SetRuns { id, .. }
        | Op::SetWouldSettle { id, .. }
        | Op::SetLeftOut { id, .. }
        | Op::SetTime { id, .. }
        | Op::SetFindings { id, .. }
        | Op::SetEvidence { id, .. }
        | Op::SetRecommendation { id, .. }
        | Op::SetChange { id, .. }
        | Op::AnswerQuestion { id, .. } => *id,
        _ => panic!("{op:?}"),
    }
}

fn check(before: &Campaign, case: Case, remove: Op) {
    let Case {
        entered,
        clashes,
        beside,
    } = case;
    for op in [&clashes, &beside, &remove] {
        by_ai(before, op.clone()).unwrap();
    }
    let mut campaign = before.clone();
    campaign
        .try_do(&person(BEN), vec![entered.clone()])
        .unwrap();
    assert_eq!(campaign.replayed(), campaign.board);
    for op in [clashes, remove] {
        let refused = Err(OpError::EnteredByAPerson);
        assert_eq!(by_ai(&campaign, op.clone()), refused, "{entered:?} {op:?}");
        // Whoever wrote it.
        let from_a_person = accepted(&campaign, &person(BEN), &agent(ANA), op.clone());
        assert_eq!(from_a_person, refused, "{entered:?} {op:?}");
        accepted(&campaign, &agent(ANA), &person(ANA), op).unwrap();
    }
    by_ai(&campaign, beside.clone()).unwrap();
    // Nor in two steps.
    let base = campaign.board.seq();
    let suggestion = propose(600, base, vec![beside]);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    campaign.accept(&agent(ANA), &[600]).unwrap();
    let remove = Op::RemoveNode {
        id: card_or_none(&entered).unwrap_or(NodeId(20)),
    };
    assert_eq!(by_ai(&campaign, remove), Err(OpError::EnteredByAPerson));
}

fn card_or_none(op: &Op) -> Option<NodeId> {
    let on_a_link = matches!(op, Op::EditLink { .. } | Op::SetSide { .. });
    (!on_a_link).then(|| card_of(op))
}

#[test]
fn ai_keeps_every_field_a_person_entered() {
    for case in cases_on_cards() {
        let remove = Op::RemoveNode {
            id: card_of(&case.entered),
        };
        check(&suggested(), case, remove);
    }
}

#[test]
fn ai_keeps_the_reason_and_the_side_of_a_link() {
    let mut campaign = suggested();
    let mut arrow = link(1, 20, 30, LinkKind::Supports);
    if let Op::AddLink { content, .. } = &mut arrow {
        content.rationale = "Same minute".to_owned();
    }
    let suggestion = propose(1, campaign.board.seq(), vec![arrow]);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    campaign.accept(&agent(ANA), &[1]).unwrap();
    let id = LinkId(1);
    let reason = |text: &str| Op::EditLink {
        id,
        rationale: text.to_owned(),
    };
    let side = |side| Op::SetSide { id, side };
    for (entered, clashes, beside) in [
        (reason("Same minute"), reason(""), side(Side::Against)),
        (side(Side::For), side(Side::Neither), reason("Same second")),
    ] {
        let case = Case {
            entered,
            clashes,
            beside,
        };
        check(&campaign, case, Op::RemoveLink { id });
    }
}

#[test]
fn ai_keeps_the_name_and_the_place_of_a_problem() {
    let id = ProblemId(1);
    let rename = |name: &str| Op::RenameProblem {
        id,
        name: name.to_owned(),
    };
    let put = |x| Op::PlaceProblem {
        id,
        place: place(x),
    };
    let merge = Op::MergeProblems {
        from: id,
        into: ProblemId(2),
    };
    let cases = [
        (rename("Slow checkout"), rename("Slow"), put(1)),
        (put(1), put(2), rename("Slow")),
    ];
    for (entered, clashes, beside) in cases {
        let mut campaign = suggested();
        for op in [&clashes, &beside, &merge] {
            by_ai(&campaign, op.clone()).unwrap();
        }
        campaign.try_do(&person(BEN), vec![entered]).unwrap();
        for op in [clashes, merge.clone()] {
            let refused = Err(OpError::EnteredByAPerson);
            assert_eq!(by_ai(&campaign, op.clone()), refused, "{op:?}");
            accepted(&campaign, &agent(ANA), &person(ANA), op).unwrap();
        }
        by_ai(&campaign, beside).unwrap();
    }
}

/// Also when they left everything on it empty.
#[test]
fn ai_removes_nothing_a_person_added() {
    let mut note = add(99, NodeKind::Note);
    if let Op::AddNode { content, .. } = &mut note {
        content.title.clear();
    }
    let arrow = link(1, 10, 11, LinkKind::Recurs);
    for (added, remove) in [
        (note, Op::RemoveNode { id: NodeId(99) }),
        (arrow.clone(), Op::RemoveLink { id: LinkId(1) }),
        // The link would go with its card.
        (arrow, Op::RemoveNode { id: NodeId(10) }),
        (
            add_problem(3),
            Op::MergeProblems {
                from: ProblemId(3),
                into: ProblemId(1),
            },
        ),
    ] {
        let mut campaign = suggested();
        let own = propose(1, campaign.board.seq(), vec![added.clone()]);
        campaign.clone().try_do(&agent(ANA), vec![own]).unwrap();
        campaign.try_do(&person(ANA), vec![added]).unwrap();
        let refused = Err(OpError::EnteredByAPerson);
        assert_eq!(by_ai(&campaign, remove.clone()), refused, "{remove:?}");
    }
}

/// An algorithm updates its own measurements, not those a person typed.
#[test]
fn an_algorithm_keeps_them_too() {
    let mut campaign = suggested();
    let detection = algorithm(None);
    let ops = vec![findings(Some("p95"), None)];
    campaign.try_do(&detection, ops.clone()).unwrap();
    campaign.try_do(&person(ANA), ops).unwrap();
    let again = campaign.try_do(&detection, vec![findings(Some("p99"), None)]);
    assert_eq!(again, Err(OpError::EnteredByAPerson));
}

/// A refusal would tell Ana that something of Ben's is there.
#[test]
fn what_is_hidden_is_not_given_away() {
    let mut campaign = suggested();
    let private = |mut op| {
        if let Op::AddNode { level, .. } = &mut op {
            *level = Some(Level::Private);
        }
        op
    };
    let mut arrow = link(2, 21, 30, LinkKind::Supports);
    if let Op::AddLink { level, .. } = &mut arrow {
        *level = Level::Private;
    }
    let bens = vec![
        private(add(98, hypothesis())),
        // Hidden with its card.
        link(1, 20, 98, LinkKind::Supports),
        arrow,
        Op::MoveNode {
            id: NodeId(98),
            home: Home {
                problem: ProblemId(1),
                place: place(1),
            },
        },
    ];
    campaign.try_do(&person(BEN), bens).unwrap();
    for op in [
        Op::RemoveNode { id: NodeId(20) },
        Op::RemoveNode { id: NodeId(21) },
        Op::MergeProblems {
            from: ProblemId(1),
            into: ProblemId(2),
        },
    ] {
        by_ai(&campaign, op).unwrap();
    }
}

/// Undo brings the marks back with the text.
#[test]
fn a_mark_comes_back_with_its_text() {
    let mut campaign = suggested();
    let entered = edit(Some("Hers"), None, 11);
    campaign.try_do(&person(ANA), vec![entered]).unwrap();
    let suggestion = propose(1, campaign.board.seq(), vec![edit(Some("Its"), None, 11)]);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    let batch = campaign.accept(&person(ANA), &[1]).unwrap();
    let again = edit(Some("Its own"), None, 11);
    by_ai(&campaign, again.clone()).unwrap();
    campaign.undo(ANA, batch).unwrap();
    assert_eq!(by_ai(&campaign, again), Err(OpError::EnteredByAPerson));
}

/// Ana accepts an edit for its title. The rest of it repeats what she wrote, which stays hers.
#[test]
fn a_mark_survives_the_same_value() {
    let mut campaign = suggested();
    let mut arrow = link(1, 20, 30, LinkKind::About);
    if let Op::AddLink { content, .. } = &mut arrow {
        content.rationale = "Hers".to_owned();
        content.side_by = Filled::Person;
    }
    let reason = |text: &str| Op::EditLink {
        id: LinkId(1),
        rationale: text.to_owned(),
    };
    let side = |side| Op::SetSide {
        id: LinkId(1),
        side,
    };
    let rename = |name: &str| Op::RenameProblem {
        id: ProblemId(1),
        name: name.to_owned(),
    };
    let hers = vec![
        edit(None, Some("Hers"), 20),
        edit(None, Some("Hers"), 10),
        set_time(TimeSource::Human),
        rename("Hers"),
        arrow,
    ];
    campaign.try_do(&person(ANA), hers).unwrap();
    let again = vec![
        edit(Some("Its"), Some("Hers"), 20),
        edit(Some("Its"), Some("Hers"), 10),
        set_time(TimeSource::Ai),
        rename("Hers"),
        reason("Hers"),
        side(Side::Neither),
    ];
    let suggestion = propose(1, campaign.board.seq(), again);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    campaign.accept(&person(ANA), &[1]).unwrap();
    for op in [
        edit(None, Some("Its"), 20),
        edit(None, Some("Its"), 10),
        Op::SetTime {
            id: NodeId(20),
            time: None,
        },
        rename("Its"),
        reason("Its"),
        side(Side::For),
    ] {
        let refused = Err(OpError::EnteredByAPerson);
        assert_eq!(by_ai(&campaign, op.clone()), refused, "{op:?}");
    }
    by_ai(&campaign, edit(Some("Its own"), None, 20)).unwrap();
}

/// She changed one value of a form. The others are still the AI's.
#[test]
fn a_person_owns_only_what_they_changed() {
    let mut campaign = suggested();
    by_ai_for_good(&mut campaign, fix(FixStatus::Open, "An hour", "Pool"));
    by_ai_for_good(&mut campaign, findings(Some("p95"), Some(3)));
    let ops = vec![
        fix(FixStatus::Done, "An hour", "Pool"),
        findings(Some("p95"), Some(4)),
    ];
    campaign.try_do(&person(ANA), ops).unwrap();
    by_ai(&campaign, fix(FixStatus::Done, "A day", "Heap")).unwrap();
    let detection = algorithm(None);
    let measured = vec![findings(Some("p99"), Some(4))];
    campaign.clone().try_do(&detection, measured).unwrap();
    for op in [
        fix(FixStatus::Open, "An hour", "Pool"),
        findings(Some("p95"), Some(3)),
    ] {
        assert_eq!(by_ai(&campaign, op), Err(OpError::EnteredByAPerson));
    }
}

fn by_ai_for_good(campaign: &mut Campaign, op: Op) {
    let id = campaign.board.seq().0;
    let suggestion = propose(u128::from(id) + 1000, campaign.board.seq(), vec![op]);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    let accepted = campaign.accept(&agent(ANA), &[u128::from(id) + 1000]);
    accepted.unwrap();
}

#[test]
fn reopening_and_the_role_are_decisions_too() {
    let role = |role| Op::SetRole {
        id: NodeId(31),
        role,
    };
    for (first, hers, again) in [
        (
            decide(32, Verdict::Confirmed),
            decide(32, Verdict::Open),
            decide(32, Verdict::Confirmed),
        ),
        (cause(true), cause(false), cause(true)),
        (
            edit(Some("Its"), None, 31),
            role(CardRole::RootCause),
            role(CardRole::Hypothesis),
        ),
    ] {
        let mut campaign = suggested();
        by_ai_for_good(&mut campaign, first);
        campaign.try_do(&person(ANA), vec![hers]).unwrap();
        assert_eq!(by_ai(&campaign, again), Err(OpError::EnteredByAPerson));
    }
    // Nobody decided about a new card yet, whoever added it.
    let mut campaign = suggested();
    campaign
        .try_do(&person(ANA), vec![add(99, hypothesis())])
        .unwrap();
    by_ai(&campaign, decide(99, Verdict::Confirmed)).unwrap();
}

/// What a person wrote in a suggestion is theirs, also when an AI accepted it.
#[test]
fn it_is_the_authors_whoever_accepts() {
    for (hers, again) in [
        (answer(Some("Yes")), answer(Some("No"))),
        (decide(32, Verdict::Confirmed), decide(32, Verdict::Open)),
        (
            link(1, 31, 32, LinkKind::Causes),
            Op::RemoveLink { id: LinkId(1) },
        ),
    ] {
        let mut campaign = suggested();
        let suggestion = propose(1, campaign.board.seq(), vec![hers]);
        campaign.try_do(&person(ANA), vec![suggestion]).unwrap();
        campaign.accept(&agent(ANA), &[1]).unwrap();
        assert_eq!(by_ai(&campaign, again), Err(OpError::EnteredByAPerson));
    }
}

#[test]
fn ai_removes_nothing_a_person_checked_or_published() {
    let merge = Op::MergeProblems {
        from: ProblemId(1),
        into: ProblemId(2),
    };
    let arrow = link(1, 10, 11, LinkKind::Recurs);
    let mut linked = suggested();
    by_ai_for_good(&mut linked, arrow);
    let on = |id| vec![verify(id), publish(id)];
    for (checked, remove) in [
        (vec![verify(node(10))], Op::RemoveNode { id: NodeId(10) }),
        (on(node(10)), Op::RemoveNode { id: NodeId(10) }),
        (vec![verify(ItemId::Problem(ProblemId(1)))], merge),
        (
            [on(node(10)), on(node(11)), on(ItemId::Link(LinkId(1)))].concat(),
            Op::RemoveLink { id: LinkId(1) },
        ),
    ] {
        by_ai(&linked, remove.clone()).unwrap();
        let mut campaign = linked.clone();
        campaign.try_do(&person(ANA), checked).unwrap();
        let refused = Err(OpError::EnteredByAPerson);
        assert_eq!(by_ai(&campaign, remove.clone()), refused, "{remove:?}");
    }
}

/// An edit would undo the check, and then the card could be removed.
#[test]
fn ai_changes_nothing_a_person_checked() {
    let rename = Op::RenameProblem {
        id: ProblemId(1),
        name: "New".to_owned(),
    };
    let problem = ItemId::Problem(ProblemId(1));
    for (item, op) in [
        (node(10), edit(Some("New"), None, 10)),
        (node(20), edit(None, Some("New"), 20)),
        (problem, rename),
    ] {
        let mut campaign = suggested();
        by_ai(&campaign, op.clone()).unwrap();
        for step in [verify(item), publish(item)] {
            campaign.try_do(&person(ANA), vec![step]).unwrap();
            let refused = Err(OpError::EnteredByAPerson);
            assert_eq!(by_ai(&campaign, op.clone()), refused, "{op:?}");
        }
        // Hiding it doesn't undo the check either.
        let hide = Op::SetLevel {
            item,
            level: Level::Internal,
        };
        campaign.try_do(&agent(ANA), vec![hide]).unwrap();
        assert_eq!(by_ai(&campaign, op), Err(OpError::EnteredByAPerson));
    }
    // New measurements still arrive, and have to be checked again.
    let mut campaign = suggested();
    campaign
        .try_do(&person(ANA), vec![verify(node(10))])
        .unwrap();
    let measured = vec![findings(Some("p95"), None)];
    campaign.try_do(&algorithm(None), measured).unwrap();
    assert_eq!(campaign.board.nodes()[&NodeId(10)].verified, None);
}

/// Confirming, reopening or removing a card with time left out changes numbers a client reads.
#[test]
fn ai_never_changes_which_results_count() {
    let left_out = Op::SetLeftOut {
        id: NodeId(32),
        left_out: Some(LeftOut {
            run: RunId(1),
            window: window(1, 2),
        }),
    };
    // An AI's window, so that nothing on the card is a person's.
    let mut campaign = suggested();
    let suggestion = propose(1, campaign.board.seq(), vec![left_out]);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    campaign.accept(&person(ANA), &[1]).unwrap();
    let confirm = decide(32, Verdict::Confirmed);
    assert_eq!(by_ai(&campaign, confirm.clone()), Err(OpError::NotAllowed));
    by_ai(&campaign, edit(Some("New"), None, 32)).unwrap();

    campaign.try_do(&person(ANA), vec![confirm]).unwrap();
    by_ai(&campaign, edit(Some("New"), None, 32)).unwrap();
    for op in [decide(32, Verdict::Open), Op::RemoveNode { id: NodeId(32) }] {
        assert_eq!(by_ai(&campaign, op), Err(OpError::NotAllowed));
    }
}

/// A private card leaves nothing out, so hiding one would change the numbers too.
#[test]
fn ai_never_makes_time_left_out_private() {
    let left_out = Op::SetLeftOut {
        id: NodeId(32),
        left_out: Some(LeftOut {
            run: RunId(1),
            window: window(1, 2),
        }),
    };
    let hide = |campaign: &mut Campaign, by: &Actor| {
        let hide = Op::SetLevel {
            item: node(32),
            level: Level::Private,
        };
        campaign.try_do(by, vec![hide])
    };
    let mut campaign = suggested();
    campaign.try_do(&person(ANA), vec![left_out]).unwrap();
    hide(&mut campaign.clone(), &agent(ANA)).unwrap();

    let confirm = decide(32, Verdict::Confirmed);
    campaign.try_do(&person(ANA), vec![confirm]).unwrap();
    let counts = BTreeMap::from([(RunId(1), BTreeSet::from([window(1, 2)]))]);
    assert_eq!(campaign.board.left_out(), counts);
    let by_ai = hide(&mut campaign, &agent(ANA));
    assert_eq!(by_ai, Err(OpError::NotAllowed));
    hide(&mut campaign, &person(ANA)).unwrap();
    assert_eq!(campaign.board.left_out(), BTreeMap::new());
}

#[test]
fn an_algorithm_has_its_own_mark() {
    let mut campaign = suggested();
    let detection = algorithm(None);
    campaign.try_do(&detection, vec![add_problem(3)]).unwrap();
    let name = "detection".to_owned();
    let by = &campaign.board.problems()[&ProblemId(3)].name.by;
    assert_eq!(*by, Filled::Algorithm { name });
}

/// Every field she filled in when she added the card, and nothing the caller claims about marks.
#[test]
fn a_new_card_is_all_hers() {
    let new = |id, kind| {
        let mut op = add(id, kind);
        if let Op::AddNode { content, .. } = &mut op {
            content.body = "Hers".to_owned();
        }
        op
    };
    let added = vec![
        new(110, symptom(1)),
        new(120, evidence()),
        new(130, hypothesis()),
        new(140, root_cause()),
        new(150, recommendation()),
        new(160, a_change()),
        new(170, question()),
        new(180, NodeKind::Note),
    ];
    let mut campaign = suggested();
    campaign.try_do(&person(ANA), added.clone()).unwrap();
    let refused = Err(OpError::EnteredByAPerson);
    for id in [110, 120, 130, 140, 150, 160, 170, 180] {
        for op in [edit(Some("Its"), None, id), edit(None, Some("Its"), id)] {
            assert_eq!(by_ai(&campaign, op.clone()), refused, "{op:?}");
        }
    }
    let role = |id, role| Op::SetRole {
        id: NodeId(id),
        role,
    };
    let runs_of = |id| Op::SetRuns {
        id: NodeId(id),
        runs: runs(&[2]),
    };
    for op in [
        role(130, CardRole::RootCause),
        role(140, CardRole::Hypothesis),
        runs_of(130),
        runs_of(140),
        Op::SetEvidence {
            id: NodeId(120),
            run: None,
            content: EvidenceContent::File { file: FileId(9) },
            strokes: Vec::new(),
        },
    ] {
        assert_eq!(by_ai(&campaign, op.clone()), refused, "{op:?}");
    }
    // Its answer is still missing, and nobody decided yet.
    by_ai(&campaign, decide(130, Verdict::Confirmed)).unwrap();
    let done = Op::SetRecommendation {
        id: NodeId(150),
        status: FixStatus::Done,
        effort: String::new(),
        values: Vec::new(),
    };
    by_ai(&campaign, done).unwrap();

    // The same cards, suggested by an AI that says a person wrote them.
    let claimed = added.into_iter().map(|mut op| {
        if let Op::AddNode { content, .. } = &mut op {
            content.by_person = [Field::Title, Field::Body].into();
            if let NodeKind::Evidence { body_by, .. } = &mut content.kind {
                *body_by = Filled::Person;
            }
        }
        op
    });
    let mut campaign = suggested();
    let suggestion = propose(1, campaign.board.seq(), claimed.collect());
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    campaign.accept(&person(ANA), &[1]).unwrap();
    for id in [110, 120, 130, 140, 150, 160, 170, 180] {
        by_ai(&campaign, edit(Some("Its"), Some("Its"), id)).unwrap();
        by_ai(&campaign, Op::RemoveNode { id: NodeId(id) }).unwrap();
    }
}

/// Accepting a decision or an answer makes it a person's.
#[test]
fn what_a_person_accepted_is_decided() {
    for (op, back) in [
        (decide(32, Verdict::Confirmed), decide(32, Verdict::Open)),
        (cause(true), cause(false)),
        (answer(Some("Yes")), answer(None)),
    ] {
        let mut campaign = suggested();
        let remove = Op::RemoveNode { id: card_of(&op) };
        let suggestion = propose(1, campaign.board.seq(), vec![op.clone()]);
        campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
        let mut by_an_ai = campaign.clone();
        by_an_ai.accept(&agent(ANA), &[1]).unwrap();
        campaign.accept(&person(ANA), &[1]).unwrap();
        for op in [back, remove] {
            assert_eq!(by_ai(&campaign, op.clone()), Err(OpError::EnteredByAPerson));
            by_ai(&by_an_ai, op).unwrap();
        }
    }
}

/// An AI's text that repeats another AI's is still an AI's, and its time says where it is from.
#[test]
fn the_same_value_twice_from_an_ai_is_not_a_persons() {
    let mut campaign = suggested();
    let at = |source| set_time(source);
    for op in [
        edit(None, Some("Its"), 20),
        edit(None, Some("Its"), 20),
        at(TimeSource::Data),
        at(TimeSource::Ai),
    ] {
        by_ai_for_good(&mut campaign, op);
    }
    let content = &campaign.board.nodes()[&NodeId(20)].content;
    let NodeKind::Evidence { time, body_by, .. } = &content.kind else {
        unreachable!()
    };
    let agent = "claude".to_owned();
    assert_eq!(*body_by, Filled::Ai { agent });
    assert_eq!(time.unwrap().source, TimeSource::Ai);
    // The sentence has its own mark, so it isn't listed too.
    campaign
        .try_do(&person(ANA), vec![edit(None, Some("Hers"), 20)])
        .unwrap();
    let content = &campaign.board.nodes()[&NodeId(20)].content;
    assert!(!content.by_person.contains(&Field::Body));
    // A person may also say that the time comes from the data.
    let ops = vec![at(TimeSource::Human), at(TimeSource::Data)];
    campaign.try_do(&person(ANA), ops).unwrap();
    let NodeKind::Evidence { time, .. } = campaign.board.nodes()[&NodeId(20)].content.kind else {
        unreachable!()
    };
    assert_eq!(time.unwrap().source, TimeSource::Data);
}

/// An AI may hide what a person published, and then still not remove it.
#[test]
fn ai_hides_but_never_removes_what_a_person_published() {
    let arrow = ItemId::Link(LinkId(1));
    let problem = ItemId::Problem(ProblemId(1));
    let mut published = suggested();
    by_ai_for_good(&mut published, link(1, 10, 11, LinkKind::Recurs));
    let removals = [
        (arrow, Op::RemoveLink { id: LinkId(1) }),
        (node(10), Op::RemoveNode { id: NodeId(10) }),
        (
            problem,
            Op::MergeProblems {
                from: ProblemId(1),
                into: ProblemId(2),
            },
        ),
    ];
    for (_, remove) in &removals {
        by_ai(&published, remove.clone()).unwrap();
    }
    for item in [problem, node(10), node(11), arrow] {
        let ops = vec![verify(item), publish(item)];
        published.try_do(&person(ANA), ops).unwrap();
    }
    let refused = Err(OpError::EnteredByAPerson);
    for (item, remove) in removals {
        let mut campaign = published.clone();
        assert_eq!(by_ai(&campaign, remove.clone()), refused, "{remove:?}");
        for actor in [agent(ANA), person(ANA)] {
            let mut campaign = campaign.clone();
            let hide = level(item, Level::Internal);
            campaign.try_do(&actor, vec![hide]).unwrap();
            assert_eq!(by_ai(&campaign, remove.clone()), refused, "{remove:?}");
        }
        // In one suggestion.
        let ops = vec![level(item, Level::Internal), remove.clone()];
        let both = propose(1, campaign.board.seq(), ops);
        campaign.try_do(&agent(ANA), vec![both]).unwrap();
        assert_eq!(campaign.clone().accept(&agent(ANA), &[1]), refused);
        campaign.accept(&person(ANA), &[1]).unwrap();
    }
}

/// Accepting a link is its check, and that isn't lost when an AI changes its content.
#[test]
fn ai_removes_no_link_a_person_accepted_or_checked() {
    let id = LinkId(1);
    let arrow = link(1, 20, 30, LinkKind::About);
    let side = Op::SetSide {
        id,
        side: Side::For,
    };
    let reason = Op::EditLink {
        id,
        rationale: "Same minute".to_owned(),
    };
    let remove = Op::RemoveLink { id };
    // The link would go with its card.
    let with_its_card = Op::RemoveNode { id: NodeId(20) };

    let mut accepted_by_her = suggested();
    let suggestion = propose(1, accepted_by_her.board.seq(), vec![arrow.clone()]);
    accepted_by_her
        .try_do(&agent(ANA), vec![suggestion])
        .unwrap();
    accepted_by_her.accept(&person(ANA), &[1]).unwrap();
    let mut checked = suggested();
    by_ai_for_good(&mut checked, arrow);
    for op in [&remove, &with_its_card] {
        by_ai(&checked, op.clone()).unwrap();
    }
    let check = vec![verify(ItemId::Link(id))];
    checked.try_do(&person(ANA), check).unwrap();

    for mut campaign in [accepted_by_her, checked] {
        campaign.try_do(&agent(ANA), vec![side.clone()]).unwrap();
        by_ai_for_good(&mut campaign, reason.clone());
        assert_eq!(campaign.board.links()[&id].verified, None);
        for op in [&remove, &with_its_card] {
            let refused = Err(OpError::EnteredByAPerson);
            assert_eq!(by_ai(&campaign, op.clone()), refused, "{op:?}");
        }
    }
}

/// Whatever happens to it later.
#[test]
fn what_was_checked_once_is_never_an_ais_to_remove() {
    let card = Op::RemoveNode { id: NodeId(10) };
    let merge = Op::MergeProblems {
        from: ProblemId(1),
        into: ProblemId(2),
    };
    let problem = ItemId::Problem(ProblemId(1));
    let rename = Op::RenameProblem {
        id: ProblemId(1),
        name: "New".to_owned(),
    };
    let title = edit(Some("New"), None, 10);
    for (item, change, remove) in [(node(10), title, card), (problem, rename, merge)] {
        let mut checked = suggested();
        // An AI's own card or problem, until a person checks it.
        by_ai_for_good(&mut checked, change.clone());
        by_ai(&checked, remove.clone()).unwrap();
        let check = checked.try_do(&person(ANA), vec![verify(item)]).unwrap();

        let mut undone = checked.clone();
        undone.undo(ANA, check).unwrap();
        let mut hidden = checked.clone();
        hidden.try_do(&person(ANA), vec![publish(item)]).unwrap();
        for campaign in [&mut checked, &mut hidden] {
            // A person accepts an AI's text, which clears the check.
            let suggestion = propose(1, campaign.board.seq(), vec![change.clone()]);
            campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
            campaign.accept(&person(ANA), &[1]).unwrap();
        }
        let hide = vec![level(item, Level::Internal)];
        hidden.try_do(&agent(ANA), hide).unwrap();
        for campaign in [undone, checked, hidden] {
            assert_eq!(campaign.replayed(), campaign.board);
            let refused = Err(OpError::EnteredByAPerson);
            assert_eq!(by_ai(&campaign, remove.clone()), refused, "{remove:?}");
            accepted(&campaign, &agent(ANA), &person(ANA), remove.clone()).unwrap();
        }
    }

    // New measurements clear the check too.
    let mut campaign = suggested();
    campaign
        .try_do(&person(ANA), vec![verify(node(10))])
        .unwrap();
    let measured = vec![findings(Some("p95"), None)];
    campaign.try_do(&algorithm(None), measured).unwrap();
    assert_eq!(campaign.board.nodes()[&NodeId(10)].verified, None);
    let remove = Op::RemoveNode { id: NodeId(10) };
    assert_eq!(by_ai(&campaign, remove), Err(OpError::EnteredByAPerson));
}
