//! Who may do what, for every op, with and without a proposal.

use redthread_core::*;

use crate::help::*;
use crate::rules::{full, suggested};

/// What each kind of actor may do with an op, at the best moment for it.
struct Row {
    agent: bool,
    algorithm: bool,
    /// In a proposal, accepted by a person or by an AI with the `approve` permission.
    proposed: bool,
    agent_accepts: bool,
}

/// A person may do all of it, except `restore`, which only undo makes, and `withdraw_proposal`: they
/// say no. A new op needs a row here.
fn row(op: &Op) -> Row {
    let row = |agent, algorithm, proposed, agent_accepts| Row {
        agent,
        algorithm,
        proposed,
        agent_accepts,
    };
    let only_proposed = row(false, false, true, true);
    match op {
        Op::AddProblem { .. } => row(false, true, true, true),
        // As a symptom. The other kinds have their own test.
        Op::AddNode { .. } => row(false, true, true, true),
        Op::SetFindings { .. } => row(false, true, true, true),
        // Evidence that has no sentence, side or time yet.
        Op::EditNode { .. } | Op::SetSide { .. } | Op::SetTime { .. } => {
            row(true, false, true, true)
        }
        // To less visible.
        Op::SetLevel { .. } => row(true, false, true, true),
        // One that no person has edited.
        Op::WriteParagraph { .. } => row(true, true, true, true),
        Op::RemoveParagraph { .. } => only_proposed,
        // It changes numbers a client reads, so a person decides.
        Op::SetLeftOut { .. } => row(false, false, true, false),
        Op::Publish { .. } => row(false, false, true, false),
        Op::Verify { .. } => row(false, false, false, false),
        Op::Propose { .. } => row(true, true, false, false),
        // A no. The `approve` permission is checked with the MCP tools.
        Op::DecideProposal { .. } => row(true, false, false, false),
        // An algorithm its own. Only the person who said no says why.
        Op::WithdrawProposal { .. } => row(false, true, false, false),
        Op::ExplainNo { .. } => row(false, false, false, false),
        Op::Restore { .. } => row(false, false, false, false),
        Op::RenameProblem { .. }
        | Op::PlaceProblem { .. }
        | Op::MergeProblems { .. }
        | Op::MoveNode { .. }
        | Op::RemoveNode { .. }
        | Op::SetHypothesis { .. }
        | Op::SetCause { .. }
        | Op::SetRole { .. }
        | Op::SetRuns { .. }
        | Op::SetWouldSettle { .. }
        | Op::SetEvidence { .. }
        | Op::SetRecommendation { .. }
        | Op::SetChange { .. }
        | Op::AnswerQuestion { .. }
        | Op::AddLink { .. }
        | Op::EditLink { .. }
        | Op::RemoveLink { .. } => only_proposed,
    }
}

/// Every op name, as `serde` lists them when it meets one it doesn't know.
pub fn all_names() -> Vec<String> {
    let error = serde_json::from_str::<Op>(r#"{"type":"?"}"#).unwrap_err();
    let error = error.to_string();
    let names: Vec<String> = error
        .split('`')
        .skip(3)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    assert!(names.contains(&"add_problem".to_owned()), "{error}");
    names
}

fn write_paragraph(id: u128) -> Op {
    Op::WriteParagraph {
        id: ParagraphId(id),
        base_seq: Seq(0),
        version: ReportVersion::Internal,
        section: Section::Summary,
        order: 0,
        text: "It was slow.".to_owned(),
        fixed: None,
        rests_on: [NodeId(10)].into(),
    }
}

/// A board where each of the ops below can be done.
fn ready() -> Campaign {
    let mut campaign = suggested();
    let arrow = vec![link(1, 20, 30, LinkKind::About)];
    let suggestion = propose(101, campaign.board.seq(), arrow);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    campaign.accept(&agent(ANA), &[101]).unwrap();
    let ops = vec![
        Op::Verify { item: node(80) },
        propose(1, campaign.board.seq(), vec![retitle(11, "New")]),
        propose(4, campaign.board.seq(), vec![retitle(11, "New")]),
        deny(4, None),
    ];
    campaign.try_do(&person(ANA), ops).unwrap();
    let suggestion = propose(3, campaign.board.seq(), vec![retitle(11, "New")]);
    campaign
        .try_do(&algorithm(Some(ANA)), vec![suggestion])
        .unwrap();
    campaign
        .try_do(&agent(ANA), vec![write_paragraph(1)])
        .unwrap();
    campaign
}

fn one_of_each() -> Vec<Op> {
    let id = NodeId;
    let problem = ProblemId;
    let home = Home {
        problem: problem(2),
        place: Some(Place { x: 1, y: 2 }),
    };
    vec![
        add_problem(3),
        Op::RenameProblem {
            id: problem(1),
            name: "Slow search".to_owned(),
        },
        Op::PlaceProblem {
            id: problem(1),
            place: home.place,
        },
        Op::MergeProblems {
            from: problem(1),
            into: problem(2),
        },
        add(99, symptom(1)),
        Op::EditNode {
            id: id(20),
            title: None,
            body: Some("The pool ran out".to_owned()),
        },
        Op::MoveNode { id: id(10), home },
        Op::RemoveNode { id: id(20) },
        Op::SetHypothesis {
            id: id(30),
            verdict: Verdict::Confirmed,
        },
        Op::SetCause {
            id: id(40),
            confirmed: true,
        },
        Op::SetRole {
            id: id(31),
            role: CardRole::RootCause,
        },
        Op::SetRuns {
            id: id(30),
            runs: runs(&[1, 2]),
        },
        Op::SetWouldSettle {
            id: id(30),
            text: "A longer run".to_owned(),
        },
        Op::SetLeftOut {
            id: id(30),
            left_out: Some(LeftOut {
                run: RunId(1),
                window: window(1, 2),
            }),
        },
        Op::SetTime {
            id: id(20),
            time: time(TimeSource::Ai),
        },
        Op::SetFindings {
            id: id(10),
            measured: None,
            consequences: Vec::new(),
            time: None,
            phases: None,
            affected: None,
        },
        Op::SetEvidence {
            id: id(20),
            run: Some(RunId(1)),
            content: EvidenceContent::File { file: FileId(2) },
            strokes: Vec::new(),
        },
        Op::SetRecommendation {
            id: id(50),
            status: FixStatus::Done,
            effort: "Half an hour".to_owned(),
            values: Vec::new(),
        },
        Op::SetChange {
            id: id(60),
            after: Some(RunId(1)),
            before: Some(RunId(2)),
            values: Vec::new(),
        },
        Op::AnswerQuestion {
            id: id(70),
            text: Some("Yes".to_owned()),
        },
        link(2, 21, 30, LinkKind::Supports),
        Op::EditLink {
            id: LinkId(1),
            rationale: "Same minute".to_owned(),
        },
        Op::SetSide {
            id: LinkId(1),
            side: Side::For,
        },
        Op::RemoveLink { id: LinkId(1) },
        Op::Verify { item: node(10) },
        Op::Publish { item: node(80) },
        Op::SetLevel {
            item: node(11),
            level: Level::Private,
        },
        propose(2, Seq(1), vec![retitle(11, "Newer")]),
        Op::DecideProposal {
            id: ProposalId(1),
            accepted: false,
            why: None,
            position: None,
        },
        Op::WithdrawProposal { id: ProposalId(3) },
        Op::ExplainNo {
            id: ProposalId(4),
            why: Some("It is fixed".to_owned()),
        },
        write_paragraph(1),
        Op::RemoveParagraph { id: ParagraphId(1) },
        Op::Restore { parts: Vec::new() },
    ]
}

/// Proposes it and accepts it.
fn through_a_proposal(author: &Actor, accepter: &Actor, op: &Op) -> Result<BatchId, OpError> {
    let mut campaign = ready();
    let proposal = Op::Propose {
        id: ProposalId(9),
        base_seq: campaign.board.seq(),
        ops: vec![op.clone()],
        reason: "Because".to_owned(),
        publish_case: Some(PublishCase {
            impact: "They see it".to_owned(),
            if_hidden: "They ask".to_owned(),
        }),
        confidence: None,
        rests_on: [].into(),
    };
    campaign.try_do(author, vec![proposal])?;
    campaign.accept(accepter, &[9])
}

#[test]
fn every_op_is_allowed_to_the_right_actors() {
    let ops = one_of_each();
    let names: Vec<_> = ops.iter().map(|op| op.name().to_owned()).collect();
    assert_eq!(names, all_names(), "every op needs a sample here, in order");
    let algorithm = algorithm(Some(ANA));
    for op in ops {
        let Row {
            agent: by_agent,
            algorithm: by_algorithm,
            proposed,
            agent_accepts,
        } = row(&op);
        let directly = |actor: &Actor| ready().try_do(actor, vec![op.clone()]);
        let name = op.name();
        let by_person = !matches!(op, Op::Restore { .. } | Op::WithdrawProposal { .. });
        assert_eq!(directly(&person(ANA)).is_ok(), by_person, "{name}");
        assert_eq!(directly(&agent(ANA)).is_ok(), by_agent, "{name}");
        assert_eq!(directly(&algorithm).is_ok(), by_algorithm, "{name}");
        for refused in [(by_agent, agent(ANA)), (by_algorithm, algorithm.clone())] {
            if let (false, actor) = refused {
                assert_eq!(directly(&actor), Err(OpError::NotAllowed), "{name}");
            }
        }
        for author in [person(ANA), agent(ANA), algorithm.clone()] {
            let accepted = |by: &Actor| through_a_proposal(&author, by, &op);
            // What a person entered is tested in `entered.rs`.
            assert_eq!(
                accepted(&person(ANA)).is_ok(),
                proposed,
                "{author:?} {name}"
            );
            assert_eq!(accepted(&agent(ANA)).is_ok(), agent_accepts, "{name}");
            assert!(accepted(&algorithm).is_err(), "{name}");
        }
    }
}

#[test]
fn ai_adds_only_notes_and_algorithms_only_symptoms_and_questions() {
    let kinds = [
        symptom(1),
        evidence(),
        hypothesis(),
        root_cause(),
        recommendation(),
        a_change(),
        question(),
        NodeKind::Note,
    ];
    for kind in kinds {
        let adds = |actor: &Actor| full().try_do(actor, vec![add(99, kind.clone())]);
        let is_note = matches!(kind, NodeKind::Note);
        let is_found = matches!(
            kind,
            NodeKind::Symptom { .. } | NodeKind::OpenQuestion { .. }
        );
        assert_eq!(adds(&agent(ANA)).is_ok(), is_note);
        for started_by in [Some(ANA), None] {
            assert_eq!(adds(&algorithm(started_by)).is_ok(), is_found);
        }
    }
}

#[test]
fn ai_fills_only_what_is_open() {
    let mut campaign = ready();
    let body = |text: &str| Op::EditNode {
        id: NodeId(20),
        title: None,
        body: Some(text.to_owned()),
    };
    let side = |side| Op::SetSide {
        id: LinkId(1),
        side,
    };
    let at = |source| Op::SetTime {
        id: NodeId(20),
        time: time(source),
    };
    let claude = agent(ANA);
    let ops = vec![body("a"), side(Side::For), at(TimeSource::Human)];
    campaign.try_do(&claude, ops).unwrap();
    let content = &campaign.board.nodes()[&NodeId(20)].content;
    let NodeKind::Evidence { time, body_by, .. } = &content.kind else {
        unreachable!()
    };
    let by_ai = Filled::Ai {
        agent: "claude".to_owned(),
    };
    assert_eq!(*body_by, by_ai);
    assert_eq!(time.unwrap().source, TimeSource::Ai);
    assert_eq!(campaign.board.links()[&LinkId(1)].content.side_by, by_ai);

    let title = Op::EditNode {
        id: NodeId(21),
        title: Some("New".to_owned()),
        body: Some("a".to_owned()),
    };
    let more_visible = Op::SetLevel {
        item: node(10),
        level: Level::Internal,
    };
    let again = [body("b"), side(Side::Against), at(TimeSource::Data)];
    for op in again.into_iter().chain([title, more_visible]) {
        let result = campaign.clone().try_do(&claude, vec![op]);
        assert_eq!(result, Err(OpError::NotAllowed));
    }

    // Saving the same sentence is how a person confirms it.
    campaign.try_do(&person(ANA), vec![body("a")]).unwrap();
    let content = &campaign.board.nodes()[&NodeId(20)].content;
    let NodeKind::Evidence { body_by, .. } = &content.kind else {
        unreachable!()
    };
    assert_eq!(*body_by, Filled::Person);
}

#[test]
fn ai_keeps_what_a_person_entered() {
    let mut campaign = ready();
    let set_time = |source| Op::SetTime {
        id: NodeId(20),
        time: time(source),
    };
    let ops = vec![set_time(TimeSource::Human), write_paragraph(1)];
    campaign.try_do(&person(ANA), ops).unwrap();
    for actor in [agent(ANA), algorithm(Some(ANA))] {
        let result = campaign.clone().try_do(&actor, vec![write_paragraph(1)]);
        assert_eq!(result, Err(OpError::EnteredByAPerson));
    }
    let base = campaign.board.seq();
    let other_time = Op::SetTime {
        id: NodeId(20),
        time: Some(ObservedTime {
            window: window(3, 4),
            source: TimeSource::Ai,
            whole_test: false,
        }),
    };
    let ops = vec![
        propose(5, base, vec![other_time]),
        propose(6, base, vec![write_paragraph(1)]),
        propose(7, base, vec![Op::RemoveParagraph { id: ParagraphId(1) }]),
    ];
    campaign.try_do(&agent(ANA), ops).unwrap();
    for id in [5, 6, 7] {
        let result = campaign.clone().accept(&agent(ANA), &[id]);
        assert_eq!(result, Err(OpError::EnteredByAPerson));
        campaign.clone().accept(&person(ANA), &[id]).unwrap();
    }
}

#[test]
fn nothing_private_without_an_owner() {
    let campaign = full();
    let mut private = add(99, symptom(1));
    if let Op::AddNode { level, .. } = &mut private {
        *level = Some(Level::Private);
    }
    let result = campaign.clone().try_do(&algorithm(None), vec![private]);
    assert_eq!(result, Err(OpError::PrivateWithoutOwner));
}

#[test]
fn ai_makes_things_less_visible() {
    let mut campaign = full();
    let publish = vec![
        Op::Verify { item: node(10) },
        Op::Publish { item: node(10) },
    ];
    campaign.try_do(&person(ANA), publish).unwrap();
    for level in [Level::Internal, Level::Private] {
        let hide = Op::SetLevel {
            item: node(10),
            level,
        };
        campaign.try_do(&agent(ANA), vec![hide.clone()]).unwrap();
        let again = campaign.try_do(&agent(ANA), vec![hide]);
        assert_eq!(again, Err(OpError::NotAllowed));
    }
}

/// A note from nobody can't be private, so it starts internal.
#[test]
fn an_algorithm_alone_can_suggest_a_note() {
    let mut campaign = full();
    let mut note = add(99, NodeKind::Note);
    if let Op::AddNode { level, .. } = &mut note {
        *level = None;
    }
    let suggestion = propose(1, Seq(1), vec![note]);
    campaign.try_do(&algorithm(None), vec![suggestion]).unwrap();
    campaign.accept(&person(BEN), &[1]).unwrap();
    let note = &campaign.board.nodes()[&NodeId(99)];
    assert_eq!(note.visibility, Visibility::Internal);
}

#[test]
fn ai_accepts_no_card_with_time_left_out() {
    let mut campaign = full();
    let card = NodeKind::Hypothesis {
        runs: runs(&[1]),
        status: HypothesisStatus::Open,
        would_settle: String::new(),
        left_out: Some(LeftOut {
            run: RunId(1),
            window: window(1, 2),
        }),
    };
    let suggestion = propose(1, Seq(1), vec![add(99, card)]);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    let by_ai = campaign.accept(&agent(ANA), &[1]);
    assert_eq!(by_ai, Err(OpError::NotAllowed));
    campaign.accept(&person(ANA), &[1]).unwrap();
}

#[test]
fn an_algorithm_links_only_to_a_question_of_its_own() {
    let mut campaign = full();
    let detection = algorithm(None);
    let ops = vec![add(99, question()), link(1, 10, 99, LinkKind::Needs)];
    campaign.try_do(&detection, ops).unwrap();
    let another = Actor::Algorithm {
        name: "another".to_owned(),
        version: "1".to_owned(),
        started_by: None,
    };
    for (actor, op) in [
        // Ana's question.
        (&detection, link(2, 10, 70, LinkKind::Needs)),
        (&another, link(2, 30, 99, LinkKind::Needs)),
        (&detection, link(2, 20, 99, LinkKind::Answers)),
        (&agent(ANA), link(2, 30, 99, LinkKind::Needs)),
    ] {
        let result = campaign.clone().try_do(actor, vec![op]);
        assert_eq!(result, Err(OpError::NotAllowed));
    }
}

#[test]
fn an_algorithm_takes_back_its_own_and_what_it_asked_an_ai_for() {
    let mut campaign = full();
    let base = campaign.board.seq();
    let suggest = |id| propose(id, base, vec![retitle(10, "a")]);
    let another = Actor::Algorithm {
        name: "another".to_owned(),
        version: "1".to_owned(),
        started_by: Some(ANA),
    };
    let authors = [
        algorithm(Some(BEN)),
        agent(ANA),
        agent(BEN),
        another,
        person(ANA),
    ];
    for (id, author) in (1..).zip(&authors) {
        campaign.try_do(author, vec![suggest(id)]).unwrap();
    }
    let take_back = |id| Op::WithdrawProposal { id: ProposalId(id) };
    let ana = algorithm(Some(ANA));
    let may = [1, 2, 3, 4, 5].map(|id| campaign.clone().try_do(&ana, vec![take_back(id)]).is_ok());
    assert_eq!(may, [true, true, false, false, false]);

    let batch = campaign.try_do(&ana, vec![take_back(1)]).unwrap();
    let taken = &campaign.board.proposals()[&ProposalId(1)];
    assert_eq!(taken.status, ProposalStatus::Withdrawn);
    let decided = taken.decided.as_ref().unwrap();
    assert_eq!((&decided.by, decided.seq), (&ana, campaign.board.seq()));
    let again = campaign.try_do(&ana, vec![take_back(1)]);
    assert_eq!(again, Err(OpError::AlreadyDecidedProposal));
    let accepted = campaign.accept(&person(ANA), &[1]);
    assert_eq!(accepted, Err(OpError::AlreadyDecidedProposal));
    // It goes with the batch it was part of.
    campaign.undo(ANA, batch).unwrap();
    let waits = &campaign.board.proposals()[&ProposalId(1)];
    assert_eq!(
        (waits.status, &waits.decided),
        (ProposalStatus::Pending, &None)
    );
}

#[test]
fn an_agent_names_its_model_or_nothing() {
    let named = |model: &str| Actor::Agent {
        name: "claude".to_owned(),
        model: Some(model.to_owned()),
        on_behalf_of: ANA,
    };
    let mut campaign = full();
    let note = || vec![add(99, NodeKind::Note)];
    assert_eq!(
        campaign.try_do(&named(" "), note()),
        Err(OpError::EmptyText)
    );
    let long = "a".repeat(TITLE_CHARS + 1);
    assert_eq!(
        campaign.try_do(&named(&long), note()),
        Err(OpError::TextTooLong)
    );
    campaign.try_do(&named("big-3"), note()).unwrap();
    assert_eq!(campaign.board.nodes()[&NodeId(99)].added.by, named("big-3"));
}

#[test]
fn an_algorithm_adds_lines_of_a_file_to_a_symptom_of_its_own() {
    let mut campaign = full();
    let detection = algorithm(None);
    let mut lines = evidence();
    if let NodeKind::Evidence { content, .. } = &mut lines {
        *content = EvidenceContent::Drawing {
            kind: DrawingKind::Log,
            source: Source::File {
                file: FileId(1),
                lines: vec![Lines { first: 1, last: 20 }],
                columns: Vec::new(),
                window: None,
                highlight: Vec::new(),
            },
        };
    }
    let ops = vec![
        add(98, symptom(1)),
        add(99, lines.clone()),
        link(1, 99, 98, LinkKind::About),
    ];
    let refused = campaign.clone().try_do(&agent(ANA), ops.clone());
    assert_eq!(refused, Err(OpError::NotAllowed));
    campaign.try_do(&detection, ops).unwrap();

    // Ana's symptom, and a side that only a person can know.
    for op in [
        link(2, 99, 10, LinkKind::About),
        link(2, 99, 98, LinkKind::Supports),
    ] {
        let result = campaign.clone().try_do(&detection, vec![op]);
        assert_eq!(result, Err(OpError::NotAllowed));
    }
}
