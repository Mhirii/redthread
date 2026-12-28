//! One test per refusal, and what the rules let through.

use std::collections::BTreeSet;

use redthread_core::*;

use crate::help::*;

/// Two problems, one card of each kind and two pieces of evidence, all internal.
/// 10 and 11 symptoms of runs 1 and 2, 20 and 21 evidence, 30 to 32 hypotheses, 40 root cause,
/// 50 recommendation, 60 change, 70 question, 80 note.
pub fn full() -> Campaign {
    let mut campaign = Campaign::default();
    campaign.try_do(&person(ANA), items()).unwrap();
    campaign
}

/// The same board, suggested by an AI and accepted by Ana. She entered nothing on it herself.
pub fn suggested() -> Campaign {
    let mut campaign = Campaign::default();
    let suggestion = propose(100, Seq(0), items());
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    campaign.accept(&person(ANA), &[100]).unwrap();
    campaign
}

fn items() -> Vec<Op> {
    vec![
        add_problem(1),
        add_problem(2),
        add(10, symptom(1)),
        add(11, symptom(2)),
        add(20, evidence()),
        add(21, evidence()),
        add(30, hypothesis()),
        add(31, hypothesis()),
        add(32, hypothesis()),
        add(40, root_cause()),
        add(50, recommendation()),
        add(60, a_change()),
        add(70, question()),
        add(80, NodeKind::Note),
    ]
}

fn done(campaign: &mut Campaign, ops: Vec<Op>) {
    campaign.try_do(&person(ANA), ops).unwrap();
}

/// Refused with this error, changing nothing.
fn refused(campaign: &Campaign, op: Op, error: OpError) {
    let mut copy = campaign.clone();
    let result = copy.try_do(&person(ANA), vec![retitle(10, "First"), op.clone()]);
    assert_eq!(result, Err(error), "{op:?}");
    assert_eq!(copy.board, campaign.board);
}

fn card(id: u128) -> NodeId {
    NodeId(id)
}

fn confirm(id: u128) -> Op {
    Op::SetHypothesis {
        id: card(id),
        verdict: Verdict::Confirmed,
    }
}

fn confirm_cause(id: u128) -> Op {
    Op::SetCause {
        id: card(id),
        confirmed: true,
    }
}

fn new_card(kind: NodeKind, title: &str, body: &str) -> Op {
    let Op::AddNode {
        id, home, level, ..
    } = add(99, kind.clone())
    else {
        unreachable!()
    };
    let content = NodeContent {
        title: title.to_owned(),
        body: body.to_owned(),
        kind,
        by_person: BTreeSet::new(),
    };
    Op::AddNode {
        id,
        home,
        level,
        content,
    }
}

fn paragraph(version: ReportVersion, section: Section, rests_on: &[u128]) -> Op {
    Op::WriteParagraph {
        id: ParagraphId(1),
        base_seq: Seq(0),
        version,
        section,
        order: 0,
        text: "It was slow.".to_owned(),
        fixed: None,
        rests_on: rests_on.iter().map(|id| card(*id)).collect(),
    }
}

fn left_out(run: u128) -> Option<LeftOut> {
    Some(LeftOut {
        run: RunId(run),
        window: window(1, 2),
    })
}

#[test]
fn a_missing_item_is_not_found() {
    let campaign = full();
    let missing = ProblemId(9);
    let home = Home {
        problem: missing,
        place: None,
    };
    let ops = [
        Op::RenameProblem {
            id: missing,
            name: "a".to_owned(),
        },
        Op::PlaceProblem {
            id: missing,
            place: None,
        },
        Op::MergeProblems {
            from: missing,
            into: ProblemId(1),
        },
        Op::MergeProblems {
            from: ProblemId(1),
            into: missing,
        },
        Op::MoveNode { id: card(10), home },
        Op::RemoveParagraph { id: ParagraphId(9) },
        Op::RemoveLink { id: LinkId(9) },
        Op::DecideProposal {
            id: ProposalId(9),
            accepted: false,
            why: None,
            position: None,
        },
        verify(node(9)),
        publish(node(9)),
        level(node(9), Level::Internal),
        link(1, 9, 30, LinkKind::Supports),
        paragraph(ReportVersion::Internal, Section::Summary, &[9]),
    ];
    for op in ops {
        refused(&campaign, op, OpError::NotFound);
    }
}

/// Every op on a card or link gives someone else the same answer as when it doesn't exist.
#[test]
fn a_private_item_looks_missing_to_others() {
    let mut campaign = full();
    let mut link_op = link(1, 20, 30, LinkKind::Supports);
    if let Op::AddLink { level, .. } = &mut link_op {
        *level = Level::Private;
    }
    let mut ops = vec![link_op];
    let cards = [10, 21, 31, 40, 50, 60, 70, 80];
    ops.extend(cards.map(|id| level(node(id), Level::Private)));
    done(&mut campaign, ops);

    let on_items = |c: u128, l: u128| {
        let id = card(c);
        let link_id = LinkId(l);
        let home = Home {
            problem: ProblemId(2),
            place: None,
        };
        vec![
            retitle(c, "New"),
            Op::MoveNode { id, home },
            Op::RemoveNode { id },
            Op::SetHypothesis {
                id,
                verdict: Verdict::Open,
            },
            confirm_cause(c),
            Op::SetRole {
                id,
                role: CardRole::RootCause,
            },
            Op::SetRuns {
                id,
                runs: runs(&[1]),
            },
            Op::SetWouldSettle {
                id,
                text: String::new(),
            },
            Op::SetLeftOut { id, left_out: None },
            Op::SetTime { id, time: None },
            Op::SetFindings {
                id,
                measured: None,
                consequences: Vec::new(),
                time: None,
                phases: None,
                affected: None,
            },
            Op::SetEvidence {
                id,
                run: None,
                content: EvidenceContent::File { file: FileId(1) },
                strokes: Vec::new(),
            },
            Op::SetRecommendation {
                id,
                status: FixStatus::Done,
                effort: String::new(),
                values: Vec::new(),
            },
            Op::SetChange {
                id,
                after: None,
                before: None,
                values: Vec::new(),
            },
            Op::AnswerQuestion { id, text: None },
            link(5, 20, c, LinkKind::Supports),
            link(5, c, 30, LinkKind::Supports),
            verify(ItemId::Node(id)),
            publish(ItemId::Node(id)),
            level(ItemId::Node(id), Level::Internal),
            level(ItemId::Node(id), Level::Private),
            paragraph(ReportVersion::Internal, Section::Summary, &[c]),
            paragraph(ReportVersion::Internal, Section::Finding { cause: id }, &[]),
            Op::EditLink {
                id: link_id,
                rationale: String::new(),
            },
            Op::SetSide {
                id: link_id,
                side: Side::For,
            },
            Op::RemoveLink { id: link_id },
            verify(ItemId::Link(link_id)),
            publish(ItemId::Link(link_id)),
            level(ItemId::Link(link_id), Level::Internal),
        ]
    };
    for actor in [
        person(BEN),
        agent(BEN),
        algorithm(Some(BEN)),
        algorithm(None),
    ] {
        for id in cards {
            let hidden = on_items(id, 1).into_iter();
            for (hidden, missing) in hidden.zip(on_items(999, 999)) {
                let answer = |op: &Op| campaign.clone().try_do(&actor, vec![op.clone()]);
                assert!(answer(&hidden).is_err(), "{hidden:?}");
                assert_eq!(answer(&hidden), answer(&missing), "{actor:?} {hidden:?}");
                let answer = |op: Op| {
                    let ops = vec![propose(1, Seq(1), vec![op])];
                    campaign.clone().try_do(&actor, ops)
                };
                assert_eq!(answer(hidden), answer(missing));
            }
        }
    }
}

#[test]
fn an_id_is_used_once() {
    let mut campaign = full();
    done(&mut campaign, vec![link(1, 20, 30, LinkKind::Supports)]);
    let waiting = propose(1, Seq(1), vec![retitle(10, "New")]);
    done(&mut campaign, vec![waiting.clone()]);
    for op in [
        add_problem(1),
        add(10, NodeKind::Note),
        link(1, 21, 30, LinkKind::Supports),
        waiting,
    ] {
        refused(&campaign, op, OpError::IdInUse);
    }
}

#[test]
fn a_change_must_fit_the_kind_of_item() {
    let mut campaign = full();
    done(&mut campaign, vec![link(1, 30, 10, LinkKind::Causes)]);
    // Every kind but the right one.
    let cards = [10, 20, 30, 40, 50, 60, 70, 80];
    let wrong = |right: &[u128], op: &dyn Fn(NodeId) -> Op| {
        for id in cards.into_iter().filter(|id| !right.contains(id)) {
            refused(&campaign, op(card(id)), OpError::WrongKind);
        }
        for id in right {
            let mut copy = campaign.clone();
            copy.try_do(&person(ANA), vec![op(card(*id))]).unwrap();
        }
    };
    wrong(&[30], &|id| Op::SetHypothesis {
        id,
        verdict: Verdict::Confirmed,
    });
    wrong(&[40], &|id| Op::SetCause {
        id,
        confirmed: true,
    });
    wrong(&[40], &|id| Op::SetRole {
        id,
        role: CardRole::Hypothesis,
    });
    wrong(&[30], &|id| Op::SetRole {
        id,
        role: CardRole::RootCause,
    });
    wrong(&[30, 40], &|id| Op::SetRuns {
        id,
        runs: runs(&[1, 2]),
    });
    wrong(&[30], &|id| Op::SetWouldSettle {
        id,
        text: "A longer run".to_owned(),
    });
    wrong(&[30, 40], &|id| Op::SetLeftOut {
        id,
        left_out: left_out(1),
    });
    wrong(&[10, 20], &|id| Op::SetTime {
        id,
        time: time(TimeSource::Human),
    });
    wrong(&[10], &|id| Op::SetFindings {
        id,
        measured: None,
        consequences: Vec::new(),
        time: None,
        phases: None,
        affected: None,
    });
    wrong(&[20], &|id| Op::SetEvidence {
        id,
        run: None,
        content: EvidenceContent::File { file: FileId(2) },
        strokes: Vec::new(),
    });
    wrong(&[50], &|id| Op::SetRecommendation {
        id,
        status: FixStatus::Worked,
        effort: "Half an hour".to_owned(),
        values: Vec::new(),
    });
    wrong(&[60], &|id| Op::SetChange {
        id,
        after: None,
        before: None,
        values: Vec::new(),
    });
    wrong(&[70], &|id| Op::AnswerQuestion {
        id,
        text: Some("Yes".to_owned()),
    });
    let side = Op::SetSide {
        id: LinkId(1),
        side: Side::For,
    };
    refused(&campaign, side, OpError::WrongKind);
}

#[test]
fn every_card_is_in_a_problem_and_evidence_in_none() {
    let campaign = full();
    let home = Home {
        problem: ProblemId(1),
        place: None,
    };
    let with_home = |kind: NodeKind, home: Option<Home>| Op::AddNode {
        id: card(99),
        home,
        level: None,
        content: content(kind),
    };
    refused(
        &campaign,
        with_home(evidence(), Some(home)),
        OpError::WrongHome,
    );
    refused(&campaign, with_home(symptom(1), None), OpError::WrongHome);
    let move_evidence = Op::MoveNode { id: card(20), home };
    refused(&campaign, move_evidence, OpError::WrongHome);
    let nowhere = Home {
        problem: ProblemId(9),
        place: None,
    };
    let lost = with_home(symptom(1), Some(nowhere));
    refused(&campaign, lost, OpError::NotFound);
}

#[test]
fn ideas_have_runs_and_leave_out_only_their_own() {
    let mut campaign = full();
    let on = |ids: &[u128]| Op::SetRuns {
        id: card(30),
        runs: runs(ids),
    };
    let leave = |run: u128| Op::SetLeftOut {
        id: card(30),
        left_out: left_out(run),
    };
    refused(&campaign, on(&[]), OpError::NoRun);
    refused(&campaign, leave(2), OpError::LeftOutOfAnotherRun);
    done(&mut campaign, vec![on(&[1, 2]), leave(2)]);
    refused(&campaign, on(&[1]), OpError::LeftOutOfAnotherRun);

    let NodeKind::RootCause { confirmed, .. } = root_cause() else {
        unreachable!()
    };
    let without = NodeKind::RootCause {
        runs: runs(&[]),
        confirmed: confirmed.clone(),
        left_out: None,
    };
    refused(&campaign, add(99, without), OpError::NoRun);
    let elsewhere = NodeKind::RootCause {
        runs: runs(&[1]),
        confirmed,
        left_out: left_out(2),
    };
    refused(&campaign, add(99, elsewhere), OpError::LeftOutOfAnotherRun);
}

#[test]
fn time_left_out_counts_only_while_confirmed() {
    let mut campaign = full();
    let counts = |campaign: &Campaign| campaign.board.nodes()[&card(30)].content.kind.left_out();
    let verdict = |verdict| Op::SetHypothesis {
        id: card(30),
        verdict,
    };
    let leave = Op::SetLeftOut {
        id: card(30),
        left_out: left_out(1),
    };
    done(&mut campaign, vec![leave]);
    assert_eq!(counts(&campaign), None);
    done(&mut campaign, vec![verdict(Verdict::Confirmed)]);
    assert_eq!(counts(&campaign), left_out(1));
    done(&mut campaign, vec![verdict(Verdict::Open)]);
    assert_eq!(counts(&campaign), None);
    let reason = "Seen elsewhere".to_owned();
    done(&mut campaign, vec![verdict(Verdict::RuledOut { reason })]);
    assert_eq!(counts(&campaign), None);
    done(&mut campaign, vec![verdict(Verdict::Confirmed)]);
    assert_eq!(counts(&campaign), left_out(1));
}

#[test]
fn a_new_card_starts_open() {
    let campaign = full();
    let by = Stamp {
        by: person(BEN),
        at: Timestamp::from_millis(1),
        seq: Seq(1),
    };
    let decided = [
        NodeKind::Hypothesis {
            runs: runs(&[1]),
            status: HypothesisStatus::Confirmed { by: by.clone() },
            would_settle: String::new(),
            left_out: None,
        },
        NodeKind::RootCause {
            runs: runs(&[1]),
            confirmed: Some(by.clone()),
            left_out: None,
        },
        NodeKind::OpenQuestion {
            impact: 1,
            answer: Some(Answer {
                text: "Yes".to_owned(),
                by,
            }),
            run: None,
            element: None,
        },
    ];
    for kind in decided {
        refused(&campaign, add(99, kind), OpError::AlreadyDecided);
    }
}

#[test]
fn texts_have_limits() {
    let mut campaign = full();
    done(&mut campaign, vec![link(1, 20, 30, LinkKind::Supports)]);
    let long = |most: usize| "é".repeat(most);
    let value = |text: String| {
        vec![BeforeAfter {
            what: text,
            before: String::new(),
            after: String::new(),
        }]
    };
    let measured = |metric: String| {
        let value = Amount::PerSecond { thousandths: 1 };
        Some(Measured {
            metric,
            value,
            limit: None,
            per_run: Vec::new(),
            without_consequences: None,
            normal: None,
        })
    };
    let failed = |name: String| Consequence {
        element: None,
        name,
        failed_samples: 1,
        skipped_samples: 0,
        via: Vec::new(),
    };
    let about = |consequences, affected| NodeKind::Symptom {
        run: RunId(1),
        time: None,
        measured: None,
        consequences,
        phases: Vec::new(),
        affected,
        codes: Vec::new(),
        cut_off: None,
    };
    let run = Some(RunId(1));
    let show = |content| Op::SetEvidence {
        id: card(20),
        run,
        content,
        strokes: Vec::new(),
    };
    let draw = |source| {
        show(EvidenceContent::Drawing {
            kind: DrawingKind::Curve,
            source,
        })
    };
    let ask = |reason: String, case: PublishCase| Op::Propose {
        id: ProposalId(1),
        base_seq: Seq(1),
        ops: vec![retitle(10, "New")],
        reason,
        publish_case: Some(case),
        confidence: None,
        rests_on: BTreeSet::new(),
    };
    let case = |impact: &str, if_hidden: &str| PublishCase {
        impact: impact.to_owned(),
        if_hidden: if_hidden.to_owned(),
    };
    type Make<'a> = Box<dyn Fn(String) -> Op + 'a>;
    let limited: Vec<(usize, Make<'_>)> = vec![
        (
            TITLE_CHARS,
            Box::new(|name| Op::AddProblem {
                id: ProblemId(9),
                name,
                place: None,
            }),
        ),
        (
            TITLE_CHARS,
            Box::new(|name| Op::RenameProblem {
                id: ProblemId(1),
                name,
            }),
        ),
        (TITLE_CHARS, Box::new(|text| retitle(10, &text))),
        (TITLE_CHARS, Box::new(|text| retitle(80, &text))),
        (
            TITLE_CHARS,
            Box::new(|text| new_card(symptom(1), &text, "")),
        ),
        (
            LONG_TEXT_CHARS,
            Box::new(|text| new_card(NodeKind::Note, "", &text)),
        ),
        (
            LONG_TEXT_CHARS,
            Box::new(|body| Op::EditNode {
                id: card(10),
                title: None,
                body: Some(body),
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|reason| Op::SetHypothesis {
                id: card(30),
                verdict: Verdict::RuledOut { reason },
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|text| Op::SetWouldSettle { id: card(30), text }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|would_settle| {
                add(
                    99,
                    NodeKind::Hypothesis {
                        runs: runs(&[1]),
                        status: HypothesisStatus::Open,
                        would_settle,
                        left_out: None,
                    },
                )
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|metric| Op::SetFindings {
                id: card(10),
                measured: measured(metric),
                consequences: Vec::new(),
                time: None,
                phases: None,
                affected: None,
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|name| Op::SetFindings {
                id: card(10),
                measured: None,
                consequences: vec![failed(name)],
                time: None,
                phases: None,
                affected: None,
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|name| Op::SetFindings {
                id: card(10),
                measured: None,
                consequences: Vec::new(),
                time: None,
                phases: None,
                affected: Some(vec![name]),
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|name| add(99, about(vec![failed(name)], Vec::new()))),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|name| add(99, about(Vec::new(), vec![name]))),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|effort| Op::SetRecommendation {
                id: card(50),
                status: FixStatus::Open,
                effort,
                values: Vec::new(),
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|text| Op::SetRecommendation {
                id: card(50),
                status: FixStatus::Open,
                effort: String::new(),
                values: value(text),
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|text| Op::SetChange {
                id: card(60),
                after: None,
                before: None,
                values: value(text),
            }),
        ),
        (
            LONG_TEXT_CHARS,
            Box::new(|text| Op::AnswerQuestion {
                id: card(70),
                text: Some(text),
            }),
        ),
        (
            LONG_TEXT_CHARS,
            Box::new(|text| show(EvidenceContent::Text { text })),
        ),
        (LONG_TEXT_CHARS, Box::new(|sql| draw(Source::Query { sql }))),
        (
            SHORT_TEXT_CHARS,
            Box::new(|column| {
                draw(Source::File {
                    file: FileId(1),
                    lines: Vec::new(),
                    columns: vec![column],
                    window: None,
                    highlight: Vec::new(),
                })
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|rationale| Op::EditLink {
                id: LinkId(1),
                rationale,
            }),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|rationale| Op::AddLink {
                id: LinkId(9),
                from: card(21),
                to: card(30),
                level: Level::Internal,
                content: LinkContent {
                    kind: LinkKind::Supports,
                    rationale,
                    rationale_by: Filled::Open,
                    side_by: Filled::Open,
                },
            }),
        ),
        (
            LONG_TEXT_CHARS,
            Box::new(|text| Op::WriteParagraph {
                id: ParagraphId(1),
                base_seq: Seq(0),
                version: ReportVersion::Internal,
                section: Section::Summary,
                order: 0,
                text,
                fixed: None,
                rests_on: [].into(),
            }),
        ),
        (SHORT_TEXT_CHARS, Box::new(|text| ask(text, case("a", "b")))),
        (
            SHORT_TEXT_CHARS,
            Box::new(|text| ask("a".to_owned(), case(&text, "b"))),
        ),
        (
            SHORT_TEXT_CHARS,
            Box::new(|text| ask("a".to_owned(), case("b", &text))),
        ),
    ];
    for (most, op) in limited {
        let mut copy = campaign.clone();
        copy.try_do(&person(ANA), vec![op(long(most))]).unwrap();
        refused(&campaign, op(long(most + 1)), OpError::TextTooLong);
    }
}

#[test]
fn some_texts_are_required() {
    let campaign = full();
    let blank = || " ".to_owned();
    let draw = Op::SetEvidence {
        id: card(20),
        run: Some(RunId(1)),
        content: EvidenceContent::Drawing {
            kind: DrawingKind::Curve,
            source: Source::Query { sql: blank() },
        },
        strokes: Vec::new(),
    };
    for op in [
        Op::AddProblem {
            id: ProblemId(9),
            name: blank(),
            place: None,
        },
        Op::RenameProblem {
            id: ProblemId(1),
            name: blank(),
        },
        retitle(10, " "),
        new_card(symptom(1), "", ""),
        new_card(evidence(), "", ""),
        Op::SetHypothesis {
            id: card(30),
            verdict: Verdict::RuledOut { reason: blank() },
        },
        Op::AnswerQuestion {
            id: card(70),
            text: Some(blank()),
        },
        draw,
    ] {
        refused(&campaign, op, OpError::EmptyText);
    }
    let mut copy = campaign.clone();
    done(
        &mut copy,
        vec![new_card(NodeKind::Note, "", ""), retitle(80, "")],
    );
    let nothing = Op::EditNode {
        id: card(10),
        title: None,
        body: None,
    };
    refused(&campaign, nothing, OpError::Empty);
    let empty = copy.act(&person(ANA), Action::Do(Vec::new()));
    assert_eq!(empty, Err(OpError::Empty));
}

#[test]
fn numbers_and_drawings_stay_in_bounds() {
    let campaign = full();
    let asked = |impact| {
        let kind = NodeKind::OpenQuestion {
            impact,
            answer: None,
            run: None,
            element: None,
        };
        add(99, kind)
    };
    refused(&campaign, asked(101), OpError::ImpactTooHigh);
    done(&mut campaign.clone(), vec![asked(100)]);

    let file = |first: u64, last: u64, highlight: bool| {
        let range = vec![Lines { first, last }];
        let (lines, highlight) = if highlight {
            (Vec::new(), range)
        } else {
            (range, Vec::new())
        };
        Source::File {
            file: FileId(1),
            lines,
            columns: Vec::new(),
            window: None,
            highlight,
        }
    };
    let draw = |source, run, points: Vec<Point>| Op::SetEvidence {
        id: card(20),
        run,
        content: EvidenceContent::Drawing {
            kind: DrawingKind::Log,
            source,
        },
        strokes: vec![Stroke(points)],
    };
    for highlight in [false, true] {
        for (first, last) in [(0, 3), (4, 3)] {
            let op = draw(file(first, last, highlight), None, Vec::new());
            refused(&campaign, op, OpError::WrongLines);
        }
    }
    let point = |x, y| Point { x, y };
    for outside in [point(2881, 0), point(0, 1521)] {
        let op = draw(file(1, 1, false), None, vec![outside]);
        refused(&campaign, op, OpError::PointOutside);
    }
    let corner = point(2880, 1520);
    let full_drawing = draw(file(1, 1, false), None, vec![corner; STROKE_POINTS]);
    done(&mut campaign.clone(), vec![full_drawing]);
    let too_many = draw(file(1, 1, false), None, vec![corner; STROKE_POINTS + 1]);
    refused(&campaign, too_many, OpError::TooManyPoints);

    let sql = "select 1".to_owned();
    let query = draw(Source::Query { sql }, None, Vec::new());
    refused(&campaign, query, OpError::QueryWithoutRun);
}

#[test]
fn links_join_only_allowed_pairs() {
    let campaign = full();
    let kinds = [
        ("symptom", 10),
        ("symptom", 11),
        ("evidence", 20),
        ("evidence", 21),
        ("hypothesis", 30),
        ("hypothesis", 31),
        ("root_cause", 40),
        ("recommendation", 50),
        ("change", 60),
        ("question", 70),
        ("note", 80),
    ];
    use LinkKind::*;
    let allowed = [
        (Supports, "evidence", "symptom"),
        (Supports, "evidence", "hypothesis"),
        (Supports, "evidence", "root_cause"),
        (Contradicts, "evidence", "hypothesis"),
        (Contradicts, "evidence", "root_cause"),
        (About, "evidence", "symptom"),
        (About, "evidence", "hypothesis"),
        (About, "evidence", "root_cause"),
        (About, "evidence", "question"),
        (Causes, "hypothesis", "symptom"),
        (Causes, "hypothesis", "hypothesis"),
        (Causes, "root_cause", "symptom"),
        (Causes, "root_cause", "hypothesis"),
        (Fixes, "recommendation", "root_cause"),
        (Answers, "evidence", "question"),
        (Recurs, "symptom", "symptom"),
        (Affects, "change", "symptom"),
        (Affects, "change", "evidence"),
        (Affects, "change", "hypothesis"),
        (Needs, "symptom", "question"),
        (Needs, "hypothesis", "question"),
        (Needs, "root_cause", "question"),
    ];
    let all = [
        Supports,
        Contradicts,
        About,
        Causes,
        Fixes,
        Answers,
        Recurs,
        Affects,
        Needs,
    ];
    for kind in all {
        for (from, a) in kinds {
            for (to, b) in kinds {
                let op = link(1, a, b, kind);
                if a == b {
                    refused(&campaign, op, OpError::LinkToItself);
                } else if allowed.contains(&(kind, from, to)) {
                    done(&mut campaign.clone(), vec![op]);
                } else {
                    refused(&campaign, op, OpError::PairNotAllowed);
                }
            }
        }
    }
}

#[test]
fn links_dont_repeat_or_circle() {
    let mut campaign = full();
    done(
        &mut campaign,
        vec![
            link(1, 20, 30, LinkKind::Supports),
            link(2, 10, 11, LinkKind::Recurs),
            link(3, 30, 31, LinkKind::Causes),
            link(4, 31, 32, LinkKind::Causes),
            add(12, symptom(1)),
        ],
    );
    for (from, to, kind) in [
        (20, 30, LinkKind::Supports),
        // The side is a choice on the link that exists.
        (20, 30, LinkKind::Contradicts),
        (20, 30, LinkKind::About),
        (11, 10, LinkKind::Recurs),
        (30, 31, LinkKind::Causes),
    ] {
        refused(&campaign, link(9, from, to, kind), OpError::DuplicateLink);
    }
    // Evidence can both answer a question and be about it.
    let ops = vec![
        link(9, 20, 70, LinkKind::Answers),
        link(8, 20, 70, LinkKind::About),
    ];
    done(&mut campaign.clone(), ops);
    for (from, to) in [(31, 30), (32, 30)] {
        let op = link(9, from, to, LinkKind::Causes);
        refused(&campaign, op, OpError::Circle);
    }
    let same_run = link(9, 10, 12, LinkKind::Recurs);
    refused(&campaign, same_run, OpError::SameRun);
}

/// A private link can close a circle for its owner only, who then can't show it to the team.
#[test]
fn a_private_link_cant_bring_a_circle_to_the_team() {
    let mut campaign = full();
    let mut private = link(1, 30, 31, LinkKind::Causes);
    if let Op::AddLink { level, .. } = &mut private {
        *level = Level::Private;
    }
    done(&mut campaign, vec![private]);
    let back = link(2, 31, 30, LinkKind::Causes);
    campaign.try_do(&person(BEN), vec![back]).unwrap();
    let id = ItemId::Link(LinkId(1));
    refused(&campaign, level(id, Level::Internal), OpError::Circle);
}

#[test]
fn a_side_is_chosen_on_evidence_links() {
    let mut campaign = full();
    let ops = vec![
        link(1, 20, 30, LinkKind::About),
        link(2, 20, 10, LinkKind::Supports),
        link(3, 20, 70, LinkKind::About),
    ];
    done(&mut campaign, ops);
    let side = |id: u128, side| Op::SetSide {
        id: LinkId(id),
        side,
    };
    let content = |campaign: &Campaign| campaign.board.links()[&LinkId(1)].content.clone();
    assert_eq!(content(&campaign).side_by, Filled::Open);
    for (choice, kind) in [
        (Side::For, LinkKind::Supports),
        (Side::Against, LinkKind::Contradicts),
        (Side::Neither, LinkKind::About),
    ] {
        done(&mut campaign, vec![side(1, choice)]);
        let content = content(&campaign);
        assert_eq!((content.kind, content.side_by), (kind, Filled::Person));
    }
    refused(&campaign, side(2, Side::Against), OpError::PairNotAllowed);
    refused(&campaign, side(3, Side::For), OpError::PairNotAllowed);
}

#[test]
fn a_new_role_must_fit_the_links() {
    let mut campaign = full();
    let ops = vec![
        link(1, 31, 30, LinkKind::Causes),
        link(2, 50, 40, LinkKind::Fixes),
        confirm(32),
    ];
    done(&mut campaign, ops);
    let role = |id: u128, role| Op::SetRole { id: card(id), role };
    let caused = role(30, CardRole::RootCause);
    refused(&campaign, caused.clone(), OpError::PairNotAllowed);
    let fixed = role(40, CardRole::Hypothesis);
    refused(&campaign, fixed, OpError::PairNotAllowed);

    done(&mut campaign, vec![role(32, CardRole::RootCause)]);
    let kind = &campaign.board.nodes()[&card(32)].content.kind;
    assert_eq!(*kind, root_cause());

    // Someone else's private link is removed, and undo brings it back.
    let id = ItemId::Link(LinkId(1));
    done(&mut campaign, vec![level(id, Level::Private)]);
    let before = campaign.board.links().clone();
    let batch = campaign.try_do(&person(BEN), vec![caused]).unwrap();
    assert!(!campaign.board.links().contains_key(&LinkId(1)));
    assert_eq!(campaign.replayed(), campaign.board);
    campaign.undo(BEN, batch).unwrap();
    assert_eq!(campaign.board.links().len(), before.len());
}

#[test]
fn removing_and_merging_take_what_is_attached() {
    let mut campaign = full();
    let ops = vec![
        link(1, 20, 30, LinkKind::Supports),
        level(node(30), Level::Private),
    ];
    done(&mut campaign, ops);
    let merge = Op::MergeProblems {
        from: ProblemId(1),
        into: ProblemId(2),
    };
    let same = Op::MergeProblems {
        from: ProblemId(1),
        into: ProblemId(1),
    };
    refused(&campaign, same, OpError::MergedIntoItself);
    campaign.try_do(&person(BEN), vec![merge]).unwrap();
    assert!(!campaign.board.problems().contains_key(&ProblemId(1)));
    let homes = campaign.board.nodes().values().filter_map(|it| it.home);
    assert!(homes.into_iter().all(|home| home.problem == ProblemId(2)));
    let remove = Op::RemoveNode { id: card(20) };
    campaign.try_do(&person(BEN), vec![remove]).unwrap();
    assert!(campaign.board.links().is_empty());
}

#[test]
fn only_who_added_an_item_makes_it_private() {
    let mut campaign = full();
    let hide = level(node(10), Level::Private);
    let refused_for = |campaign: &Campaign, op: &Op, error| {
        let result = campaign.clone().try_do(&person(BEN), vec![op.clone()]);
        assert_eq!(result, Err(error));
    };
    refused_for(&campaign, &hide, OpError::AddedBySomeoneElse);
    done(&mut campaign, vec![hide]);
    let problem = level(ItemId::Problem(ProblemId(1)), Level::Private);
    refused(&campaign, problem, OpError::PrivateProblem);
}

#[test]
fn notes_start_private_and_the_rest_internal() {
    let mut campaign = full();
    let without_level = |id: u128, kind: NodeKind| {
        let mut op = add(id, kind);
        if let Op::AddNode { level, .. } = &mut op {
            *level = None;
        }
        op
    };
    let ops = vec![
        without_level(98, NodeKind::Note),
        without_level(99, question()),
    ];
    done(&mut campaign, ops);
    let visibility = |id: u128| &campaign.board.nodes()[&card(id)].visibility;
    assert_eq!(*visibility(98), Visibility::Private { owner: ANA });
    assert_eq!(*visibility(99), Visibility::Internal);
    // The log says which level it was, so a new default never changes an old board.
    let levels = campaign.log.iter().filter_map(|record| match &record.op {
        Op::AddNode { level, .. } => Some(*level),
        _ => None,
    });
    assert!(levels.into_iter().all(|level| level.is_some()));
}

#[test]
fn publishing_needs_a_check_and_proof() {
    let mut campaign = full();
    let ops = vec![
        link(1, 30, 10, LinkKind::Causes),
        verify(node(30)),
        verify(node(40)),
    ];
    done(&mut campaign, ops);
    let arrow = ItemId::Link(LinkId(1));
    refused(&campaign, publish(node(10)), OpError::NotVerified);
    let problem = ItemId::Problem(ProblemId(1));
    refused(&campaign, publish(problem), OpError::NotVerified);
    refused(&campaign, publish(node(30)), OpError::NotConfirmed);
    refused(&campaign, publish(node(40)), OpError::NotConfirmed);
    refused(&campaign, publish(arrow), OpError::CardsNotPublic);

    // An edit after the check, such as confirming, needs a new one.
    done(&mut campaign, vec![confirm(30)]);
    refused(&campaign, publish(node(30)), OpError::NotVerified);
    let ops = vec![verify(node(30)), publish(node(30))];
    done(&mut campaign, ops);
    refused(&campaign, publish(node(30)), OpError::AlreadyPublic);
    refused(&campaign, publish(arrow), OpError::CardsNotPublic);

    // A link that a person added is checked already.
    let ops = vec![verify(node(10)), publish(node(10)), publish(arrow)];
    done(&mut campaign, ops);

    let reopen = Op::SetHypothesis {
        id: card(30),
        verdict: Verdict::Open,
    };
    done(&mut campaign, vec![reopen]);
    refused(&campaign, verify(node(30)), OpError::NotConfirmed);
}

#[test]
fn viewers_keep_the_checked_version() {
    let mut campaign = full();
    done(&mut campaign, vec![verify(node(10)), publish(node(10))]);
    let shown = |campaign: &Campaign| match &campaign.board.nodes()[&card(10)].visibility {
        Visibility::Public { shown, .. } => shown.title.clone(),
        other => panic!("{other:?}"),
    };
    done(&mut campaign, vec![retitle(10, "New")]);
    assert_eq!(shown(&campaign), "A title");
    assert_eq!(campaign.board.nodes()[&card(10)].verified, None);
    done(&mut campaign, vec![verify(node(10))]);
    assert_eq!(shown(&campaign), "New");
}

#[test]
fn paragraphs_rest_on_proven_cards() {
    use ReportVersion::{Client, Internal};
    let mut campaign = full();
    let write = |version, rests_on: &[u128]| paragraph(version, Section::Summary, rests_on);
    for id in [20, 30, 40, 70, 80] {
        refused(&campaign, write(Internal, &[id]), OpError::UnprovenCard);
    }
    done(&mut campaign, vec![write(Internal, &[10, 50, 60])]);
    let finding = |id| Section::Finding { cause: card(id) };
    let advice = |id| Section::Recommendation { node: card(id) };
    let open = paragraph(Internal, finding(40), &[]);
    refused(&campaign, open, OpError::UnprovenCard);
    done(&mut campaign, vec![confirm(30), confirm_cause(40)]);
    let ops = vec![
        write(Internal, &[30, 40]),
        paragraph(Internal, finding(40), &[]),
        paragraph(Internal, advice(50), &[]),
    ];
    done(&mut campaign, ops);
    for section in [finding(30), finding(50), advice(40)] {
        let op = paragraph(Internal, section, &[]);
        refused(&campaign, op, OpError::WrongKind);
    }

    refused(&campaign, write(Client, &[10]), OpError::UnprovenCard);
    let op = paragraph(Client, advice(50), &[]);
    refused(&campaign, op, OpError::UnprovenCard);
    done(&mut campaign, vec![verify(node(10)), publish(node(10))]);
    done(&mut campaign, vec![write(Client, &[10])]);

    // Everyone on the team reads a paragraph.
    done(&mut campaign, vec![level(node(50), Level::Private)]);
    refused(&campaign, write(Internal, &[50]), OpError::UnprovenCard);
}

#[test]
fn core_fills_in_who_did_what() {
    let mut campaign = full();
    let mut claimed = link(1, 20, 30, LinkKind::Supports);
    if let Op::AddLink { content, .. } = &mut claimed {
        let agent = "someone".to_owned();
        content.side_by = Filled::Ai { agent };
    }
    let ops = vec![
        claimed,
        confirm(30),
        Op::SetTime {
            id: card(20),
            time: time(TimeSource::Ai),
        },
        Op::SetTime {
            id: card(10),
            time: time(TimeSource::FileName),
        },
    ];
    done(&mut campaign, ops);
    let source = |id: u128| match campaign.board.nodes()[&card(id)].content.kind {
        NodeKind::Symptom { time, .. } | NodeKind::Evidence { time, .. } => time.unwrap().source,
        _ => unreachable!(),
    };
    let added = &campaign.board.links()[&LinkId(1)];
    assert_eq!(added.content.side_by, Filled::Person);
    assert_eq!(source(20), TimeSource::Human);
    assert_eq!(source(10), TimeSource::FileName);
    let NodeKind::Hypothesis { status, .. } = &campaign.board.nodes()[&card(30)].content.kind
    else {
        unreachable!()
    };
    let HypothesisStatus::Confirmed { by } = status else {
        panic!("{status:?}")
    };
    assert_eq!((&by.by, by.seq), (&person(ANA), Seq(16)));
}

#[test]
fn a_damaged_log_is_refused() {
    let campaign = full();
    let mut skipped = campaign.log[1].clone();
    skipped.seq = Seq(3);
    let result = apply(&Board::default(), &skipped);
    assert_eq!(result, Err(OpError::Damaged(Seq(3))));
    let mut lost = campaign.log[1].clone();
    lost.seq = Seq(1);
    lost.op = retitle(10, "New");
    let result = apply(&Board::default(), &lost);
    assert_eq!(result, Err(OpError::Damaged(Seq(1))));
}

#[test]
fn a_problem_is_hidden_with_its_last_visible_card() {
    let mut campaign = full();
    let home = Home {
        problem: ProblemId(2),
        place: None,
    };
    let ops = vec![
        Op::MoveNode { id: card(10), home },
        level(node(10), Level::Private),
    ];
    done(&mut campaign, ops);
    let on = |id| {
        let id = ProblemId(id);
        let item = ItemId::Problem(id);
        let home = Home {
            problem: id,
            place: None,
        };
        let into = |from, into| Op::MergeProblems { from, into };
        vec![
            Op::RenameProblem {
                id,
                name: "New".to_owned(),
            },
            Op::PlaceProblem { id, place: None },
            into(id, ProblemId(1)),
            into(ProblemId(1), id),
            Op::MoveNode { id: card(11), home },
            verify(item),
            publish(item),
            level(item, Level::Internal),
        ]
    };
    for (hidden, missing) in on(2).into_iter().zip(on(999)) {
        for op in [hidden, missing] {
            let answer = campaign.clone().try_do(&person(BEN), vec![op]);
            assert_eq!(answer, Err(OpError::NotFound));
        }
    }
    let rename = on(2).swap_remove(0);
    done(&mut campaign, vec![rename.clone()]);
    // Anyone uses an empty one.
    let remove = Op::RemoveNode { id: card(10) };
    done(&mut campaign, vec![remove]);
    campaign.try_do(&person(BEN), vec![rename]).unwrap();
}

#[test]
fn a_paragraph_says_which_board_its_author_had_read() {
    let mut campaign = full();
    let write = |id, base_seq| {
        let mut op = paragraph(ReportVersion::Internal, Section::Summary, &[10]);
        if let Op::WriteParagraph {
            id: new,
            base_seq: base,
            ..
        } = &mut op
        {
            (*new, *base) = (ParagraphId(id), base_seq);
        }
        op
    };
    let read = campaign.board.seq();
    done(&mut campaign, vec![retitle(10, "New")]);
    let ahead = Seq(campaign.board.seq().0 + 1);
    refused(
        &campaign,
        write(1, Seq(ahead.0 + 1)),
        OpError::FromTheFuture,
    );
    let now = campaign.board.seq();
    done(&mut campaign.clone(), vec![write(1, now)]);
    done(&mut campaign, vec![write(1, read)]);
    let paragraph = |campaign: &Campaign, id| {
        let paragraph = &campaign.board.paragraphs()[&ParagraphId(id)];
        (paragraph.written_from, paragraph.content_seq)
    };
    let card = campaign.board.nodes()[&card(10)].content_seq;
    let (from, _) = paragraph(&campaign, 1);
    assert_eq!(from, read);
    assert!(from < card, "it needs a look");

    // A proposal goes stale instead, so once accepted it is up to date.
    let suggestion = propose(1, campaign.board.seq(), vec![write(2, read)]);
    campaign.try_do(&agent(ANA), vec![suggestion]).unwrap();
    campaign.accept(&person(ANA), &[1]).unwrap();
    let (from, _) = paragraph(&campaign, 2);
    assert!(from > card);

    // Unless one accepted together with it changes the card first.
    let base = campaign.board.seq();
    let edit = propose(2, base, vec![retitle(10, "Newer")]);
    let suggestion = propose(3, base, vec![write(3, read)]);
    campaign
        .try_do(&agent(ANA), vec![edit, suggestion])
        .unwrap();
    campaign.accept(&person(ANA), &[2, 3]).unwrap();
    assert_eq!(paragraph(&campaign, 3).0, base);
    assert_eq!(campaign.replayed(), campaign.board);
}

/// `service` refuses these from a person, who can't know them.
#[test]
fn phases_and_affected_names_count_as_parts_of_a_script() {
    let named = |has_phase: bool, name: Option<&str>| {
        let phase = SymptomPhase {
            kind: PhaseKind::Steady,
            window: window(1, 2),
        };
        let kind = NodeKind::Symptom {
            run: RunId(1),
            time: None,
            measured: None,
            consequences: Vec::new(),
            phases: has_phase.then_some(phase).into_iter().collect(),
            affected: name.map(str::to_owned).into_iter().collect(),
            codes: Vec::new(),
            cut_off: None,
        };
        add(99, kind).outside().script
    };
    assert!(!named(false, None));
    assert!(named(true, None));
    assert!(named(false, Some("Login")));
}
