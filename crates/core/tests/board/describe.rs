//! The board in a few lines, and what is worth fetching.

use redthread_core::*;

use crate::help::*;

const MINUTE: i64 = 60_000;

/// 2026-03-04 14:00 UTC, and so many minutes later.
fn at(minutes: i64) -> i64 {
    1_772_632_800_000 + minutes * MINUTE
}

fn named(id: u128, title: &str, kind: NodeKind) -> Op {
    let Op::AddNode {
        id, home, level, ..
    } = add(id, NodeKind::Note)
    else {
        unreachable!("it adds a card");
    };
    let content = NodeContent {
        title: title.to_owned(),
        ..content(kind)
    };
    let home = match &content.kind {
        NodeKind::Evidence { .. } => None,
        _ => home,
    };
    Op::AddNode {
        id,
        home,
        level,
        content,
    }
}

fn failing(run: u128, from: i64, to: i64) -> NodeKind {
    let share = |millionths| Amount::Share {
        ratio: Ratio::new(millionths).unwrap(),
    };
    let NodeKind::Symptom {
        run,
        consequences,
        phases,
        affected,
        codes,
        cut_off,
        ..
    } = symptom(run)
    else {
        unreachable!("it is a symptom");
    };
    NodeKind::Symptom {
        run,
        time: Some(ObservedTime {
            window: window(at(from), at(to)),
            source: TimeSource::Data,
            whole_test: false,
        }),
        measured: Some(Measured {
            metric: "error_rate".to_owned(),
            value: share(400_000),
            limit: Some(share(12_500)),
            per_run: Vec::new(),
            without_consequences: None,
            normal: None,
        }),
        consequences,
        phases,
        affected,
        codes,
        cut_off,
    }
}

fn idea(settles: &str) -> NodeKind {
    NodeKind::Hypothesis {
        runs: runs(&[1]),
        status: HypothesisStatus::Open,
        would_settle: settles.to_owned(),
        left_out: None,
    }
}

fn verdict(id: u128, verdict: Verdict) -> Op {
    Op::SetHypothesis {
        id: NodeId(id),
        verdict,
    }
}

fn suggest(id: u128, base: Seq, ops: Vec<Op>) -> Op {
    Op::Propose {
        id: ProposalId(id),
        base_seq: base,
        ops,
        reason: "The times grew at the login.".to_owned(),
        publish_case: None,
        confidence: Some(Confidence::Medium),
        rests_on: [NodeId(1)].into(),
    }
}

/// The login fails because an index is missing, and one other idea is open.
fn cascade() -> Campaign {
    let mut campaign = Campaign::default();
    let ana = person(ANA);
    let mut all = vec![
        add_problem(1),
        named(1, "Login fails", failing(1, 31, 44)),
        named(2, "The index on sessions is missing", root_cause()),
        named(
            3,
            "The connection pool is full",
            idea("Metrics of the pool"),
        ),
        named(4, "The network is slow", idea("A trace")),
        named(5, "Pool at 50 of 50", evidence()),
        named(6, "Which release was it?", question()),
        named(7, "Add the index", recommendation()),
    ];
    all.extend([
        link(1, 2, 3, LinkKind::Causes),
        link(2, 3, 1, LinkKind::Causes),
        link(3, 5, 3, LinkKind::Supports),
    ]);
    campaign.try_do(&ana, all).unwrap();
    let no = "the times inside the application rose as much.".to_owned();
    let ops = vec![
        Op::SetCause {
            id: NodeId(2),
            confirmed: true,
        },
        verdict(4, Verdict::RuledOut { reason: no }),
    ];
    campaign.try_do(&ana, ops).unwrap();
    let ops = vec![
        named(20, "A deadlock", idea("The locks of the database")),
        link(20, 20, 1, LinkKind::Causes),
    ];
    let suggested = suggest(1, campaign.board.seq(), ops);
    campaign
        .try_do(&algorithm(Some(ANA)), vec![suggested])
        .unwrap();
    campaign
}

fn names() -> Vec<(RunId, String)> {
    vec![
        (RunId(1), "Stress".to_owned()),
        (RunId(2), "Baseline".to_owned()),
    ]
}

/// The login cascade, exactly as an agent reads it.
#[test]
fn the_board_in_a_few_lines() {
    let id = |number: u128| NodeId(number).to_string();
    let expected = [
        "Release 2.4. 2 runs: Stress, Baseline.".to_owned(),
        format!(
            "Broken: Login fails, 2026-03-04 14:31:00 to 2026-03-04 14:44:00 UTC, error rate 40%, \
             limit 1.25% (Stress). [{}]",
            id(1)
        ),
        format!(
            "Cause, confirmed: The index on sessions is missing. Explains: Login fails. [{}]",
            id(2)
        ),
        format!(
            "Open: The connection pool is full. Explains: Login fails. For: 1. Against: 0. Would \
             settle it: Metrics of the pool. [{}]",
            id(3)
        ),
        format!(
            "Suggested: A deadlock. Would settle it: The locks of the database. [suggestion {}]",
            ProposalId(1)
        ),
        format!(
            "Ruled out: The network is slow. Because: the times inside the application rose as \
             much [{}]",
            id(4)
        ),
        format!("Question: Which release was it? [{}]", id(6)),
        format!("Recommendation, open: Add the index. [{}]", id(7)),
        "Waiting for a person: 1 suggestion.".to_owned(),
    ];
    let campaign = cascade();
    let board = visible_to(&campaign.board, Viewer::Team(BEN));
    let text = describe(&board, "Release 2.4", &names());
    assert_eq!(text.lines().collect::<Vec<_>>(), expected);

    // Nothing is public, so a client learns nothing, not even how much there is.
    let board = visible_to(&campaign.board, Viewer::Client);
    assert_eq!(
        describe(&board, "Release 2.4", &[]),
        "Release 2.4. No runs yet."
    );
}

#[test]
fn a_big_board_is_cut_and_counted() {
    let mut campaign = Campaign::default();
    let long = "A very long title that goes on ".repeat(4);
    let mut ops = vec![add_problem(1)];
    for number in 0..190 {
        ops.push(named(100 + number, &long, idea(&long)));
    }
    for number in 0..10_u128 {
        ops.push(named(
            500 + number,
            &format!("Cause {number}"),
            root_cause(),
        ));
    }
    for number in 0..60 {
        ops.push(named(700 + number, &long, failing(1, 31, 44)));
    }
    campaign.try_do(&person(ANA), ops).unwrap();
    let confirm = |number: u128| Op::SetCause {
        id: NodeId(500 + number),
        confirmed: true,
    };
    let confirm = (0..10).map(confirm).collect();
    campaign.try_do(&person(ANA), confirm).unwrap();

    let text = describe(&campaign.board, "Big", &names());
    assert!(text.lines().count() <= MOST_LINES);
    assert!(text.chars().count() <= MOST_CHARACTERS);
    for number in 0..10_u128 {
        assert!(text.contains(&format!("Cause {number}.")), "{text}");
    }
    assert!(text.contains(" more broken limits."));
    let shown = text.lines().filter(|it| it.starts_with("Open: ")).count();
    let rest = format!("And {} more open ideas.", 190 - shown);
    assert!(text.contains(&rest), "{text}");
}

fn known(run: u128, from: i64, to: i64) -> KnownRun {
    KnownRun {
        run: RunId(run),
        window: Some(window(at(from), at(to))),
        is_baseline: false,
        has_log: true,
        metrics: Vec::new(),
    }
}

fn rows(campaign: &Campaign, runs: &[KnownRun]) -> Vec<ToFetch> {
    to_fetch(&campaign.board, runs)
}

fn text(what: &str) -> Wanted {
    Wanted::Text {
        text: what.to_owned(),
    }
}

/// Without what is about questions.
fn ideas(rows: Vec<ToFetch>) -> Vec<Wanted> {
    let rows = rows.into_iter().filter(|it| it.window.is_some());
    rows.map(|it| it.fetch).collect()
}

#[test]
fn each_open_idea_says_what_to_fetch_and_when() {
    let mut campaign = cascade();
    let runs = [known(1, 0, 60)];
    let found = rows(&campaign, &runs);
    let around = window(at(26), at(49));
    let before = Compare {
        run: RunId(1),
        window: window(at(3), at(26)),
    };
    for row in &found[..2] {
        assert_eq!(row.window, Some(around));
        assert_eq!(row.compare, Some(before.clone()));
    }
    let both = [
        text("Metrics of the pool"),
        text("The locks of the database"),
    ];
    assert_eq!(ideas(found.clone()), both);
    // What a person asked, without a time.
    assert_eq!(found[2].fetch, text("Which release was it?"));
    assert_eq!(found.len(), 3);

    // Accepted, the row is the same, and ruled out or confirmed it is gone.
    campaign.accept(&person(ANA), &[1]).unwrap();
    assert_eq!(ideas(rows(&campaign, &runs)), both);
    let no = Verdict::RuledOut {
        reason: "No locks.".to_owned(),
    };
    let ops = vec![verdict(20, no), verdict(3, Verdict::Confirmed)];
    campaign.try_do(&person(ANA), ops).unwrap();
    assert_eq!(ideas(rows(&campaign, &runs)), []);
}

#[test]
fn an_early_symptom_compares_with_the_baseline() {
    let campaign = cascade();
    let mut runs = vec![known(1, 28, 60), known(2, -1000, -900)];
    assert_eq!(rows(&campaign, &runs)[0].compare, None);
    runs[1].is_baseline = true;
    let row = &rows(&campaign, &runs)[0];
    assert_eq!(row.window, Some(window(at(28), at(49))));
    let same_part = Compare {
        run: RunId(2),
        window: window(at(-1000), at(-979)),
    };
    assert_eq!(row.compare, Some(same_part));
}

#[test]
fn the_same_thing_in_the_same_run_is_one_row() {
    let mut campaign = cascade();
    let ops = vec![
        named(8, "Checkout is slow", failing(1, 50, 52)),
        named(9, "Too few workers", idea("metrics of the pool ")),
        link(9, 9, 8, LinkKind::Causes),
    ];
    campaign.try_do(&person(ANA), ops).unwrap();
    let found = rows(&campaign, &[known(1, 0, 60)]);
    assert_eq!(found[0].fetch, text("Metrics of the pool"));
    assert_eq!(found[0].why.len(), 2);
    assert_eq!(found[0].window, Some(window(at(26), at(57))));
}

#[test]
fn metrics_that_cover_all_of_the_time_are_named() {
    let campaign = cascade();
    let mut run = known(1, 0, 60);
    run.metrics = vec![
        (FileId(1), window(at(0), at(35))),
        (FileId(2), window(at(0), at(60))),
    ];
    assert_eq!(rows(&campaign, &[run])[0].already_here, [FileId(2)]);
}

#[test]
fn a_symptom_without_an_idea_needs_metrics_and_a_run_its_log() {
    let mut campaign = Campaign::default();
    let ops = vec![add_problem(1), named(1, "Login fails", failing(1, 31, 44))];
    campaign.try_do(&person(ANA), ops).unwrap();
    let mut run = known(1, 0, 60);
    run.has_log = false;
    let fetch = |run: &KnownRun| {
        let found = rows(&campaign, std::slice::from_ref(run));
        found.into_iter().map(|it| it.fetch).collect::<Vec<_>>()
    };
    let found = fetch(&run);
    assert!(found.contains(&Wanted::ServerMetrics) && found.contains(&Wanted::LoadGeneratorLog));
    run.metrics = vec![(FileId(1), window(at(0), at(60)))];
    run.has_log = true;
    assert_eq!(fetch(&run), []);

    // An idea that was ruled out explains nothing.
    let no = Verdict::RuledOut {
        reason: "It was fast.".to_owned(),
    };
    let ops = vec![
        named(4, "The network is slow", idea("A trace")),
        link(4, 4, 1, LinkKind::Causes),
        verdict(4, no),
    ];
    campaign.try_do(&person(ANA), ops).unwrap();
    let found = rows(&campaign, &[known(1, 0, 60)]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].fetch, Wanted::ServerMetrics);
}

#[test]
fn a_private_idea_is_only_a_reason_for_its_owner() {
    let mut campaign = cascade();
    let own = named(30, "A guess", idea("The heap"));
    let Op::AddNode {
        id, home, content, ..
    } = own
    else {
        unreachable!("it adds a card");
    };
    let own = Op::AddNode {
        id,
        home,
        level: Some(Level::Private),
        content,
    };
    campaign.try_do(&person(ANA), vec![own]).unwrap();
    let of = |user| {
        let board = visible_to(&campaign.board, Viewer::Team(user));
        let found = to_fetch(&board, &[known(1, 0, 60)]);
        found.iter().any(|it| it.fetch == text("The heap"))
    };
    assert!(of(ANA) && !of(BEN));
}
