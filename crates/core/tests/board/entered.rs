//! An AI never replaces what a person wrote or filled in, not even with the `approve` permission.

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
    });
    let consequence = |failed_samples| Consequence {
        element: ElementId(1),
        failed_samples,
        via: Vec::new(),
    };
    Op::SetFindings {
        id: NodeId(10),
        measured,
        consequences: failed.map(consequence).into_iter().collect(),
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
            set_time(TimeSource::Data),
            edit(title, None, 20),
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
    campaign.accept(&person(ANA), &[1]).unwrap();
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
