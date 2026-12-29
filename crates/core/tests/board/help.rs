use std::collections::BTreeSet;

use redthread_core::*;

pub const ANA: UserId = UserId(1);
pub const BEN: UserId = UserId(2);
pub const CAMPAIGN: CampaignId = CampaignId(9);

pub fn person(user: UserId) -> Actor {
    Actor::Person { user }
}

pub fn agent(on_behalf_of: UserId) -> Actor {
    Actor::Agent {
        name: "claude".to_owned(),
        model: None,
        on_behalf_of,
    }
}

pub fn algorithm(started_by: Option<UserId>) -> Actor {
    Actor::Algorithm {
        name: "detection".to_owned(),
        version: "1".to_owned(),
        started_by,
    }
}

/// A board with its whole log.
#[derive(Clone, Default)]
pub struct Campaign {
    pub board: Board,
    pub log: Vec<OpRecord>,
    batches: u128,
}

impl Campaign {
    pub fn batch(&mut self, actor: &Actor) -> Batch {
        self.batches += 1;
        Batch {
            id: BatchId(self.batches),
            campaign: CAMPAIGN,
            actor: actor.clone(),
            at: Timestamp::from_millis(i64::try_from(self.batches).unwrap() * 1000),
        }
    }

    pub fn act(&mut self, actor: &Actor, action: Action) -> Result<BatchId, OpError> {
        let batch = self.batch(actor);
        let (board, records) = change(&self.board, &batch, action)?;
        self.board = board;
        self.log.extend(records);
        Ok(batch.id)
    }

    pub fn try_do(&mut self, actor: &Actor, ops: Vec<Op>) -> Result<BatchId, OpError> {
        self.act(actor, Action::Do(ops))
    }

    pub fn accept(&mut self, actor: &Actor, ids: &[u128]) -> Result<BatchId, OpError> {
        let ids = ids.iter().map(|id| ProposalId(*id)).collect();
        self.act(actor, Action::Accept(ids))
    }

    /// The board that the log alone gives.
    pub fn replayed(&self) -> Board {
        let start = Board::default();
        let mut log = self.log.iter();
        log.try_fold(start, |board, record| apply(&board, record))
            .unwrap()
    }

    pub fn undo(&mut self, user: UserId, id: BatchId) -> Result<BatchId, UndoError> {
        let first = self.log.iter().position(|it| it.batch == id).unwrap();
        let last = self.log.iter().rposition(|it| it.batch == id).unwrap();
        let batch = self.batch(&person(user));
        let (undone, later) = (&self.log[first..=last], &self.log[last + 1..]);
        let (board, records) = undo(&self.board, &batch, undone, later)?;
        self.board = board;
        self.log.extend(records);
        Ok(batch.id)
    }
}

pub fn runs(ids: &[u128]) -> BTreeSet<RunId> {
    ids.iter().map(|id| RunId(*id)).collect()
}

pub fn window(start: i64, end: i64) -> TimeWindow {
    let at = Timestamp::from_millis;
    TimeWindow::new(at(start), at(end)).unwrap()
}

pub fn time(source: TimeSource) -> Option<ObservedTime> {
    Some(ObservedTime {
        window: window(1, 2),
        source,
        whole_test: false,
    })
}

pub fn symptom(run: u128) -> NodeKind {
    NodeKind::Symptom {
        run: RunId(run),
        time: None,
        measured: None,
        consequences: Vec::new(),
        phases: Vec::new(),
        affected: Vec::new(),
        codes: Vec::new(),
        cut_off: None,
    }
}

/// With something in every field.
pub fn full_symptom(run: u128, name: &str) -> NodeKind {
    let amount = |millis| Amount::Time {
        millis: Millis(millis),
    };
    let phase = |kind, start, end| SymptomPhase {
        kind,
        window: window(start, end),
    };
    NodeKind::Symptom {
        run: RunId(run),
        time: time(TimeSource::Data),
        measured: Some(Measured {
            metric: "p95".to_owned(),
            value: amount(4200),
            limit: None,
            per_run: vec![(RunId(run), amount(4200))],
            without_consequences: Some(amount(3100)),
            normal: Some(amount(900)),
        }),
        consequences: vec![Consequence {
            element: None,
            name: name.to_owned(),
            failed_samples: 12,
            skipped_samples: 5,
            via: Vec::new(),
        }],
        phases: vec![phase(PhaseKind::Climb, 1, 2), phase(PhaseKind::Step, 2, 3)],
        affected: vec![name.to_owned()],
        codes: vec![FailureCode {
            code: "500".to_owned(),
            message: "Internal Server Error".to_owned(),
            failures: 12,
            is_consequence: false,
        }],
        cut_off: Some(Millis(30_000)),
    }
}

pub fn evidence() -> NodeKind {
    NodeKind::Evidence {
        run: None,
        time: None,
        content: EvidenceContent::File { file: FileId(1) },
        strokes: Vec::new(),
        body_by: Filled::Open,
    }
}

pub fn hypothesis() -> NodeKind {
    NodeKind::Hypothesis {
        runs: runs(&[1]),
        status: HypothesisStatus::Open,
        would_settle: String::new(),
        left_out: None,
    }
}

pub fn root_cause() -> NodeKind {
    NodeKind::RootCause {
        runs: runs(&[1]),
        confirmed: None,
        left_out: None,
    }
}

pub fn recommendation() -> NodeKind {
    NodeKind::Recommendation {
        status: FixStatus::Open,
        effort: String::new(),
        values: Vec::new(),
    }
}

pub fn a_change() -> NodeKind {
    NodeKind::Change {
        after: None,
        before: None,
        values: Vec::new(),
    }
}

pub fn question() -> NodeKind {
    NodeKind::OpenQuestion {
        impact: 50,
        answer: None,
        run: None,
        element: None,
    }
}

pub fn content(kind: NodeKind) -> NodeContent {
    NodeContent {
        title: "A title".to_owned(),
        body: String::new(),
        kind,
        by_person: BTreeSet::new(),
    }
}

/// A card in problem 1, or evidence in none.
pub fn add(id: u128, kind: NodeKind) -> Op {
    let home = Home {
        problem: ProblemId(1),
        place: None,
    };
    let evidence = matches!(kind, NodeKind::Evidence { .. });
    Op::AddNode {
        id: NodeId(id),
        home: (!evidence).then_some(home),
        level: Some(Level::Internal),
        content: content(kind),
    }
}

pub fn add_problem(id: u128) -> Op {
    Op::AddProblem {
        id: ProblemId(id),
        name: "Slow checkout".to_owned(),
        place: None,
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
            rationale_by: Filled::Open,
            side_by: Filled::Open,
        },
    }
}

pub fn retitle(id: u128, title: &str) -> Op {
    Op::EditNode {
        id: NodeId(id),
        title: Some(title.to_owned()),
        body: None,
    }
}

pub fn node(id: u128) -> ItemId {
    ItemId::Node(NodeId(id))
}

pub fn propose(id: u128, base: Seq, ops: Vec<Op>) -> Op {
    Op::Propose {
        id: ProposalId(id),
        base_seq: base,
        ops,
        reason: "Because".to_owned(),
        publish_case: None,
        confidence: None,
        rests_on: BTreeSet::new(),
    }
}

/// The same, with the cards that led to it.
pub fn resting_on(mut op: Op, cards: &[u128]) -> Op {
    if let Op::Propose { rests_on, .. } = &mut op {
        *rests_on = cards.iter().map(|id| NodeId(*id)).collect();
    }
    op
}

pub fn deny(id: u128, why: Option<&str>) -> Op {
    Op::DecideProposal {
        id: ProposalId(id),
        accepted: false,
        why: why.map(str::to_owned),
        position: None,
    }
}

pub fn verify(item: ItemId) -> Op {
    Op::Verify { item }
}

pub fn publish(item: ItemId) -> Op {
    Op::Publish { item }
}

pub fn level(item: ItemId, level: Level) -> Op {
    Op::SetLevel { item, level }
}
