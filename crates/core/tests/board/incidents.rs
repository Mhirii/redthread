//! Incidents that become cards. The runs here are made by hand.

use std::collections::BTreeMap;

use proptest::prelude::*;
use redthread_core::*;

use crate::help::*;
use crate::properties::{steps, walk};

const RUN: RunId = RunId(1);
/// The thread group, and a user action with two requests.
const GROUP: ElementId = ElementId(10);
pub const LOGIN: ElementId = ElementId(11);
pub const SESSION: ElementId = ElementId(12);
pub const PAGE: ElementId = ElementId(13);
pub const ACCOUNT: ElementId = ElementId(14);
pub const ME: ElementId = ElementId(15);

pub fn words() -> IncidentWords {
    IncidentWords {
        fails: "{name} fails".to_owned(),
        more_fail: "{name} and {count} more fail".to_owned(),
        slow: "{name} is slow".to_owned(),
        more_slow: "{name} and {count} more are slow".to_owned(),
        fewer: "{name} sends less".to_owned(),
        more_fewer: "{name} and {count} more send less".to_owned(),
        error_rate: "errors".to_owned(),
        average: "average".to_owned(),
        percentile: "p{percent}".to_owned(),
        throughput: "requests per user".to_owned(),
        came_back: "It came back".to_owned(),
        is_gone: "It is gone".to_owned(),
        out_of_memory: "Out of memory".to_owned(),
        out_of_ports: "Out of ports".to_owned(),
        lost_remote: "Lost".to_owned(),
        from_log: "The log".to_owned(),
        hypotheses: HypothesisWords {
            gives_up: guess("Gives up", "{name} took {seconds} s"),
            no_room: guess("No room", "{count} of {all}: {code}"),
            refuses: guess("Refuses", "{count} of {all}: {code}"),
            gateway: guess("Gateway", "{count} of {all}: {code}"),
            overloaded: guess("Overloaded", "{count} of {all}: {code}"),
            full: FullWords {
                title: "{name} may be full".to_owned(),
                before: "{name} at {value}, {seconds} s before".to_owned(),
                at_once: "{name} at {value}, at the same time".to_owned(),
                settles: "How to know".to_owned(),
            },
            clues: ClueWords {
                limit: guess("Something is full", "{users} to {most} users: {count}"),
                generator: guess("Load generator", "{share}% from {name}, {all}% of all"),
                file: "file {number}".to_owned(),
                job: guess("A job", "{times} times, every {seconds} s"),
                regular_failures: guess(
                    "A job fails it",
                    "{name}: {times} times, every {minutes} min",
                ),
                fills: guess("Fills up", "{name}: {from} to {to}"),
            },
        },
    }
}

fn guess(title: &str, seen: &str) -> GuessWords {
    GuessWords {
        title: title.to_owned(),
        seen: seen.to_owned(),
        settles: "How to know".to_owned(),
    }
}

pub fn element(id: ElementId, parent: Option<ElementId>, name: &str) -> ScriptElement {
    let is_user_action = name.starts_with('T');
    ScriptElement {
        id,
        parent,
        kind: match (parent, is_user_action) {
            (None, _) => ElementKind::ThreadGroup,
            (_, true) => ElementKind::Transaction {
                parent_sample: false,
            },
            _ => ElementKind::Sampler,
        },
        name: name.to_owned(),
        enabled: true,
        is_user_action,
    }
}

pub fn script() -> Vec<ScriptElement> {
    vec![
        element(GROUP, None, "Shoppers"),
        element(LOGIN, Some(GROUP), "T01_Login"),
        element(SESSION, Some(LOGIN), "POST /api/session"),
        element(PAGE, Some(LOGIN), "GET /login"),
        element(ACCOUNT, Some(GROUP), "T02_My account"),
        element(ME, Some(ACCOUNT), "GET /api/me"),
    ]
}

pub fn share(percent: u32) -> Amount {
    Amount::Share {
        ratio: Ratio::new(percent * 10_000).unwrap(),
    }
}

pub fn millis(millis: u64) -> Amount {
    Amount::Time {
        millis: Millis(millis),
    }
}

fn sign(id: ElementId, measure: Measure, normal: Amount, worst: Amount) -> Sign {
    Sign {
        of: SampleOf::Element(id),
        measure,
        window: window(100, 200),
        normal,
        worst,
        whole_level: false,
        whole_test: false,
    }
}

pub fn fails(id: ElementId) -> Sign {
    sign(id, Measure::Errors, share(0), share(40))
}

pub fn slow(id: ElementId) -> Sign {
    let p90 = Measure::Percentile(Percentile::P90);
    sign(id, p90, millis(200), millis(900))
}

pub fn incident(signs: Vec<Sign>, window: TimeWindow) -> Incident {
    Incident {
        signal: signs.iter().map(|it| it.measure.signal()).min().unwrap(),
        course: Course::Burst,
        breaks: Breaks::Nothing,
        window,
        ramp: None,
        phases: vec![1],
        signs,
        consequences: BTreeMap::new(),
        began: None,
        samples: 12,
        timeouts: Vec::new(),
        codes: Vec::new(),
    }
}

pub fn figures(id: ElementId, failures: u64, p90: u64) -> Figures {
    Figures {
        of: SampleOf::Element(id),
        kind: SampleKind::Request,
        samples: 100,
        failures,
        consequences: 0,
        total: Millis(10_000),
        length: Millis(60_000),
        percentiles: [(Percentile::P90, Millis(p90))].into(),
    }
}

pub fn findings(incidents: Vec<Incident>) -> Findings {
    let phase = |kind, start, end| Phase {
        kind,
        window: window(start, end),
        users: 10,
    };
    Findings {
        run: RUN,
        phases: vec![
            phase(PhaseKind::RampUp, 0, 100),
            phase(PhaseKind::Steady, 100, 1000),
        ],
        incidents,
        skipped: Vec::new(),
        runs: vec![RunFigures {
            run: RUN,
            elements: script(),
            figures: vec![figures(SESSION, 10, 300)],
        }],
        beside: Beside::default(),
    }
}

pub fn login() -> Findings {
    findings(vec![incident(vec![fails(SESSION)], window(100, 200))])
}

/// A campaign with the incidents that have a card.
#[derive(Clone, Default)]
struct Desk {
    campaign: Campaign,
    known: Vec<IncidentCard>,
    ids: u128,
}

impl Desk {
    fn new_cards(&mut self, user: UserId, findings: &Findings) -> NewCards {
        let new_id = || {
            self.ids += 1;
            10_000 + self.ids
        };
        let Campaign { board, log, .. } = &self.campaign;
        cards_for_incidents(board, user, findings, &self.known, log, &words(), new_id)
    }

    /// As `service` does. `None` when there was nothing to add.
    fn click(&mut self, user: UserId, findings: &Findings) -> Option<BatchId> {
        let new = self.new_cards(user, findings);
        if new.ops.is_empty() {
            assert_eq!(new.cards, []);
            return None;
        }
        for card in new.cards {
            self.known.retain(|it| it.card != card.card);
            self.known.push(card);
        }
        let done = self.campaign.try_do(&algorithm(Some(user)), new.ops);
        Some(done.unwrap())
    }

    fn does(&mut self, user: UserId, op: Op) -> BatchId {
        self.campaign.try_do(&person(user), vec![op]).unwrap()
    }

    fn cards(&self) -> Vec<&Node> {
        self.campaign.board.nodes().values().collect()
    }

    fn only(&self) -> &Node {
        let [card] = self.cards()[..] else {
            panic!("not one card: {:?}", self.cards());
        };
        card
    }
}

/// What a symptom holds.
struct Held<'a> {
    measured: &'a Measured,
    consequences: &'a [Consequence],
    phases: &'a [SymptomPhase],
    affected: &'a [String],
}

fn held(node: &Node) -> Held<'_> {
    let NodeKind::Symptom {
        measured: Some(measured),
        consequences,
        phases,
        affected,
        ..
    } = &node.content.kind
    else {
        panic!("not a symptom: {node:?}");
    };
    Held {
        measured,
        consequences,
        phases,
        affected,
    }
}

#[test]
fn a_card_says_when_a_limit_was_broken_during_the_whole_test() {
    let mut found = login();
    let limit = Measure::Limit(Limit::ErrorRate(Ratio::new(10_000).unwrap()));
    let mut always = sign(LOGIN, limit, share(1), share(40));
    always.whole_test = true;
    found.incidents[0].signs = vec![always.clone()];
    found.incidents[0].signal = Signal::Sla;
    let number = |found: &Findings| {
        let mut desk = Desk::default();
        desk.click(ANA, found).unwrap();
        let NodeKind::Symptom { measured, .. } = desk.only().content.kind.clone() else {
            panic!("not a symptom");
        };
        measured.unwrap()
    };
    let whole = |found: &Findings| {
        let mut desk = Desk::default();
        desk.click(ANA, found).unwrap();
        let NodeKind::Symptom { time, .. } = desk.only().content.kind else {
            panic!("not a symptom");
        };
        time.unwrap().whole_test
    };
    assert!(whole(&found));
    // A burst in it has its own time.
    found.incidents[0].window = window(120, 130);
    assert!(!whole(&found));
    // A limit is never what is usual, even when nothing else was measured.
    let only = number(&found);
    assert_eq!((only.limit, only.normal), (Some(share(1)), None));
    // Its own value goes before that of the whole test, whichever of the two is its signal.
    let mut burst = sign(LOGIN, Measure::Errors, share(1), share(90));
    burst.window = found.incidents[0].window;
    found.incidents[0].signs.insert(0, burst);
    found.incidents[0].signal = Signal::Errors;
    assert_eq!(number(&found).value, share(90));
    found.incidents[0].signal = Signal::Sla;
    assert_eq!(number(&found).value, share(90));
}

#[test]
fn a_failed_login_is_one_card_with_what_failed_because_of_it() {
    let mut found = login();
    found.incidents[0].consequences = [(ME, 7), (LOGIN, 12), (ACCOUNT, 7)].into();
    let mut desk = Desk::default();
    desk.click(ANA, &found).unwrap();

    let card = desk.only();
    assert_eq!(card.content.title, "Login fails");
    assert_eq!(card.visibility, Visibility::Internal);
    assert_eq!(card.added.by, algorithm(Some(ANA)));
    let NodeKind::Symptom { run, time, .. } = card.content.kind else {
        panic!("not a symptom");
    };
    let data = ObservedTime {
        window: window(100, 200),
        source: TimeSource::Data,
        whole_test: false,
    };
    assert_eq!((run, time), (RUN, Some(data)));
    let held = held(card);
    let failed = held.consequences.iter();
    let failed: Vec<_> = failed
        .map(|it| (it.name.as_str(), it.failed_samples, it.skipped_samples))
        .collect();
    let expected = [
        ("T01_Login", 12, 0),
        ("T02_My account", 7, 0),
        ("GET /api/me", 7, 0),
    ];
    assert_eq!(failed, expected);
    assert_eq!(held.affected, ["POST /api/session"]);
    let steady = SymptomPhase {
        kind: PhaseKind::Steady,
        window: window(100, 1000),
    };
    assert_eq!(held.phases, [steady]);
    assert_eq!(
        *held.measured,
        Measured {
            metric: "errors".to_owned(),
            value: share(40),
            limit: None,
            per_run: vec![(RUN, share(10))],
            without_consequences: None,
            normal: Some(share(0)),
        }
    );

    // In a problem of its own, without a place, and nothing else.
    let board = &desk.campaign.board;
    let problems: Vec<_> = board.problems().values().collect();
    let [problem] = problems[..] else {
        panic!("not one problem");
    };
    assert_eq!(
        (problem.name.text.as_str(), problem.place),
        ("Login fails", None)
    );
    let home = Home {
        problem: problem.id,
        place: None,
    };
    assert_eq!(card.home, Some(home));
    assert!(board.links().is_empty() && board.proposals().is_empty());
}

#[test]
fn forty_slow_requests_are_one_card_with_forty_names() {
    let mut found = findings(Vec::new());
    let mut signs = Vec::new();
    for number in 0..40 {
        let id = ElementId(100 + number);
        let name = format!("GET /{number}");
        found.runs[0].elements.push(element(id, Some(GROUP), &name));
        signs.push(slow(id));
    }
    // One of them twice, with another number.
    let average = Measure::Limit(Limit::Average(Millis(500)));
    signs.push(sign(ElementId(100), average, millis(500), millis(700)));
    found.incidents = vec![incident(signs, window(100, 200))];
    let mut desk = Desk::default();
    desk.click(ANA, &found).unwrap();

    let card = desk.only();
    assert_eq!(card.content.title, "GET /0 and 39 more are slow");
    let names: Vec<String> = (0..40).map(|number| format!("GET /{number}")).collect();
    assert_eq!(held(card).affected, names);
    // The one with a broken limit counts most.
    let measured = held(card).measured;
    assert_eq!(
        (measured.metric.as_str(), measured.value, measured.limit),
        ("average", millis(700), Some(millis(500)))
    );
    assert_eq!(measured.normal, None);
}

#[test]
fn a_broken_limit_stands_beside_the_rate_without_explained_failures() {
    let limit = Limit::ErrorRate(Ratio::new(10_000).unwrap());
    let broken = sign(SESSION, Measure::Limit(limit), share(1), share(60));
    let mut found = findings(vec![incident(
        vec![fails(SESSION), broken],
        window(100, 200),
    )]);
    found.incidents[0].consequences = [(SESSION, 7)].into();
    let mut desk = Desk::default();
    desk.click(ANA, &found).unwrap();
    let measured = held(desk.only()).measured;
    assert_eq!(
        (measured.value, measured.limit, measured.normal),
        (share(60), Some(share(1)), None)
    );
    assert_eq!(measured.without_consequences, Some(share(40)));
}

#[test]
fn a_rate_over_another_window_is_not_one_without_explained_failures() {
    let limit = Limit::ErrorRate(Ratio::new(10_000).unwrap());
    // The error sign says 40%. The limit was measured over a longer or a shorter time.
    for (worst, later) in [
        (30, vec![]),
        (60, vec![]),
        (60, vec![(LOGIN, 7)]),
        (30, vec![(SESSION, 7)]),
    ] {
        let broken = sign(SESSION, Measure::Limit(limit), share(1), share(worst));
        let mut found = findings(vec![incident(
            vec![fails(SESSION), broken],
            window(100, 200),
        )]);
        found.incidents[0].consequences = later.into_iter().collect();
        let mut desk = Desk::default();
        desk.click(ANA, &found).unwrap();
        let measured = held(desk.only()).measured;
        assert_eq!(measured.value, share(worst));
        assert_eq!(measured.without_consequences, None);
    }
}

#[test]
fn the_small_line_has_every_analyzed_run_by_name() {
    let mut found = findings(vec![incident(vec![slow(SESSION)], window(100, 200))]);
    // Another script, so other IDs.
    let mut other = script();
    for one in &mut other {
        one.id.0 += 1000;
        one.parent = one.parent.map(|id| ElementId(id.0 + 1000));
    }
    let session = ElementId(SESSION.0 + 1000);
    let before = RunFigures {
        run: RunId(7),
        elements: other.clone(),
        figures: vec![figures(session, 0, 250)],
    };
    let without_it = RunFigures {
        run: RunId(8),
        elements: other,
        figures: Vec::new(),
    };
    found.runs.insert(0, before);
    found.runs.push(without_it);
    let mut desk = Desk::default();
    desk.click(ANA, &found).unwrap();
    let measured = held(desk.only()).measured;
    assert_eq!(measured.metric, "p90");
    assert_eq!(
        measured.per_run,
        [(RunId(7), millis(250)), (RUN, millis(300))]
    );
}

#[test]
fn what_never_ran_counts_when_only_one_incident_explains_it() {
    let mut found = login();
    let skipped = |because_of| Skipped {
        element: ME,
        because_of,
        times: 9,
    };
    found.skipped = vec![skipped(SESSION), skipped(PAGE)];
    let mut desk = Desk::default();
    desk.click(ANA, &found).unwrap();
    let [only] = held(desk.only()).consequences else {
        panic!("not one consequence");
    };
    assert_eq!(
        (
            only.name.as_str(),
            only.failed_samples,
            only.skipped_samples
        ),
        ("GET /api/me", 0, 9)
    );

    let again = incident(vec![fails(SESSION)], window(500, 600));
    found.incidents.push(again);
    let mut desk = Desk::default();
    desk.click(ANA, &found).unwrap();
    for card in desk.cards() {
        assert_eq!(held(card).consequences, []);
    }
}

#[test]
fn a_result_without_a_script_goes_by_its_labels() {
    let mut found = login();
    let label = SampleOf::Label("Pay".to_owned());
    found.incidents[0].signs[0].of = label.clone();
    found.runs[0].elements.clear();
    found.runs[0].figures[0].of = label;
    let mut desk = Desk::default();
    desk.click(ANA, &found).unwrap();
    let card = desk.only();
    assert_eq!(card.content.title, "Pay fails");
    assert_eq!(held(card).affected, ["Pay"]);
    assert_eq!(held(card).measured.per_run, [(RUN, share(10))]);
    assert_eq!(desk.click(ANA, &found), None);
}

#[test]
fn long_names_are_shortened() {
    let mut found = login();
    let long = "ü".repeat(3000);
    found.incidents[0].consequences = [(ME, 1)].into();
    for one in &mut found.runs[0].elements {
        one.name.push_str(&long);
    }
    let mut desk = Desk::default();
    desk.click(ANA, &found).unwrap();
    let card = desk.only();
    assert!(card.content.title.starts_with("Login"));
    assert!(card.content.title.ends_with("ü… fails"));
    let names = [&held(card).affected[0], &held(card).consequences[0].name];
    for name in names {
        assert_eq!(name.chars().count(), SHORT_TEXT_CHARS);
        assert!(name.ends_with('…'));
    }
    // The whole name still tells which one it is.
    assert_eq!(desk.click(ANA, &found), None);
}

#[test]
fn a_second_click_only_adds_what_is_new() {
    let mut desk = Desk::default();
    let mut found = login();
    desk.click(ANA, &found).unwrap();
    let (before, log) = (desk.campaign.board.clone(), desk.campaign.log.len());
    assert_eq!(desk.click(ANA, &found), None);
    assert_eq!(desk.click(BEN, &found), None);
    assert_eq!(desk.campaign.board, before);
    assert_eq!(desk.campaign.log.len(), log);

    // New limits: other times and numbers for the old one, and two new ones.
    found.incidents[0].window = window(150, 260);
    found.incidents[0].signs[0].worst = share(90);
    let later = incident(vec![fails(SESSION)], window(500, 600));
    let other = incident(vec![slow(SESSION)], window(100, 200));
    found.incidents.extend([later, other]);
    desk.click(BEN, &found).unwrap();
    assert_eq!(desk.cards().len(), 3);
    for (id, card) in before.nodes() {
        assert_eq!(desk.campaign.board.nodes()[id], *card);
    }
    for (id, problem) in before.problems() {
        assert_eq!(desk.campaign.board.problems()[id], *problem);
    }
    // The later one is about the same request and signal, so it is in the same problem.
    assert_eq!(desk.campaign.board.problems().len(), 2);
    assert_eq!(desk.click(ANA, &found), None);
}

#[test]
fn an_incident_belongs_to_the_card_it_shares_the_most_time_with() {
    let mut desk = Desk::default();
    let early = incident(vec![fails(SESSION)], window(100, 200));
    let late = incident(vec![fails(SESSION)], window(300, 400));
    desk.click(ANA, &findings(vec![early, late])).unwrap();
    let late = desk.known[1].card;
    assert_eq!(desk.known[1].window, window(300, 400));
    desk.does(ANA, Op::RemoveNode { id: late });
    // Mostly the removed one, so it stays away.
    let joined = |start, end| findings(vec![incident(vec![fails(SESSION)], window(start, end))]);
    assert_eq!(desk.click(ANA, &joined(190, 400)), None);
    // None of them: it only starts when the other ends.
    assert!(desk.click(ANA, &joined(200, 300)).is_some());
}

#[test]
fn one_undo_takes_everything_back_and_the_next_click_brings_it_again() {
    let mut desk = Desk::default();
    let slow = incident(vec![slow(ME)], window(100, 200));
    let mut found = login();
    found.incidents.push(slow);
    let click = desk.click(ANA, &found).unwrap();
    let before: Vec<NodeId> = desk.cards().iter().map(|it| it.id).collect();
    assert_eq!(before.len(), 2);
    assert_eq!(next_undo(&desk.campaign.log, ANA), Some(click));
    assert_eq!(next_undo(&desk.campaign.log, BEN), None);
    let undone = desk.campaign.undo(ANA, click).unwrap();
    let board = &desk.campaign.board;
    assert!(board.nodes().is_empty() && board.problems().is_empty());

    // Someone else brings them back, and then the first person can't add them twice.
    desk.click(BEN, &found).unwrap();
    let after: Vec<NodeId> = desk.cards().iter().map(|it| it.id).collect();
    assert_eq!(after, before);
    assert!(desk.campaign.undo(ANA, undone).is_err());
    assert_eq!(desk.click(ANA, &found), None);
    assert_eq!(desk.campaign.replayed(), desk.campaign.board);
}

#[test]
fn a_card_that_a_person_removed_stays_away() {
    let mut desk = Desk::default();
    let found = login();
    desk.click(ANA, &found).unwrap();
    let id = desk.only().id;
    let removed = desk.does(BEN, Op::RemoveNode { id });
    assert_eq!(desk.click(ANA, &found), None);
    // Undone, it is there again. Done again, it is away again.
    let undone = desk.campaign.undo(BEN, removed).unwrap();
    assert_eq!(desk.click(ANA, &found), None);
    assert_eq!(desk.only().id, id);
    desk.campaign.undo(BEN, undone).unwrap();
    assert_eq!(desk.click(ANA, &found), None);
    assert_eq!(desk.cards(), Vec::<&Node>::new());
}

#[test]
fn a_card_that_came_back_and_was_then_removed_stays_away() {
    let mut desk = Desk::default();
    let found = login();
    let click = desk.click(ANA, &found).unwrap();
    desk.campaign.undo(ANA, click).unwrap();
    desk.click(ANA, &found).unwrap();
    let id = desk.only().id;
    desk.does(ANA, Op::RemoveNode { id });
    assert_eq!(desk.click(ANA, &found), None);
}

#[test]
fn one_undone_card_comes_back_once_when_it_became_two_incidents() {
    let mut desk = Desk::default();
    let click = desk.click(ANA, &login()).unwrap();
    desk.campaign.undo(ANA, click).unwrap();
    let half = |start, end| incident(vec![fails(SESSION)], window(start, end));
    let found = findings(vec![half(100, 150), half(150, 200)]);
    desk.click(ANA, &found).unwrap();
    assert_eq!(desk.cards().len(), 2);
    assert_eq!(desk.click(ANA, &found), None);
}

fn homes(desk: &Desk) -> Vec<ProblemId> {
    let cards = desk.cards();
    cards.iter().map(|it| it.home.unwrap().problem).collect()
}

#[test]
fn the_same_trouble_in_another_run_joins_its_problem_if_the_person_sees_it() {
    let mut other_run = login();
    other_run.run = RunId(2);
    other_run.runs[0].run = RunId(2);

    let mut desk = Desk::default();
    desk.click(ANA, &login()).unwrap();
    let id = desk.only().id;
    let mut shared = desk.clone();
    shared.click(BEN, &other_run).unwrap();
    let [one, other] = homes(&shared)[..] else {
        panic!("not two cards");
    };
    assert_eq!(one, other);

    // Ana hides hers. Ben then hears nothing of it, and gets a problem of his own.
    let item = ItemId::Node(id);
    let hide = Op::SetLevel {
        item,
        level: Level::Private,
    };
    desk.does(ANA, hide);
    let mut own = desk.clone();
    own.click(BEN, &other_run).unwrap();
    let [one, other] = homes(&own)[..] else {
        panic!("not two cards");
    };
    assert_ne!(one, other);
    // Ana still sees it.
    desk.click(ANA, &other_run).unwrap();
    let [one, other] = homes(&desk)[..] else {
        panic!("not two cards");
    };
    assert_eq!(one, other);
}

/// A run with the same user actions in two scenarios, numbered in two ways.
fn two_scenarios(run: u128) -> Findings {
    let mut found = findings(Vec::new());
    let admins = ElementId(20);
    found.run = RunId(run);
    found.runs[0].run = RunId(run);
    let elements = &mut found.runs[0].elements;
    elements.push(element(admins, None, "Admins"));
    for (id, parent, name) in [
        (21, admins, "S04-03 - Login"),
        (22, ElementId(21), "POST /admin/session"),
        (23, admins, "S04-04 - Search"),
        (24, ElementId(23), "GET /search"),
    ] {
        let mut one = element(ElementId(id), Some(parent), name);
        one.is_user_action = name.starts_with('S');
        elements.push(one);
    }
    found
}

fn slow_in(run: u128, elements: &[ElementId]) -> Findings {
    let mut found = two_scenarios(run);
    let incidents = elements.iter();
    let incidents = incidents.map(|id| incident(vec![slow(*id)], window(100, 200)));
    found.incidents = incidents.collect();
    found
}

#[test]
fn the_same_action_in_two_scenarios_is_one_problem() {
    let mut desk = Desk::default();
    desk.click(ANA, &slow_in(1, &[SESSION, ElementId(22)]));
    let homes_of = homes(&desk);
    assert_eq!(homes_of.len(), 2, "each keeps its own card");
    assert_eq!(homes_of[0], homes_of[1]);
    assert_eq!(desk.campaign.board.problems().len(), 1);

    // Another action has a problem of its own.
    let mut desk = Desk::default();
    desk.click(ANA, &slow_in(1, &[SESSION, ElementId(24)]));
    assert_eq!(desk.campaign.board.problems().len(), 2);
}

#[test]
fn a_later_run_finds_the_problem_from_the_other_scenario_too() {
    let mut desk = Desk::default();
    desk.click(ANA, &slow_in(1, &[SESSION]));
    for (run, element) in [(2, SESSION), (3, ElementId(22)), (4, ElementId(21))] {
        let mut found = slow_in(run, &[element]);
        // As `service` gives them: every analyzed run.
        found.runs.push(two_scenarios(1).runs.remove(0));
        desk.click(ANA, &found);
    }
    assert_eq!(homes(&desk).len(), 4);
    assert_eq!(desk.campaign.board.problems().len(), 1);
}

#[test]
fn a_number_in_front_of_a_name_is_left_out() {
    for (name, title) in [
        ("T01_Login", "Login is slow"),
        ("S02_03_Login", "Login is slow"),
        ("S04-03 - Login", "Login is slow"),
        ("03. Login", "Login is slow"),
        ("03 Login", "Login is slow"),
        ("S2 Login", "Login is slow"),
        ("2 factors", "2 factors is slow"),
        ("2FA", "2FA is slow"),
        ("GET /page/2", "GET /page/2 is slow"),
        ("T01_02", "T01_02 is slow"),
    ] {
        let mut found = findings(vec![incident(vec![slow(ACCOUNT)], window(100, 200))]);
        let mut elements = found.runs[0].elements.iter_mut();
        let account = elements.find(|it| it.id == ACCOUNT).unwrap();
        account.name = name.to_owned();
        let mut desk = Desk::default();
        desk.click(ANA, &found);
        assert_eq!(desk.only().content.title, title);
    }
}

/// Some of these incidents, at times that overlap here and there.
pub fn any_findings() -> impl Strategy<Value = Findings> {
    let subject = prop::sample::select(vec![LOGIN, SESSION, PAGE, ME]);
    let one = (subject, any::<bool>(), 0..20_i64, 1..10_i64);
    let one = one.prop_map(|(id, is_slow, start, length)| {
        let sign = if is_slow { slow(id) } else { fails(id) };
        incident(vec![sign], window(start * 10, (start + length) * 10))
    });
    prop::collection::vec(one, 0..8).prop_map(findings)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// On any board, by anyone: nothing that is there changes, and nothing comes twice.
    #[test]
    fn a_click_only_adds_and_a_second_one_does_nothing(
        steps in steps(),
        first in any_findings(),
        second in any_findings(),
    ) {
        let campaign = walk(&steps, |_, _| ());
        let mut desk = Desk { campaign, ..Desk::default() };
        for (user, findings) in [(ANA, first), (BEN, second)] {
            let before = desk.campaign.board.clone();
            desk.click(user, &findings);
            let after = desk.campaign.board.clone();
            for (id, node) in before.nodes() {
                prop_assert_eq!(&after.nodes()[id], node);
            }
            for (id, problem) in before.problems() {
                prop_assert_eq!(&after.problems()[id], problem);
            }
            prop_assert_eq!(before.links(), after.links());
            for other in [ANA, BEN] {
                prop_assert_eq!(desk.click(other, &findings), None);
            }
            prop_assert_eq!(&desk.campaign.board, &after);
            prop_assert_eq!(&desk.campaign.replayed(), &after);
        }
    }
}
