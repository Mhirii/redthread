//! A board of the largest size we expect: forty incidents, 200 cards, fifty red threads, and names
//! long enough to break a layout. Every change goes through `core`, so it is a valid board.

use std::collections::BTreeSet;

use jiff::SignedDuration;
use redthread_core::*;
use serde::Serialize;

use crate::random::Random;

const INCIDENTS: usize = 40;
const ME: UserId = UserId(1);
/// Runs of the campaign, and how much slower each one is than the first.
const RUNS: [(&str, RunKind, i64); 8] = [
    ("Baseline", RunKind::Baseline, 10),
    ("Average load, morning", RunKind::Load, 12),
    ("Average load, evening", RunKind::Load, 14),
    (
        "Stress with every scenario and the nightly export",
        RunKind::Stress,
        31,
    ),
    ("Peak", RunKind::Other, 24),
    ("Scalability up to 6,000 users", RunKind::Scalability, 28),
    ("Endurance", RunKind::Other, 17),
    ("Retest after the fixes", RunKind::Load, 11),
];
/// 2026-09-14, 09:00 UTC. Each run is a day later than the one before.
const FIRST_RUN: i64 = 1_789_376_400_000;
const DAY: i64 = 86_400_000;
const MINUTE: i64 = 60_000;

const ACTIONS: [&str; 10] = [
    "Checkout",
    "Search",
    "Login",
    "Order history",
    "Product page",
    "Refund",
    "Basket",
    "Invoice export",
    "Address lookup for a delivery abroad",
    "POST /api/v2/customers/{customerId}/orders/{orderId}/lines",
];
const FAULTS: [&str; 8] = [
    "is slow",
    "fails for forty seconds",
    "times out",
    "gets slower with every hour of the endurance run and never comes back to where it started",
    "answers with an empty page",
    "is slow only for customers with more than a thousand orders",
    "fails after each deployment",
    "waits",
];
const IDEAS: [&str; 6] = [
    "The connection pool is exhausted",
    "Two long transactions wait for each other",
    "The cache is empty after a restart, and every request goes to the database until it is full again",
    "NullPointerException_in_OrderHistoryProjectionRepositoryImplementation.findAllByCustomerIdAndStatusIn",
    "Garbage collection stops everything",
    "The load balancer sends everything to one node",
];
const CAUSES: [&str; 5] = [
    "Missing index on orders.customer_id",
    "The pool has 20 connections",
    "A retry without a limit, in the gateway, in the client library and in the order service",
    "The nightly export runs at noon",
    "max_connections_per_route_for_the_payment_provider_is_still_the_default_of_the_library",
];
const FIXES: [&str; 4] = [
    "Add the index, then retest",
    "Limit the retries",
    "Move the export to the night, tell the people who read it in the afternoon, and test again with the same load",
    "Set the pool to 50",
];
const FILES: [(&str, DrawingKind); 6] = [
    ("Pool in use", DrawingKind::Curve),
    ("orders-svc log", DrawingKind::Log),
    ("A slow request, 14:33", DrawingKind::Trace),
    ("Lock waits", DrawingKind::Values),
    (
        "CPU of every node of the cluster, one minute per column",
        DrawingKind::Heat,
    ),
    ("Query plan", DrawingKind::Plan),
];

#[derive(Debug, thiserror::Error)]
pub enum BoardError {
    #[error(transparent)]
    Op(#[from] OpError),
    #[error(transparent)]
    Time(#[from] EndBeforeStart),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Serialize)]
struct Demo<'a> {
    project: &'a str,
    me: UserId,
    runs: Vec<DemoRun<'a>>,
    board: &'a Board,
}

#[derive(Serialize)]
struct DemoRun<'a> {
    id: RunId,
    name: &'a str,
    kind: &'a str,
}

struct Writer {
    board: Board,
    random: Random,
    last_id: u128,
    batches: u128,
}

fn run_id(index: usize) -> RunId {
    RunId(100 + index as u128)
}

fn person() -> Actor {
    Actor::Person { user: ME }
}

fn assistant() -> Actor {
    Actor::Agent {
        name: "assistant".to_owned(),
        model: None,
        on_behalf_of: ME,
    }
}

fn detector() -> Actor {
    Actor::Algorithm {
        name: "sla".to_owned(),
        version: "1".to_owned(),
        started_by: None,
    }
}

impl Writer {
    fn id(&mut self) -> u128 {
        self.last_id += 1;
        self.last_id
    }

    fn change(&mut self, actor: Actor, action: Action) -> Result<(), OpError> {
        self.batches += 1;
        let batch = Batch {
            id: BatchId(self.batches),
            campaign: CampaignId(3),
            actor,
            at: Timestamp::from_millis(FIRST_RUN + 9 * DAY + self.batches as i64 * MINUTE),
        };
        (self.board, _) = change(&self.board, &batch, action)?;
        Ok(())
    }

    fn card(
        &mut self,
        actor: Actor,
        problem: ProblemId,
        title: &str,
        body: &str,
        kind: NodeKind,
    ) -> Result<NodeId, OpError> {
        let id = NodeId(self.id());
        let op = add(id, problem, title, body, kind);
        self.change(actor, Action::Do(vec![op]))?;
        Ok(id)
    }

    fn link(&mut self, from: NodeId, to: NodeId, kind: LinkKind) -> Result<(), OpError> {
        let op = Op::AddLink {
            id: LinkId(self.id()),
            from,
            to,
            level: Level::Internal,
            content: LinkContent {
                kind,
                rationale: String::new(),
                rationale_by: Filled::Open,
                side_by: Filled::Open,
            },
        };
        self.change(person(), Action::Do(vec![op]))
    }

    /// The 90th percentile of a hundred answers in each run.
    fn measured(&mut self, run: usize) -> Measured {
        let per_run: Vec<_> = RUNS
            .iter()
            .enumerate()
            .map(|(index, (_, _, slower))| {
                let median = SignedDuration::from_millis(80 * slower);
                let mut answers: Vec<_> = (0..100).map(|_| self.random.latency(median)).collect();
                answers.sort_unstable();
                let millis = answers[89].as_millis() as u64;
                let amount = Amount::Time {
                    millis: Millis(millis),
                };
                (run_id(index), amount)
            })
            .collect();
        Measured {
            metric: "p90".to_owned(),
            value: per_run[run].1,
            limit: Some(Amount::Time {
                millis: Millis(1_000),
            }),
            per_run,
            without_consequences: None,
            normal: None,
        }
    }

    fn files(&mut self, card: NodeId, incident: usize, count: usize) -> Result<(), OpError> {
        for index in 0..count {
            let (title, kind) = FILES[(incident + index) % FILES.len()];
            let id = NodeId(self.id());
            let source = Source::File {
                file: FileId(self.id()),
                lines: vec![Lines {
                    first: 1,
                    last: 200,
                }],
                columns: Vec::new(),
                window: None,
                highlight: Vec::new(),
            };
            let kind = NodeKind::Evidence {
                run: None,
                time: None,
                content: EvidenceContent::Drawing { kind, source },
                strokes: Vec::new(),
                body_by: Filled::Open,
            };
            let op = Op::AddNode {
                id,
                home: None,
                level: None,
                content: content(
                    title,
                    "It started a minute before the answers got slow.",
                    kind,
                ),
            };
            self.change(person(), Action::Do(vec![op]))?;
            let against = (incident + index) % 5 == 4;
            let side = if against {
                LinkKind::Contradicts
            } else {
                LinkKind::Supports
            };
            self.link(id, card, side)?;
        }
        Ok(())
    }

    fn incident(&mut self, incident: usize) -> Result<(), BoardError> {
        let problem = ProblemId(self.id());
        let action = ACTIONS[incident % ACTIONS.len()];
        let name = format!("{action} {}", FAULTS[(incident * 3) % FAULTS.len()]);
        let add = Op::AddProblem {
            id: problem,
            name,
            place: None,
        };
        self.change(person(), Action::Do(vec![add]))?;

        // Five of every eight are explained, and three have a suggestion waiting.
        let explained = incident % 8 < 5;
        let run = 1 + self.random.up_to(6) as usize;
        let measured = self.measured(run);
        let start = FIRST_RUN + run as i64 * DAY + incident as i64 * MINUTE;
        let at = Timestamp::from_millis;
        let mut consequences = Vec::new();
        for index in 0..incident % 4 {
            let element = ElementId(self.id());
            let name = ACTIONS[(incident + index + 1) % ACTIONS.len()];
            consequences.push(Consequence {
                element: Some(element),
                name: name.to_owned(),
                failed_samples: 7 + self.random.up_to(90),
                skipped_samples: 0,
                via: Vec::new(),
            });
        }
        let kind = NodeKind::Symptom {
            run: run_id(run),
            time: (incident % 7 != 6)
                .then(|| TimeWindow::new(at(start), at(start + 5 * MINUTE)))
                .transpose()?
                .map(|window| ObservedTime {
                    window,
                    source: TimeSource::Data,
                    whole_test: false,
                }),
            measured: Some(measured),
            consequences,
            phases: Vec::new(),
            affected: Vec::new(),
            codes: Vec::new(),
            cut_off: None,
        };
        let body = "It starts in the middle of the run and gets worse with every step of users.";
        let symptom = self.card(detector(), problem, &format!("{action} p90"), body, kind)?;

        let hypothesis = || NodeKind::Hypothesis {
            runs: BTreeSet::from([run_id(run)]),
            status: HypothesisStatus::Open,
            would_settle: "A thread dump from the minute it starts.".to_owned(),
            left_out: None,
        };
        let idea = IDEAS[incident % IDEAS.len()];
        let body = "Every connection is taken 20 seconds before the first slow answer.";
        let card = self.card(person(), problem, idea, body, hypothesis())?;
        self.link(card, symptom, LinkKind::Causes)?;
        self.files(card, incident, incident % 4)?;

        if explained {
            self.explain(incident, problem, card, run)?;
        } else {
            self.leave_open(incident, problem, card, hypothesis())?;
        }
        self.around(incident, problem, symptom, run)?;
        Ok(())
    }

    fn explain(
        &mut self,
        incident: usize,
        problem: ProblemId,
        card: NodeId,
        run: usize,
    ) -> Result<(), OpError> {
        let kind = NodeKind::RootCause {
            runs: BTreeSet::from([run_id(run)]),
            confirmed: None,
            left_out: None,
        };
        let title = CAUSES[incident % CAUSES.len()];
        let body = "Each request reads 4.1 million rows and holds its connection for 1.9 seconds.";
        let cause = self.card(person(), problem, title, body, kind)?;
        self.files(cause, incident + 2, 1 + incident % 3)?;
        self.link(cause, card, LinkKind::Causes)?;
        let confirmed = vec![
            Op::SetHypothesis {
                id: card,
                verdict: Verdict::Confirmed,
            },
            Op::SetCause {
                id: cause,
                confirmed: true,
            },
        ];
        self.change(person(), Action::Do(confirmed))?;
        let kind = NodeKind::Recommendation {
            status: FixStatus::Open,
            effort: "Half a day".to_owned(),
            values: vec![BeforeAfter {
                what: "p90".to_owned(),
                before: "2.4 s".to_owned(),
                after: "not tested".to_owned(),
            }],
        };
        let title = FIXES[incident % FIXES.len()];
        let body = "It was enough in a trial on staging.";
        let fix = self.card(person(), problem, title, body, kind)?;
        self.link(fix, cause, LinkKind::Fixes)
    }

    /// A suggestion waits, and another idea is ruled out.
    fn leave_open(
        &mut self,
        incident: usize,
        problem: ProblemId,
        card: NodeId,
        kind: NodeKind,
    ) -> Result<(), OpError> {
        let id = NodeId(self.id());
        let title = IDEAS[(incident + 1) % IDEAS.len()];
        let body = "The two runs differ in three things, and only this one touches the database.";
        let op = Op::Propose {
            id: ProposalId(self.id()),
            base_seq: self.board.seq(),
            ops: vec![add(id, problem, title, body, kind.clone())],
            reason: "Nothing else changed between the two runs.".to_owned(),
            publish_case: None,
            confidence: None,
            rests_on: BTreeSet::new(),
        };
        self.change(assistant(), Action::Do(vec![op]))?;
        if incident % 8 == 5 {
            let verdict = Verdict::RuledOut {
                reason: "The numbers are the same in every run.".to_owned(),
            };
            let ruled_out = Op::SetHypothesis { id: card, verdict };
            self.change(person(), Action::Do(vec![ruled_out]))?;
        }
        let question = NodeKind::OpenQuestion {
            impact: 60,
            answer: None,
            run: None,
            element: None,
        };
        let title = "Which pool size runs in production, and who may change it before Friday?";
        let body = "The test used 50.";
        self.card(person(), problem, title, body, question)?;
        Ok(())
    }

    /// A note and a change, so that there are 200 cards in all.
    fn around(
        &mut self,
        incident: usize,
        problem: ProblemId,
        symptom: NodeId,
        run: usize,
    ) -> Result<(), OpError> {
        let kind = NodeKind::Change {
            after: Some(run_id(run)),
            before: Some(run_id(run - 1)),
            values: vec![BeforeAfter {
                what: "Pool".to_owned(),
                before: "20".to_owned(),
                after: "50".to_owned(),
            }],
        };
        if incident.is_multiple_of(2) {
            let title = "Pool raised from 20 to 50";
            let body = "Found by comparing the two JMX files.";
            let change = self.card(person(), problem, title, body, kind)?;
            self.link(change, symptom, LinkKind::Affects)
        } else {
            let body = "Ask the database team who dropped the index in July, and whether anyone \
                        still needs the old report that used it.";
            self.card(person(), problem, "", body, NodeKind::Note)?;
            Ok(())
        }
    }
}

fn content(title: &str, body: &str, kind: NodeKind) -> NodeContent {
    NodeContent {
        title: title.to_owned(),
        body: body.to_owned(),
        kind,
        by_person: BTreeSet::new(),
    }
}

fn add(id: NodeId, problem: ProblemId, title: &str, body: &str, kind: NodeKind) -> Op {
    let place = None;
    Op::AddNode {
        id,
        home: Some(Home { problem, place }),
        level: None,
        content: content(title, body, kind),
    }
}

/// The board of the front end's demo, as JSON.
pub fn forty_incidents() -> Result<String, BoardError> {
    let mut writer = Writer {
        board: Board::default(),
        random: Random::new(1, 40),
        last_id: 1_000,
        batches: 0,
    };
    for incident in 0..INCIDENTS {
        writer.incident(incident)?;
    }
    let runs = RUNS.iter().enumerate().map(|(index, (name, kind, _))| {
        let (id, kind) = (run_id(index), kind.as_str());
        DemoRun { id, name, kind }
    });
    let demo = Demo {
        project: "Order platform, autumn campaign with every market and both data centres",
        me: ME,
        runs: runs.collect(),
        board: &writer.board,
    };
    Ok(serde_json::to_string(&demo)? + "\n")
}
