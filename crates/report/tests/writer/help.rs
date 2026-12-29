//! A small campaign: a baseline, and a load test in which the login fails.

use std::collections::{BTreeMap, BTreeSet};

use jiff::tz::TimeZone;
use redthread_core::*;
use redthread_report::{Facts, Report, ReportRun, Sight, Words, markdown, updates, write};

pub const ANA: UserId = UserId(1);
/// 3 March 2026, 09:00 UTC.
pub const START: i64 = 1_772_528_400_000;
pub const BASELINE: RunId = RunId(1);
pub const LOAD: RunId = RunId(2);

pub const SYMPTOM: u128 = 10;
pub const IDEA: u128 = 11;
pub const CAUSE: u128 = 12;
pub const FIX: u128 = 13;

pub const LOGIN: ElementId = ElementId(101);
pub const POST: ElementId = ElementId(102);
pub const PAY: ElementId = ElementId(103);
pub const PAY_POST: ElementId = ElementId(104);
const RARE: ElementId = ElementId(105);

pub fn words() -> Words {
    serde_json::from_str(include_str!("../../../../web/src/text/en.json")).unwrap()
}

pub fn window(from: i64, to: i64) -> TimeWindow {
    let at = |minute| Timestamp::from_millis(START + minute * 60_000);
    TimeWindow::new(at(from), at(to)).unwrap()
}

pub fn share(millionths: u32) -> Amount {
    Amount::Share {
        ratio: Ratio::new(millionths).unwrap(),
    }
}

pub fn time(millis: u64) -> Amount {
    Amount::Time {
        millis: Millis(millis),
    }
}

/// Boards are only made by changes, as in the app.
#[derive(Default)]
pub struct Desk {
    pub board: Board,
    batches: u128,
}

impl Desk {
    pub fn act(&mut self, ops: Vec<Op>) -> Result<(), OpError> {
        self.batches += 1;
        let batch = Batch {
            id: BatchId(self.batches),
            campaign: CampaignId(9),
            actor: Actor::Person { user: ANA },
            at: Timestamp::from_millis(START + i64::try_from(self.batches).unwrap()),
        };
        self.board = change(&self.board, &batch, Action::Do(ops))?.0;
        Ok(())
    }

    pub fn add(&mut self, id: u128, title: &str, body: &str, kind: NodeKind) {
        self.act(vec![add(id, title, body, kind, Level::Internal)])
            .unwrap();
    }

    pub fn publish(&mut self, item: ItemId) {
        self.act(vec![Op::Verify { item }, Op::Publish { item }])
            .unwrap();
    }

    /// Brings the report on the board up to date, as the server does. Gives what it wrote.
    pub fn update(&mut self, report: &Report, version: ReportVersion) -> Vec<Op> {
        let ops = updates(report, version, &self.board);
        if ops.is_empty() {
            return ops;
        }
        self.batches += 1;
        let batch = Batch {
            id: BatchId(self.batches),
            campaign: CampaignId(9),
            actor: Actor::Algorithm {
                name: "report".to_owned(),
                version: "1".to_owned(),
                started_by: Some(ANA),
            },
            at: Timestamp::from_millis(START + i64::try_from(self.batches).unwrap()),
        };
        let action = Action::Do(ops.clone());
        self.board = change(&self.board, &batch, action).unwrap().0;
        ops
    }

    /// As the threads of the board would be. They are made up here.
    pub fn sight(&self, version: ReportVersion, threads: &[(u128, u128, u32)]) -> Sight {
        let mut sight = Sight::new(&self.board, version);
        let thread = |&(cause, effect, step)| Thread {
            cause: NodeId(cause),
            effect: NodeId(effect),
            step,
        };
        sight.threads = threads.iter().map(thread).collect();
        sight
    }
}

pub fn problem() -> Op {
    Op::AddProblem {
        id: ProblemId(1),
        name: "Login".to_owned(),
        place: None,
    }
}

pub fn add(id: u128, title: &str, body: &str, kind: NodeKind, level: Level) -> Op {
    Op::AddNode {
        id: NodeId(id),
        home: Some(Home {
            problem: ProblemId(1),
            place: None,
        }),
        level: Some(level),
        content: NodeContent {
            title: title.to_owned(),
            body: body.to_owned(),
            kind,
            by_person: BTreeSet::new(),
        },
    }
}

pub fn link(id: u128, from: u128, to: u128, kind: LinkKind) -> Op {
    Op::AddLink {
        id: LinkId(id),
        from: NodeId(from),
        to: NodeId(to),
        level: Level::Internal,
        content: LinkContent {
            kind,
            rationale: String::new(),
            rationale_by: Filled::Person,
            side_by: Filled::Person,
        },
    }
}

pub fn node(id: u128) -> ItemId {
    ItemId::Node(NodeId(id))
}

pub fn symptom(run: RunId, from: i64) -> NodeKind {
    NodeKind::Symptom {
        run,
        time: Some(ObservedTime {
            window: window(from, from + 5),
            source: TimeSource::Data,
            whole_test: false,
        }),
        measured: Some(Measured {
            metric: "errors".to_owned(),
            value: share(400_000),
            limit: Some(share(10_000)),
            per_run: Vec::new(),
            without_consequences: None,
            normal: None,
        }),
        consequences: Vec::new(),
        phases: Vec::new(),
        affected: vec!["POST /api/session".to_owned()],
        codes: Vec::new(),
        cut_off: None,
    }
}

pub fn hypothesis() -> NodeKind {
    NodeKind::Hypothesis {
        runs: [LOAD].into(),
        status: HypothesisStatus::Open,
        would_settle: String::new(),
        left_out: None,
    }
}

pub fn root_cause() -> NodeKind {
    NodeKind::RootCause {
        runs: [LOAD].into(),
        confirmed: None,
        left_out: None,
    }
}

pub fn recommendation() -> NodeKind {
    NodeKind::Recommendation {
        status: FixStatus::Open,
        effort: "2 days".to_owned(),
        values: vec![BeforeAfter {
            what: "Connections".to_owned(),
            before: "10".to_owned(),
            after: "50".to_owned(),
        }],
    }
}

pub const CHAIN: [(u128, u128, u32); 2] = [(IDEA, SYMPTOM, 0), (CAUSE, IDEA, 1)];

/// The login fails, because its pool is empty, because the index is missing. All of it confirmed.
pub fn login_cascade() -> Desk {
    let mut desk = Desk::default();
    desk.act(vec![problem()]).unwrap();
    desk.add(SYMPTOM, "Login fails", "", symptom(LOAD, 8));
    desk.add(
        IDEA,
        "The connection pool is exhausted",
        "Every login waits for a connection, and gives up after 5 s.",
        hypothesis(),
    );
    desk.add(
        CAUSE,
        "The index on sessions is missing",
        "Each login reads the whole table of sessions.\nIt grows with every login.",
        root_cause(),
    );
    desk.add(
        FIX,
        "Add the index",
        "Index `sessions.user_id`.",
        recommendation(),
    );
    desk.act(vec![
        link(1, IDEA, SYMPTOM, LinkKind::Causes),
        link(2, CAUSE, IDEA, LinkKind::Causes),
        link(3, FIX, CAUSE, LinkKind::Fixes),
        Op::SetHypothesis {
            id: NodeId(IDEA),
            verdict: Verdict::Confirmed,
        },
        confirm(true),
    ])
    .unwrap();
    desk
}

pub fn confirm(confirmed: bool) -> Op {
    Op::SetCause {
        id: NodeId(CAUSE),
        confirmed,
    }
}

fn figures(of: ElementId, kind: SampleKind, samples: u64, failures: u64, millis: u64) -> Figures {
    let slower = |by| Millis(millis * by / 10);
    Figures {
        of: SampleOf::Element(of),
        kind,
        samples,
        failures,
        consequences: 0,
        total: Millis(samples * millis),
        length: Millis(1_200_000),
        percentiles: [(Percentile::P90, slower(18)), (Percentile::P95, slower(22))].into(),
    }
}

fn phase(kind: PhaseKind, from: i64, to: i64) -> MeasuredPhase {
    MeasuredPhase {
        phase: Phase {
            kind,
            window: window(from, to),
            users: 200,
        },
        figures: Vec::new(),
    }
}

pub fn verdict(element: ElementId, limit: Limit, measured: Amount, outcome: Outcome) -> SlaVerdict {
    SlaVerdict {
        element,
        limit,
        run: LimitCheck {
            samples: 100,
            measured,
            outcome,
        },
        phases: Vec::new(),
    }
}

pub fn sign(of: ElementId, measure: Measure, normal: Amount, worst: Amount) -> Sign {
    Sign {
        of: SampleOf::Element(of),
        measure,
        window: window(8, 13),
        normal,
        worst,
        whole_level: false,
        whole_test: false,
    }
}

/// A user action that is slow, and has nothing to do with what fails.
pub fn slowness() -> Sign {
    let p90 = Measure::Percentile(Percentile::P90);
    sign(PAY, p90, time(900), time(9_000))
}

pub fn result(from: i64, failures: u64) -> AnalysisResult {
    use SampleKind::{Request, UserAction};
    let named = |id, names: &[&str]| NamedElement {
        id,
        names: names.iter().map(|name| (*name).to_owned()).collect(),
        is_transaction: names.len() == 2,
    };
    AnalysisResult {
        grouped_by: GroupedBy::Script,
        source: PhaseSource::Plan,
        phases: vec![
            phase(PhaseKind::RampUp, from, from + 5),
            phase(PhaseKind::Steady, from + 5, from + 20),
        ],
        edges: Edges::Guessed,
        guess: Vec::new(),
        left_out: Vec::new(),
        figures: vec![
            figures(LOGIN, UserAction, 1_500, failures, 900),
            figures(POST, Request, 1_500, failures, 850),
            figures(PAY, UserAction, 1_100, failures, 1_100),
            figures(PAY_POST, Request, 1_100, failures, 700),
            figures(RARE, UserAction, 12, 0, 2_000),
        ],
        own_failures: 0,
        own_failures_decide: false,
        main: None,
        judged: None,
        elements: vec![
            named(LOGIN, &["Shoppers", "Login"]),
            named(POST, &["Shoppers", "Login", "POST /api/session"]),
            named(PAY, &["Shoppers", "Pay"]),
            named(PAY_POST, &["Shoppers", "Pay", "POST /api/orders"]),
            named(RARE, &["Shoppers", "Delete the account"]),
        ],
        scenarios: Vec::new(),
        clues: Vec::new(),
        recorded: None,
        time_split: Vec::new(),
        load: None,
        capacity: None,
    }
}

pub fn limits() -> Slas {
    Slas {
        default: Limits {
            average: None,
            percentiles: [(Percentile::P90, Millis(2_000))].into(),
            error_rate: Some(Ratio::new(10_000).unwrap()),
        },
        overrides: BTreeMap::new(),
    }
}

/// Without limits, nothing is judged.
pub fn runs(with_limits: bool) -> Vec<ReportRun> {
    let mut baseline = result(0, 0);
    let mut load = result(24 * 60, 300);
    if with_limits {
        let errors = Limit::ErrorRate(Ratio::new(10_000).unwrap());
        let slow = Limit::Percentile(Percentile::P90, Millis(2_000));
        let judged = |verdicts, detected, against| {
            Some(Judged {
                verdicts: SlaVerdicts {
                    verdicts,
                    without_samples: Vec::new(),
                    unknown: Vec::new(),
                },
                detected,
                against,
            })
        };
        baseline.judged = judged(
            vec![
                verdict(LOGIN, errors, share(0), Outcome::Kept),
                verdict(PAY, slow, time(1_980), Outcome::Kept),
            ],
            Detected::default(),
            None,
        );
        let incident = Incident {
            signal: Signal::Errors,
            course: Course::Burst,
            breaks: Breaks::Run,
            window: window(24 * 60 + 8, 24 * 60 + 13),
            ramp: None,
            phases: vec![1],
            signs: vec![
                sign(POST, Measure::Errors, share(0), share(400_000)),
                sign(POST, Measure::Limit(errors), share(10_000), share(400_000)),
            ],
            // The first one is the user action around the second.
            consequences: [(PAY, 300), (PAY_POST, 300)].into(),
            began: Some(Began {
                request: POST,
                failures: 120,
                code: "503".to_owned(),
                message: "Service Unavailable".to_owned(),
                later: 300,
            }),
            samples: 300,
            timeouts: Vec::new(),
            codes: Vec::new(),
        };
        let note = Note {
            kind: NoteKind::RisesWithUsers,
            window: window(24 * 60, 24 * 60 + 5),
            users: 120,
            signs: vec![sign(
                PAY,
                Measure::Percentile(Percentile::P90),
                time(900),
                time(1_800),
            )],
        };
        let slower = |of, before, now| Difference {
            of: SampleOf::Element(of),
            kind: SampleKind::UserAction,
            measure: Measure::Percentile(Percentile::P90),
            phase: 1,
            before: time(before),
            now: time(now),
            is_better: now < before,
            moved_alone: None,
        };
        load.judged = judged(
            vec![
                verdict(LOGIN, errors, share(200_000), Outcome::Broken),
                verdict(PAY, errors, share(272_727), Outcome::Broken),
                verdict(PAY, slow, time(1_980), Outcome::Kept),
                verdict(RARE, slow, time(3_600), Outcome::TooFew),
            ],
            Detected {
                incidents: vec![incident],
                notes: vec![note],
            },
            Some(Compared {
                baseline: BASELINE,
                same_scripts: true,
                same_load: true,
                comparison: AgainstBaseline {
                    users: 200,
                    baseline_users: 200,
                    compared: 4,
                    elements: 5,
                    phases: vec![0, 1],
                    differences: vec![slower(PAY, 1_000, 1_340), slower(LOGIN, 1_000, 800)],
                    incidents: Vec::new(),
                    noise: None,
                    as_a_whole: None,
                },
            }),
        );
    }
    let run = |id, name: Option<&str>, number, kind, result| ReportRun {
        id,
        name: name.map(str::to_owned),
        number,
        kind: Some(kind),
        result,
        load_generator_decides: false,
    };
    vec![
        run(BASELINE, None, 1, RunKind::Baseline, baseline),
        run(LOAD, Some("Load test"), 2, RunKind::Load, load),
    ]
}

pub fn file(
    sight: &Sight,
    runs: &[ReportRun],
    limits: Option<&Slas>,
    version: ReportVersion,
) -> String {
    let report = report(sight, runs, limits);
    markdown(&report, version == ReportVersion::Internal, &words())
}

pub fn report(sight: &Sight, runs: &[ReportRun], limits: Option<&Slas>) -> Report {
    let zone = TimeZone::get("Europe/Zurich").unwrap();
    let facts = Facts {
        project: "Web shop",
        campaign: "Checkout Q3",
        sight,
        runs,
        limits,
        calculation: 5,
        zone: &zone,
    };
    write(&facts, &words())
}
