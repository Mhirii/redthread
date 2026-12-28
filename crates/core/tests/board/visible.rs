//! What each person gets of a board. `properties.rs` makes the random ones.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use redthread_core::*;
use serde_json::Value;

use crate::help::*;
use crate::properties::{steps, walk};

const CARL: UserId = UserId(3);
const EVERYONE: [Viewer; 4] = [
    Viewer::Team(ANA),
    Viewer::Team(BEN),
    Viewer::Team(CARL),
    Viewer::Client,
];

/// In every text that someone may not see.
const MARK: &str = "SECRET";
/// The same for numbers.
const MARKED_NUMBER: u64 = 987_654_321;

/// Marks what a symptom holds beside its texts.
fn mark_finding(key: &str, value: &mut Value) {
    match (key, value) {
        ("affected", Value::Array(names)) => {
            for name in names {
                *name = format!("{}{MARK}", name.as_str().unwrap()).into();
            }
        }
        ("phases", Value::Array(phases)) => {
            for phase in phases {
                phase["window"]["end"] = MARKED_NUMBER.into();
            }
        }
        ("skipped_samples", value) => *value = MARKED_NUMBER.into(),
        ("without_consequences" | "normal", value) => {
            *value = serde_json::json!({ "type": "time", "millis": MARKED_NUMBER });
        }
        _ => {}
    }
}

fn is_marked(text: &str) -> bool {
    text.contains(MARK) || text.contains(&MARKED_NUMBER.to_string())
}

/// Adds the mark to every text and finding below, or only to the names of AIs and algorithms.
fn mark(value: &mut Value, names_only: bool) {
    const TEXTS: [&str; 16] = [
        "title",
        "body",
        "text",
        "rationale",
        "reason",
        "would_settle",
        "effort",
        "what",
        "before",
        "after",
        "metric",
        "sql",
        "name",
        "agent",
        "impact",
        "if_hidden",
    ];
    match value {
        Value::Object(fields) => {
            let kind = fields.get("type").and_then(Value::as_str);
            let no_person = matches!(kind, Some("agent" | "ai" | "algorithm"));
            for (key, value) in fields {
                let is_id = |text: &str| text.parse::<RunId>().is_ok();
                if !names_only {
                    mark_finding(key, value);
                }
                match value {
                    Value::String(text) => {
                        let hidden = !names_only || no_person;
                        if hidden && TEXTS.contains(&key.as_str()) && !is_id(text) {
                            text.push_str(MARK);
                        }
                    }
                    _ => mark(value, names_only),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| mark(item, names_only)),
        _ => {}
    }
}

fn items<'a>(board: &'a mut Value, kind: &str) -> impl Iterator<Item = &'a mut Value> {
    let items = board[kind].as_object_mut().unwrap();
    items.values_mut()
}

/// The random board with two thirds of its internal items made public, and a mark in everything a
/// client may not read.
fn marked_for_a_client(board: &Board) -> Board {
    let mut board = serde_json::to_value(board).unwrap();
    for (kind, content) in [
        ("problems", "name"),
        ("nodes", "content"),
        ("links", "content"),
    ] {
        for (index, item) in items(&mut board, kind).enumerate() {
            if item["visibility"]["level"] == "internal" && index % 3 != 0 {
                item["visibility"] = serde_json::json!({
                    "level": "public",
                    "shown": item[content],
                    "verified": Verification { by: ANA, at: Timestamp::from_millis(5) },
                });
            }
            let mut visibility = item["visibility"].take();
            mark(item, false);
            mark(&mut visibility, true);
            item["visibility"] = visibility;
        }
    }
    for kind in ["paragraphs", "proposals"] {
        items(&mut board, kind).for_each(|item| mark(item, false));
    }
    serde_json::from_value(board).unwrap()
}

fn is_of_another(item: &Value, user: UserId) -> bool {
    let visibility = &item["visibility"];
    visibility["level"] == "private" && visibility["owner"] != user.to_string()
}

/// A mark in everything that is private to others, or rests on it.
fn marked_for(board: &Board, user: UserId) -> Board {
    let mut board = serde_json::to_value(board).unwrap();
    let mut hidden = BTreeSet::new();
    for kind in ["nodes", "links"] {
        for item in items(&mut board, kind) {
            let goes = |end: &str| item[end].as_str().is_some_and(|id| hidden.contains(id));
            if is_of_another(item, user) || goes("from") || goes("to") {
                // A card and a link can have the same ID here.
                if kind == "nodes" {
                    hidden.insert(item["id"].as_str().unwrap().to_owned());
                }
                mark(item, false);
            }
        }
    }
    for item in items(&mut board, "paragraphs") {
        let mut cards = item["rests_on"].as_array().unwrap().iter();
        if cards.any(|card| hidden.contains(card.as_str().unwrap())) {
            mark(item, false);
        }
    }
    serde_json::from_value(board).unwrap()
}

/// Takes the cards out of what each suggestion rests on, wherever one is in the value.
fn without_cards(value: &mut Value, gone: &impl Fn(&str) -> bool) {
    match value {
        Value::Object(fields) => {
            // A report paragraph has the first too.
            if fields.contains_key("publish_case")
                && let Some(Value::Array(cards)) = fields.get_mut("rests_on")
            {
                cards.retain(|card| !gone(card.as_str().unwrap()));
                if cards.is_empty() {
                    fields.remove("rests_on");
                }
            }
            for value in fields.values_mut() {
                without_cards(value, gone);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| without_cards(item, gone)),
        _ => {}
    }
}

fn cleaned<T: serde::Serialize + serde::de::DeserializeOwned>(
    value: &T,
    gone: &impl Fn(&str) -> bool,
) -> T {
    let mut value = serde_json::to_value(value).unwrap();
    without_cards(&mut value, gone);
    serde_json::from_value(value).unwrap()
}

fn apply_changes<I: Copy + Ord, T: Clone>(
    was: &BTreeMap<I, T>,
    changes: &BTreeMap<I, Option<T>>,
) -> BTreeMap<I, T> {
    let mut now = was.clone();
    for (id, item) in changes {
        match item {
            Some(item) => now.insert(*id, item.clone()),
            None => now.remove(id),
        };
    }
    now
}

/// Every card and problem that something on it names is there too.
fn check_whole(board: &Board) {
    for link in board.links().values() {
        assert!(board.nodes().contains_key(&link.from) && board.nodes().contains_key(&link.to));
    }
    for home in board.nodes().values().filter_map(|node| node.home) {
        assert!(board.problems().contains_key(&home.problem));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn changes_turn_one_visible_board_into_the_next(steps in steps()) {
        walk(&steps, |before, after| {
            for viewer in EVERYONE {
                let [was, now] = [before, after].map(|it| visible_to(&it.board, viewer));
                let changes = changes(&was, &now);
                assert_eq!(&apply_changes(was.problems(), &changes.problems), now.problems());
                assert_eq!(&apply_changes(was.nodes(), &changes.nodes), now.nodes());
                assert_eq!(&apply_changes(was.links(), &changes.links), now.links());
                assert_eq!(&apply_changes(was.paragraphs(), &changes.paragraphs), now.paragraphs());
                assert_eq!(&apply_changes(was.proposals(), &changes.proposals), now.proposals());
                check_whole(&now);
            }
        });
    }

    /// Nobody can tell a suggestion that rests on a hidden card from one that doesn't name it: not on
    /// the board, not in what the open pages and an undo are sent, and not in the history.
    #[test]
    fn a_hidden_card_that_led_to_a_suggestion_leaves_no_trace(steps in steps()) {
        let hidden = |board: &Board, user| {
            let seen = visible_to(board, Viewer::Team(user));
            let seen: BTreeSet<String> = seen.nodes().keys().map(NodeId::to_string).collect();
            move |id: &str| !seen.contains(id)
        };
        let campaign = walk(&steps, |before, after| {
            for user in [ANA, BEN, CARL] {
                let viewer = Viewer::Team(user);
                let clean = |board: &Board| cleaned(board, &hidden(board, user));
                let sent = seen_changes(&before.board, &after.board, viewer);
                let plain = seen_changes(&clean(&before.board), &clean(&after.board), viewer);
                assert_eq!(sent, plain);
                let seen = visible_to(&after.board, viewer);
                for proposal in sent.proposals.values().flatten() {
                    assert!(proposal.rests_on.iter().all(|id| seen.nodes().contains_key(id)));
                }
            }
        });
        for user in [ANA, BEN, CARL] {
            let viewer = Viewer::Team(user);
            let gone = hidden(&campaign.board, user);
            let plain: Vec<OpRecord> = campaign.log.iter().map(|it| cleaned(it, &gone)).collect();
            for id in visible_to(&campaign.board, viewer).nodes().keys() {
                let told = history(&campaign.log, viewer, *id).unwrap();
                prop_assert_eq!(told, history(&plain, viewer, *id).unwrap());
            }
        }
    }

    #[test]
    fn a_client_gets_nothing_hidden(steps in steps()) {
        let board = marked_for_a_client(&walk(&steps, |_, _| {}).board);
        let seen = visible_to(&board, Viewer::Client);
        check_whole(&seen);
        let text = serde_json::to_string(&seen).unwrap();
        prop_assert!(!is_marked(&text), "{}", text);
        for (id, node) in board.nodes() {
            let public = matches!(node.visibility, Visibility::Public { .. });
            prop_assert_eq!(seen.nodes().contains_key(id), public);
        }
    }

    #[test]
    fn nobody_gets_what_is_private_to_others(steps in steps()) {
        let board = walk(&steps, |_, _| {}).board;
        for user in [ANA, BEN, CARL] {
            let board = marked_for(&board, user);
            let seen = visible_to(&board, Viewer::Team(user));
            let text = serde_json::to_string(&seen).unwrap();
            prop_assert!(!is_marked(&text), "{}", text);
            let private: Vec<NodeId> = board
                .nodes()
                .values()
                .filter(|node| matches!(node.visibility, Visibility::Private { owner } if owner != user))
                .map(|node| node.id)
                .collect();
            for op in seen.proposals().values().flat_map(|proposal| &proposal.ops) {
                if let Op::EditNode { id, .. }
                | Op::AddNode { id, .. }
                | Op::AddLink { from: id, .. } = op
                {
                    prop_assert!(!private.contains(id), "{:?}", op);
                }
            }
            prop_assert_eq!(seen.nodes().len() + private.len(), board.nodes().len());
        }
    }
}

fn started() -> Campaign {
    let mut campaign = Campaign::default();
    let start = vec![add_problem(1), add(2, symptom(1)), add(3, symptom(2))];
    campaign.try_do(&person(ANA), start).unwrap();
    campaign
}

fn seen_changes(before: &Board, after: &Board, viewer: Viewer) -> Changes {
    changes(&visible_to(before, viewer), &visible_to(after, viewer))
}

#[test]
fn a_change_that_someone_cant_see_is_empty_for_them() {
    let mut campaign = started();
    let mut check = |ops: Vec<Op>, empty: [bool; 3]| {
        let before = campaign.board.clone();
        campaign.try_do(&person(ANA), ops).unwrap();
        let viewers = [Viewer::Team(ANA), Viewer::Team(BEN), Viewer::Client];
        let found = viewers.map(|it| seen_changes(&before, &campaign.board, it).is_empty());
        assert_eq!(found, empty);
    };
    let nobody_but_ana = [false, true, true];
    let only_the_team = [false, false, true];
    let everyone = [false; 3];

    let mut note = add(4, NodeKind::Note);
    if let Op::AddNode { level, .. } = &mut note {
        *level = Some(Level::Private);
    }
    check(vec![note], nobody_but_ana);
    check(vec![retitle(4, "Only mine")], nobody_but_ana);
    check(vec![retitle(2, "For the team")], only_the_team);
    check(vec![verify(node(2)), publish(node(2))], everyone);
    check(vec![retitle(2, "Not checked yet")], only_the_team);
    check(vec![verify(node(2))], everyone);
    check(vec![level(node(2), Level::Internal)], everyone);
}

#[test]
fn making_a_card_private_takes_what_rests_on_it_away() {
    let mut campaign = started();
    let paragraph = Op::WriteParagraph {
        id: ParagraphId(1),
        base_seq: Seq(0),
        version: ReportVersion::Internal,
        section: Section::Summary,
        order: 0,
        text: "It got slow".to_owned(),
        fixed: None,
        rests_on: [NodeId(2)].into(),
    };
    let ops = vec![paragraph, link(1, 2, 3, LinkKind::Recurs)];
    campaign.try_do(&person(ANA), ops).unwrap();
    let base = campaign.board.seq();
    let rewrite = Op::RemoveParagraph { id: ParagraphId(1) };
    let ops = vec![propose(1, base, vec![rewrite])];
    campaign.try_do(&agent(BEN), ops).unwrap();
    let counts = |campaign: &Campaign, user| {
        let seen = visible_to(&campaign.board, Viewer::Team(user));
        let counts = [seen.nodes().len(), seen.links().len()];
        (counts, seen.paragraphs().len(), seen.proposals().len())
    };
    assert_eq!(counts(&campaign, BEN), ([2, 1], 1, 1));
    let hide = vec![level(node(2), Level::Private)];
    campaign.try_do(&person(ANA), hide).unwrap();
    assert_eq!(counts(&campaign, BEN), ([1, 0], 0, 0));
    assert_eq!(counts(&campaign, ANA), ([2, 1], 1, 1));
}

#[test]
fn a_suggestion_of_an_algorithm_goes_with_its_card() {
    let mut campaign = started();
    let base = campaign.board.seq();
    let ops = vec![propose(1, base, vec![retitle(2, "Slower")])];
    campaign.try_do(&algorithm(None), ops).unwrap();
    let suggestions = |campaign: &Campaign| {
        let seen = visible_to(&campaign.board, Viewer::Team(BEN));
        seen.proposals().len()
    };
    assert_eq!(suggestions(&campaign), 1);
    let remove = vec![Op::RemoveNode { id: NodeId(2) }];
    campaign.try_do(&person(ANA), remove).unwrap();
    assert_eq!(suggestions(&campaign), 0);
}

#[test]
fn an_accepted_suggestion_goes_with_a_card_that_became_private() {
    let mut campaign = started();
    let base = campaign.board.seq();
    let ops = vec![propose(1, base, vec![add(4, NodeKind::Note)])];
    campaign.try_do(&agent(ANA), ops).unwrap();
    let suggestions = |campaign: &Campaign| {
        [ANA, BEN].map(|user| {
            let seen = visible_to(&campaign.board, Viewer::Team(user));
            seen.proposals().len()
        })
    };
    campaign.accept(&person(ANA), &[1]).unwrap();
    assert_eq!(suggestions(&campaign), [1, 1]);
    for op in [
        level(node(4), Level::Private),
        Op::RemoveNode { id: NodeId(4) },
    ] {
        campaign.try_do(&person(ANA), vec![op]).unwrap();
        assert_eq!(suggestions(&campaign), [1, 0]);
    }
}

#[test]
fn a_problem_of_only_private_cards_is_hidden_with_them() {
    let mut campaign = started();
    let hide = [2, 3].map(|id| level(node(id), Level::Private));
    campaign.try_do(&person(ANA), hide.to_vec()).unwrap();
    let problems = |user| {
        let seen = visible_to(&campaign.board, Viewer::Team(user));
        seen.problems().len()
    };
    assert_eq!((problems(ANA), problems(BEN)), (1, 0));
}

fn public(id: u128, kind: NodeKind) -> Value {
    let stamp = |by: Actor| Stamp {
        by,
        at: Timestamp::from_millis(1),
        seq: Seq(7),
    };
    let evidence = matches!(kind, NodeKind::Evidence { .. });
    let shown = NodeContent {
        by_person: [Field::Title].into(),
        ..content(kind)
    };
    let home = Home {
        problem: ProblemId(1),
        place: None,
    };
    serde_json::to_value(Node {
        id: NodeId(id),
        added: stamp(algorithm(None)),
        suggested_by: Some(agent(BEN)),
        home: (!evidence).then_some(home),
        content: NodeContent {
            title: "Not checked".to_owned(),
            ..shown.clone()
        },
        visibility: Visibility::Public {
            shown,
            verified: Verification {
                by: ANA,
                at: Timestamp::from_millis(9),
            },
        },
        verified: None,
        was_checked: true,
        content_seq: Seq(8),
    })
    .unwrap()
}

/// One card of each kind that holds something more than its texts.
fn cards() -> Board {
    let by_ai = Stamp {
        by: agent(BEN),
        at: Timestamp::from_millis(3),
        seq: Seq(4),
    };
    let amount = Amount::Time { millis: Millis(5) };
    let kinds = [
        NodeKind::Symptom {
            run: RunId(1),
            time: time(TimeSource::Ai),
            measured: Some(Measured {
                metric: "p95".to_owned(),
                value: amount,
                limit: None,
                per_run: [1, 2, 3, 4].map(|run| (RunId(run), amount)).to_vec(),
                without_consequences: Some(amount),
                normal: Some(amount),
            }),
            consequences: vec![Consequence {
                element: Some(ElementId(1)),
                name: "Pay".to_owned(),
                failed_samples: 3,
                skipped_samples: 2,
                via: vec![DependencyId(1)],
            }],
            phases: vec![SymptomPhase {
                kind: PhaseKind::Steady,
                window: window(1, 9),
            }],
            affected: vec!["Login".to_owned()],
            codes: Vec::new(),
            cut_off: None,
        },
        evidence(),
        NodeKind::Evidence {
            run: None,
            time: time(TimeSource::Data),
            content: EvidenceContent::Drawing {
                kind: DrawingKind::Curve,
                source: Source::Query {
                    sql: "select 1".to_owned(),
                },
            },
            strokes: Vec::new(),
            body_by: Filled::Ai {
                agent: "claude".to_owned(),
            },
        },
        NodeKind::RootCause {
            runs: runs(&[2]),
            confirmed: Some(by_ai.clone()),
            left_out: Some(LeftOut {
                run: RunId(3),
                window: window(5, 9),
            }),
        },
        NodeKind::OpenQuestion {
            impact: 10,
            answer: Some(Answer {
                text: "Yes".to_owned(),
                by: by_ai,
            }),
            run: Some(RunId(1)),
            element: Some(ElementId(1)),
        },
    ];
    let mut board = serde_json::to_value(&started().board).unwrap();
    for (id, kind) in (10..).zip(kinds) {
        board["nodes"][NodeId(id).to_string()] = public(id, kind);
    }
    serde_json::from_value(board).unwrap()
}

#[test]
fn a_public_link_and_an_unnamed_problem_tell_nothing_of_how_they_were_made() {
    let mut board = serde_json::to_value(cards()).unwrap();
    let mut made = public(1, NodeKind::Note);
    made["added"]["by"] = serde_json::to_value(agent(BEN)).unwrap();
    let about = serde_json::json!({
        "kind": "supports",
        "rationale": "",
        "rationale_by": Filled::Ai { agent: "claude".to_owned() },
        "side_by": Filled::Ai { agent: "claude".to_owned() },
    });
    let link = made.as_object_mut().unwrap();
    link.remove("home");
    link.insert("id".to_owned(), serde_json::to_value(LinkId(1)).unwrap());
    link.insert("from".to_owned(), serde_json::to_value(NodeId(11)).unwrap());
    link.insert("to".to_owned(), serde_json::to_value(NodeId(10)).unwrap());
    link["visibility"]["shown"] = about.clone();
    link["content"] = about;
    board["links"][LinkId(1).to_string()] = made;
    let checked = Verification {
        by: BEN,
        at: Timestamp::from_millis(9),
    };
    let problem = &mut board["problems"][ProblemId(1).to_string()];
    problem["verified"] = serde_json::to_value(checked).unwrap();
    problem["content_seq"] = serde_json::to_value(Seq(8)).unwrap();
    let board: Board = serde_json::from_value(board).unwrap();

    let seen = visible_to(&board, Viewer::Client);
    let link = &seen.links()[&LinkId(1)];
    // An AI works for someone, and that is who the client reads.
    assert_eq!(link.added.by, person(BEN));
    assert_eq!((link.added.seq, link.content_seq), (Seq(0), Seq(0)));
    assert_eq!(link.suggested_by, None);
    assert_eq!(link.content.rationale_by, Filled::Person);
    assert_eq!(link.content.side_by, Filled::Person);
    let problem = &seen.problems()[&ProblemId(1)];
    assert_eq!((problem.verified, problem.content_seq), (None, Seq(0)));
    assert_eq!(problem.name.text, "");
}

#[test]
fn a_public_card_tells_nothing_of_how_it_was_made() {
    let seen = visible_to(&cards(), Viewer::Client);
    assert_eq!(seen.seq(), Seq(0));
    let ids: Vec<u128> = seen.nodes().keys().map(|id| id.0).collect();
    assert_eq!(ids, [10, 11, 12, 13, 14]);
    for node in seen.nodes().values() {
        // Nobody is behind the algorithm, so it is whoever checked the card.
        assert_eq!(node.added.by, person(ANA));
        assert_eq!((node.added.seq, node.content_seq), (Seq(0), Seq(0)));
        assert_eq!(node.suggested_by, None);
        assert_eq!(node.content.title, "A title");
        assert!(node.content.by_person.is_empty() && node.was_checked);
        assert_eq!(node.verified.unwrap().by, ANA);
        let Visibility::Public { shown, .. } = &node.visibility else {
            panic!("not public")
        };
        assert_eq!(shown, &node.content);
    }
    let kind = |id| &seen.nodes()[&NodeId(id)].content.kind;

    let NodeKind::Symptom {
        time: symptom_time,
        measured: Some(measured),
        consequences,
        phases,
        affected,
        ..
    } = kind(10)
    else {
        panic!("not a symptom")
    };
    assert_eq!(*symptom_time, time(TimeSource::Human));
    // No public card is about run 4.
    let runs: Vec<u128> = measured.per_run.iter().map(|(run, _)| run.0).collect();
    assert_eq!(runs, [1, 2, 3]);
    assert!(consequences[0].via.is_empty());
    // All about its own run, and checked with the card.
    assert_eq!(
        (
            consequences[0].name.as_str(),
            consequences[0].skipped_samples
        ),
        ("Pay", 2)
    );
    assert_eq!(measured.without_consequences, Some(measured.value));
    assert_eq!(measured.normal, Some(measured.value));
    assert_eq!(
        (phases.len(), affected.as_slice()),
        (1, &["Login".to_owned()][..])
    );

    let NodeKind::Evidence {
        content, body_by, ..
    } = kind(11)
    else {
        panic!("not a file")
    };
    assert_eq!(content, &EvidenceContent::File { file: FileId(0) });
    assert_eq!(body_by, &Filled::Person);
    let NodeKind::Evidence { content, .. } = kind(12) else {
        panic!("not a drawing")
    };
    let nothing = Source::Query { sql: String::new() };
    let drawing = EvidenceContent::Drawing {
        kind: DrawingKind::Curve,
        source: nothing,
    };
    assert_eq!(content, &drawing);

    let NodeKind::RootCause {
        confirmed: Some(confirmed),
        ..
    } = kind(13)
    else {
        panic!("not confirmed")
    };
    assert_eq!((&confirmed.by, confirmed.seq), (&person(BEN), Seq(0)));
    let NodeKind::OpenQuestion {
        answer: Some(answer),
        ..
    } = kind(14)
    else {
        panic!("not answered")
    };
    assert_eq!((&answer.by.by, answer.by.seq), (&person(BEN), Seq(0)));
}

#[test]
fn a_client_gets_no_name_or_number_of_a_symptom_that_is_hidden_or_unchecked() {
    let mut campaign = started();
    let found = [(4, "Shown"), (5, "Hidden")].map(|(id, name)| add(id, full_symptom(1, name)));
    campaign.try_do(&algorithm(None), found.to_vec()).unwrap();
    let ops = vec![verify(node(4)), publish(node(4))];
    campaign.try_do(&person(ANA), ops).unwrap();
    let NodeKind::Symptom {
        measured,
        consequences,
        ..
    } = full_symptom(2, "Unchecked")
    else {
        panic!("not a symptom")
    };
    let measured_again = Op::SetFindings {
        id: NodeId(4),
        measured,
        consequences,
        time: None,
        phases: None,
        affected: None,
    };
    campaign
        .try_do(&algorithm(None), vec![measured_again])
        .unwrap();

    let seen = visible_to(&campaign.board, Viewer::Client);
    let text = serde_json::to_string(&seen).unwrap();
    assert!(
        !text.contains("Hidden") && !text.contains("Unchecked"),
        "{text}"
    );
    let mut expected = full_symptom(1, "Shown");
    if let NodeKind::Symptom { time, .. } = &mut expected {
        *time = self::time(TimeSource::Human);
    }
    let kinds: Vec<_> = seen.nodes().values().map(|it| &it.content.kind).collect();
    assert_eq!(kinds, [&expected]);
}

#[test]
fn a_problem_has_no_name_for_a_client_until_it_is_public() {
    let mut campaign = started();
    let name = |campaign: &Campaign| {
        let seen = visible_to(&campaign.board, Viewer::Client);
        let problem = seen.problems().get(&ProblemId(1));
        problem.map(|it| it.name.text.clone())
    };
    let problem = ItemId::Problem(ProblemId(1));
    let show = |campaign: &mut Campaign, item| {
        let ops = vec![verify(item), publish(item)];
        campaign.try_do(&person(ANA), ops).unwrap();
    };
    assert_eq!(name(&campaign), None);
    show(&mut campaign, node(2));
    assert_eq!(name(&campaign).as_deref(), Some(""));
    show(&mut campaign, problem);
    assert_eq!(name(&campaign).as_deref(), Some("Slow checkout"));
}

/// A link that fits the cards of today may not fit those the client still sees.
#[test]
fn a_link_for_a_client_fits_the_cards_they_see() {
    let mut board = serde_json::to_value(cards()).unwrap();
    let mut link_from = |id: u128, from: u128, kind: LinkKind| {
        let mut campaign = started();
        let ops = vec![link(id, 2, 3, LinkKind::Recurs)];
        campaign.try_do(&person(ANA), ops).unwrap();
        let mut link = serde_json::to_value(&campaign.board.links()[&LinkId(id)]).unwrap();
        link["from"] = NodeId(from).to_string().into();
        link["to"] = NodeId(10).to_string().into();
        link["content"]["kind"] = serde_json::to_value(kind).unwrap();
        link["visibility"] = serde_json::json!({
            "level": "public",
            "shown": link["content"],
            "verified": Verification { by: ANA, at: Timestamp::from_millis(5) },
        });
        board["links"][LinkId(id).to_string()] = link;
    };
    link_from(1, 13, LinkKind::Causes);
    link_from(2, 14, LinkKind::Causes);
    let board: Board = serde_json::from_value(board).unwrap();
    let pairs = causes_for_client(&board);
    let from: Vec<_> = pairs.iter().map(|pair| (pair.from.0, pair.to.0)).collect();
    assert_eq!(from, [(13, 10)]);
    assert!(visible_to(&board, Viewer::Client).links().is_empty());
}

#[test]
fn a_colleague_doesnt_see_that_a_private_card_led_to_a_suggestion() {
    let mut campaign = started();
    let mut private = add(4, hypothesis());
    if let Op::AddNode { level, .. } = &mut private {
        *level = Some(Level::Private);
    }
    campaign.try_do(&person(ANA), vec![private]).unwrap();
    let suggestion = propose(1, campaign.board.seq(), vec![retitle(2, "Slower")]);
    let suggestion = vec![resting_on(suggestion, &[3, 4])];
    campaign.try_do(&agent(ANA), suggestion).unwrap();
    let rests_on = |campaign: &Campaign, user| {
        let viewer = Viewer::Team(user);
        let seen = visible_to(&campaign.board, viewer);
        let on_board = seen.proposals()[&ProposalId(1)].rests_on.clone();
        let told = history(&campaign.log, viewer, NodeId(2)).unwrap().unwrap();
        assert_eq!(told.last().unwrap().rests_on, on_board);
        assert_eq!(told.len(), 2);
        on_board.into_iter().map(|id| id.0).collect::<Vec<_>>()
    };
    assert_eq!(rests_on(&campaign, ANA), [3, 4]);
    assert_eq!(rests_on(&campaign, BEN), [3]);
    // The same when it becomes private later, and when it is gone.
    let hide = vec![level(node(3), Level::Private)];
    campaign.try_do(&person(ANA), hide).unwrap();
    assert_eq!(rests_on(&campaign, ANA), [3, 4]);
    assert_eq!(rests_on(&campaign, BEN), []);
    let before = campaign.board.clone();
    let remove = vec![Op::RemoveNode { id: NodeId(4) }];
    campaign.try_do(&person(ANA), remove).unwrap();
    let sent = seen_changes(&before, &campaign.board, Viewer::Team(BEN));
    assert!(sent.is_empty());
    assert_eq!(rests_on(&campaign, ANA), [3]);
}
