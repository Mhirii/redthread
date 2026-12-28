//! Random batches by several people, AIs and algorithms, valid and not.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use redthread_core::*;

use crate::help::*;

/// Turns random numbers into choices. It runs dry into zeros, which keeps shrinking simple.
struct Dice<'a>(std::slice::Iter<'a, u16>);

impl Dice<'_> {
    fn below(&mut self, most: usize) -> usize {
        usize::from(self.0.next().copied().unwrap_or(0)) % most.max(1)
    }

    fn one_in(&mut self, many: usize) -> bool {
        self.below(many) == 1
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())].clone()
    }

    /// An existing ID most of the time.
    fn known(&mut self, known: Vec<u128>) -> u128 {
        if known.is_empty() || self.one_in(20) {
            1 + self.below(30) as u128
        } else {
            self.pick(&known)
        }
    }

    fn text(&mut self) -> String {
        self.pick(&["", "a", "b", "c", "d"]).to_owned()
    }

    fn title(&mut self) -> String {
        self.pick(&["a", "b", "c", "d", "e", "f", "g", "h", ""])
            .to_owned()
    }

    fn runs(&mut self) -> BTreeSet<RunId> {
        runs(self.pick(&[&[1][..], &[2], &[1, 2], &[]]))
    }

    fn level(&mut self) -> Level {
        self.pick(&[Level::Internal, Level::Internal, Level::Private])
    }

    fn time(&mut self) -> Option<ObservedTime> {
        use TimeSource::{Ai, Data, FileName, Human};
        let source = self.pick(&[Human, Ai, Data, FileName]);
        time(source).filter(|_| !self.one_in(4))
    }

    fn left_out(&mut self) -> Option<LeftOut> {
        let run = RunId(1 + self.below(2) as u128);
        let window = window(5, 9);
        self.one_in(2).then_some(LeftOut { run, window })
    }

    fn kind(&mut self) -> NodeKind {
        match self.below(9) {
            0 => symptom(1),
            1 => full_symptom(2, self.pick(&["Login", "Search"])),
            2 | 3 => evidence(),
            4 => hypothesis(),
            5 => root_cause(),
            6 => recommendation(),
            7 => self.pick(&[a_change as fn() -> NodeKind, question])(),
            _ => NodeKind::Note,
        }
    }

    fn values(&mut self) -> Vec<BeforeAfter> {
        let value = BeforeAfter {
            what: self.text(),
            before: self.text(),
            after: self.text(),
        };
        vec![value]
    }

    fn item(&mut self, board: &Board) -> ItemId {
        match self.below(6) {
            0 => ItemId::Problem(self.problem(board)),
            1 | 2 => ItemId::Link(self.link(board)),
            _ => ItemId::Node(self.node(board, |_| true)),
        }
    }

    /// Something a person checked and that isn't public, most of the time.
    fn publishable(&mut self, board: &Board) -> ItemId {
        fn waits<T>(verified: Option<Verification>, visibility: &Visibility<T>) -> bool {
            verified.is_some() && !matches!(visibility, Visibility::Public { .. })
        }
        let problems = board.problems().values();
        let problems = problems.filter(|it| waits(it.verified, &it.visibility));
        let nodes = board.nodes().values();
        let nodes = nodes.filter(|it| waits(it.verified, &it.visibility));
        let links = board.links().values();
        let links = links.filter(|it| waits(it.verified, &it.visibility));
        let all: Vec<ItemId> = (problems.map(|it| ItemId::Problem(it.id)))
            .chain(nodes.map(|it| ItemId::Node(it.id)))
            .chain(links.map(|it| ItemId::Link(it.id)))
            .collect();
        if all.is_empty() || self.one_in(20) {
            self.item(board)
        } else {
            self.pick(&all)
        }
    }

    fn problem(&mut self, board: &Board) -> ProblemId {
        ProblemId(self.known(board.problems().keys().map(|id| id.0).collect()))
    }

    fn node(&mut self, board: &Board, wanted: impl Fn(&NodeKind) -> bool) -> NodeId {
        let fits = |node: &&Node| wanted(&node.content.kind);
        let fitting = board.nodes().values().filter(fits);
        NodeId(self.known(fitting.map(|node| node.id.0).collect()))
    }

    fn link(&mut self, board: &Board) -> LinkId {
        LinkId(self.known(board.links().keys().map(|id| id.0).collect()))
    }

    fn evidence_link(&mut self, board: &Board) -> LinkId {
        let about = |it: &&Link| {
            use LinkKind::{About, Contradicts, Supports};
            matches!(it.content.kind, Supports | Contradicts | About)
        };
        let links = board.links().values().filter(about);
        LinkId(self.known(links.map(|it| it.id.0).collect()))
    }

    fn proposal(&mut self, board: &Board) -> ProposalId {
        let waiting = |it: &&Proposal| it.status == ProposalStatus::Pending;
        let waiting = board.proposals().values().filter(waiting);
        ProposalId(self.known(waiting.map(|it| it.id.0).collect()))
    }

    fn new_id(&mut self, next: &mut u128) -> u128 {
        *next += 1;
        if self.one_in(20) { 1 } else { *next }
    }

    fn op(&mut self, board: &Board, next: &mut u128) -> Op {
        let is_idea = |kind: &NodeKind| {
            matches!(
                kind,
                NodeKind::Hypothesis { .. } | NodeKind::RootCause { .. }
            )
        };
        let is_hypothesis = |kind: &NodeKind| matches!(kind, NodeKind::Hypothesis { .. });
        match self.below(48) {
            0 => Op::AddProblem {
                id: ProblemId(self.new_id(next)),
                name: self.title(),
                place: None,
            },
            1 => Op::RenameProblem {
                id: self.problem(board),
                name: self.title(),
            },
            2 => Op::PlaceProblem {
                id: self.problem(board),
                place: self.one_in(2).then_some(Place { x: 3, y: 4 }),
            },
            3 => Op::MergeProblems {
                from: self.problem(board),
                into: self.problem(board),
            },
            4..=8 => {
                let kind = self.kind();
                let home = Home {
                    problem: self.problem(board),
                    place: None,
                };
                let evidence = matches!(kind, NodeKind::Evidence { .. });
                Op::AddNode {
                    id: NodeId(self.new_id(next)),
                    home: (!evidence).then_some(home),
                    level: (!self.one_in(4)).then_some(self.level()),
                    content: NodeContent {
                        title: self.title(),
                        body: self.text(),
                        kind,
                        by_person: BTreeSet::new(),
                    },
                }
            }
            9 | 10 => Op::EditNode {
                id: self.node(board, |_| true),
                title: (!self.one_in(3)).then_some(self.title()),
                body: (!self.one_in(3)).then_some(self.text()),
            },
            11 => Op::MoveNode {
                id: self.node(board, |kind| !matches!(kind, NodeKind::Evidence { .. })),
                home: Home {
                    problem: self.problem(board),
                    place: self.one_in(2).then_some(Place { x: 1, y: 2 }),
                },
            },
            12 => Op::RemoveNode {
                id: self.node(board, |_| true),
            },
            13 | 14 => Op::SetHypothesis {
                id: self.node(board, is_hypothesis),
                verdict: match self.below(4) {
                    0 => Verdict::Open,
                    1 => Verdict::RuledOut {
                        reason: self.title(),
                    },
                    _ => Verdict::Confirmed,
                },
            },
            15 | 16 => Op::SetCause {
                id: self.node(board, |kind| matches!(kind, NodeKind::RootCause { .. })),
                confirmed: !self.one_in(4),
            },
            17 => Op::SetRole {
                id: self.node(board, is_idea),
                role: self.pick(&[CardRole::Hypothesis, CardRole::RootCause]),
            },
            18 => Op::SetRuns {
                id: self.node(board, is_idea),
                runs: self.runs(),
            },
            19 => Op::SetWouldSettle {
                id: self.node(board, is_hypothesis),
                text: self.text(),
            },
            20 => Op::SetLeftOut {
                id: self.node(board, is_idea),
                left_out: self.left_out(),
            },
            21 => Op::SetTime {
                id: self.node(board, |kind| {
                    matches!(kind, NodeKind::Symptom { .. } | NodeKind::Evidence { .. })
                }),
                time: self.time(),
            },
            22 => Op::SetFindings {
                id: self.node(board, |kind| matches!(kind, NodeKind::Symptom { .. })),
                measured: None,
                consequences: vec![Consequence {
                    element: Some(ElementId(1)),
                    name: "Pay".to_owned(),
                    failed_samples: self.below(3) as u64,
                    skipped_samples: 2,
                    via: Vec::new(),
                }],
                time: self.time(),
                phases: self.one_in(2).then(Vec::new),
                affected: self.one_in(2).then(|| vec!["Pay".to_owned()]),
            },
            23 => Op::SetEvidence {
                id: self.node(board, |kind| matches!(kind, NodeKind::Evidence { .. })),
                run: None,
                content: EvidenceContent::Text { text: self.text() },
                strokes: Vec::new(),
            },
            24 => Op::SetRecommendation {
                id: self.node(board, |kind| {
                    matches!(kind, NodeKind::Recommendation { .. })
                }),
                status: self.pick(&[FixStatus::Open, FixStatus::Done, FixStatus::Worked]),
                effort: self.text(),
                values: self.values(),
            },
            25 => Op::SetChange {
                id: self.node(board, |kind| matches!(kind, NodeKind::Change { .. })),
                after: Some(RunId(1)),
                before: None,
                values: self.values(),
            },
            26 => Op::AnswerQuestion {
                id: self.node(board, |kind| matches!(kind, NodeKind::OpenQuestion { .. })),
                text: (!self.one_in(3)).then_some(self.title()),
            },
            27..=31 => self.new_link(board, next),
            32 => Op::EditLink {
                id: self.link(board),
                rationale: self.text(),
            },
            33 => Op::SetSide {
                id: self.evidence_link(board),
                side: self.pick(&[Side::For, Side::Against, Side::Neither]),
            },
            34 => Op::RemoveLink {
                id: self.link(board),
            },
            35..=37 => Op::Verify {
                item: self.item(board),
            },
            38..=40 => Op::Publish {
                item: self.publishable(board),
            },
            41 | 42 => Op::SetLevel {
                item: self.item(board),
                level: self.level(),
            },
            43 => Op::DecideProposal {
                id: self.proposal(board),
                accepted: false,
                why: None,
                position: None,
            },
            44 => {
                let card = self.node(board, |kind| {
                    matches!(kind, NodeKind::Symptom { .. } | NodeKind::RootCause { .. })
                });
                let known = board.paragraphs().keys().map(|id| id.0).collect();
                let id = if self.one_in(2) {
                    self.known(known)
                } else {
                    self.new_id(next)
                };
                self.paragraph(id, BTreeSet::from([card]))
            }
            46 | 47 => {
                let denied = |it: &&Proposal| it.status == ProposalStatus::Denied;
                let denied = board.proposals().values().filter(denied);
                Op::ExplainNo {
                    id: ProposalId(self.known(denied.map(|it| it.id.0).collect())),
                    why: (!self.one_in(3)).then_some(self.title()),
                }
            }
            _ => Op::RemoveParagraph {
                id: ParagraphId(self.known(board.paragraphs().keys().map(|id| id.0).collect())),
            },
        }
    }

    /// Often with the fixed sentence as its text.
    fn paragraph(&mut self, id: u128, rests_on: BTreeSet<NodeId>) -> Op {
        let (text, other) = (self.text(), self.text());
        let fixed = self.pick(&[None, Some(text.clone()), Some(text.clone()), Some(other)]);
        Op::WriteParagraph {
            id: ParagraphId(id),
            base_seq: Seq(0),
            version: self.pick(&[ReportVersion::Internal, ReportVersion::Client]),
            section: Section::Summary,
            order: 0,
            text,
            fixed,
            rests_on,
        }
    }

    /// The first of a few that this actor may do now, so that most batches get somewhere.
    fn good_op(&mut self, campaign: &mut Campaign, actor: &Actor, next: &mut u128) -> Op {
        let board = campaign.board.clone();
        let batch = campaign.batch(actor);
        let mut op = self.op(&board, next);
        for _ in 0..3 {
            if change(&board, &batch, Action::Do(vec![op.clone()])).is_ok() {
                break;
            }
            op = self.op(&board, next);
        }
        op
    }

    /// What an AI fills in on one file: some of what is still open.
    fn fills(&mut self, board: &Board, user: UserId) -> Vec<Op> {
        let open = |it: &&Node| match (&it.content.kind, &it.visibility) {
            (_, Visibility::Private { owner }) if *owner != user => false,
            (NodeKind::Evidence { time, body_by, .. }, _) => {
                time.is_none() && *body_by == Filled::Open && it.verified.is_none()
            }
            _ => false,
        };
        let files: Vec<NodeId> = board
            .nodes()
            .values()
            .filter(open)
            .map(|it| it.id)
            .collect();
        if files.is_empty() {
            return Vec::new();
        }
        let id = self.pick(&files);
        let mut ops = vec![Op::EditNode {
            id,
            title: None,
            body: Some("filled".to_owned()),
        }];
        if self.one_in(2) {
            let time = time(TimeSource::Ai);
            ops.push(Op::SetTime { id, time });
        }
        let open = |it: &&Link| it.from == id && it.content.side_by == Filled::Open;
        let link = board.links().values().filter(open);
        let mut link = link.filter(|it| it.content.kind == LinkKind::About);
        if let Some(link) = link.next().filter(|_| self.one_in(2)) {
            let side = Side::Neither;
            ops.push(Op::SetSide { id: link.id, side });
        }
        ops
    }

    /// Mostly between two cards that this kind of link can join.
    fn new_link(&mut self, board: &Board, next: &mut u128) -> Op {
        use LinkKind::*;
        let kind = self.pick(&[
            Supports,
            Contradicts,
            About,
            Causes,
            Causes,
            Causes,
            Fixes,
            Answers,
            Recurs,
            Affects,
            Needs,
        ]);
        let from = self.node(board, |card| match kind {
            Supports | Contradicts | About | Answers => matches!(card, NodeKind::Evidence { .. }),
            Causes => matches!(
                card,
                NodeKind::Hypothesis { .. } | NodeKind::RootCause { .. }
            ),
            Fixes => matches!(card, NodeKind::Recommendation { .. }),
            Recurs => matches!(card, NodeKind::Symptom { .. }),
            Affects => matches!(card, NodeKind::Change { .. }),
            Needs => matches!(
                card,
                NodeKind::Symptom { .. } | NodeKind::Hypothesis { .. } | NodeKind::RootCause { .. }
            ),
        });
        let to = self.node(board, |card| match kind {
            Supports | Contradicts | About | Causes | Affects => {
                matches!(card, NodeKind::Hypothesis { .. })
            }
            Fixes => matches!(card, NodeKind::RootCause { .. }),
            Answers | Needs => matches!(card, NodeKind::OpenQuestion { .. }),
            Recurs => matches!(card, NodeKind::Symptom { .. }),
        });
        Op::AddLink {
            id: LinkId(self.new_id(next)),
            from,
            to,
            level: self.level(),
            content: LinkContent {
                kind,
                rationale: self.text(),
                rationale_by: Filled::Open,
                side_by: self.pick(&[Filled::Open, Filled::Person]),
            },
        }
    }
}

const CARL: UserId = UserId(3);

/// One step: a batch of changes, an acceptance, what an AI fills in, a paragraph, an undo or a redo.
fn step(campaign: &mut Campaign, numbers: &[u16], next: &mut u128) -> Result<(), String> {
    let mut dice = Dice(numbers.iter());
    let user = dice.pick(&[ANA, ANA, BEN, CARL]);
    let what = dice.below(14);
    let mut actor = person(user);
    let board = campaign.board.clone();
    let action = match what {
        0..=5 if dice.one_in(6) => {
            actor = agent(user);
            let ops = dice.fills(&board, user);
            if ops.is_empty() {
                return Ok(());
            }
            Action::Do(ops)
        }
        0..=5 => {
            if dice.one_in(5) {
                actor =
                    dice.pick(&[agent as fn(UserId) -> Actor, |user| algorithm(Some(user))])(user);
            } else if dice.one_in(20) {
                actor = algorithm(None);
            }
            let many = 1 + dice.below(3);
            let op = |_| dice.good_op(campaign, &actor, next);
            Action::Do((0..many).map(op).collect())
        }
        6 | 7 => {
            actor = dice.pick(&[agent as fn(UserId) -> Actor, person, |user| {
                algorithm(Some(user))
            }])(user);
            let many = 1 + dice.below(2);
            let op = |_| dice.good_op(campaign, &person(user), next);
            let ops = (0..many).map(op).collect();
            let seen = visible_to(&board, Viewer::Team(user));
            let own = |it: &&Node| matches!(it.visibility, Visibility::Private { .. });
            let mut own: Vec<NodeId> = seen.nodes().values().filter(own).map(|it| it.id).collect();
            let mut seen: Vec<NodeId> = seen.nodes().keys().copied().collect();
            // Those that others must not hear of come up often enough.
            if !own.is_empty() && dice.one_in(2) {
                seen = std::mem::take(&mut own);
            }
            let many = dice.below(4).min(seen.len());
            let rests_on = (0..many).map(|_| dice.pick(&seen)).collect();
            Action::Do(vec![Op::Propose {
                id: ProposalId(dice.new_id(next)),
                base_seq: Seq(board.seq().0 - dice.below(3).min(board.seq().0 as usize) as u64),
                ops,
                reason: "r".to_owned(),
                publish_case: Some(PublishCase {
                    impact: "i".to_owned(),
                    if_hidden: "h".to_owned(),
                }),
                confidence: dice.pick(&[None, Some(Confidence::Low), Some(Confidence::High)]),
                rests_on,
            }])
        }
        8 | 9 if dice.one_in(6) => {
            actor = algorithm(Some(user));
            let id = dice.proposal(&board);
            Action::Do(vec![Op::WithdrawProposal { id }])
        }
        8 | 9 => {
            if dice.one_in(4) {
                actor = agent(user);
            }
            let many = 1 + dice.below(2);
            Action::Accept((0..many).map(|_| dice.proposal(&board)).collect())
        }
        // The same few again and again, or hardly any would be written over.
        11 => {
            actor = dice.pick(&[person as fn(UserId) -> Actor, person, agent, |user| {
                algorithm(Some(user))
            }])(user);
            let id = 1 + dice.below(2) as u128;
            Action::Do(vec![dice.paragraph(id, BTreeSet::new())])
        }
        10 => {
            if let Some(id) = next_undo(&campaign.log, user) {
                return campaign
                    .undo(user, id)
                    .map(drop)
                    .map_err(|it| it.to_string());
            }
            return Ok(());
        }
        _ => {
            if let Some(id) = next_redo(&campaign.log, user) {
                return campaign
                    .undo(user, id)
                    .map(drop)
                    .map_err(|it| it.to_string());
            }
            return Ok(());
        }
    };
    let done = campaign.act(&actor, action);
    done.map(drop).map_err(|it| it.to_string())
}

pub fn steps() -> impl Strategy<Value = Vec<Vec<u16>>> {
    let numbers = prop::collection::vec(any::<u16>(), 80);
    prop::collection::vec(numbers, 1..60)
}

fn started() -> Campaign {
    let mut campaign = Campaign::default();
    let start = vec![
        add_problem(1),
        add(2, symptom(1)),
        add(3, hypothesis()),
        add(4, hypothesis()),
        add(5, root_cause()),
        add(6, evidence()),
        add(7, recommendation()),
        add(8, question()),
        add(9, a_change()),
        add(10, symptom(2)),
        add_problem(11),
    ];
    campaign.try_do(&person(ANA), start).unwrap();
    campaign
}

/// The IDs below 100 belong to the start and to made-up ones.
const FIRST_ID: u128 = 100;

pub fn walk(steps: &[Vec<u16>], after: impl FnMut(&Campaign, &Campaign)) -> Campaign {
    walk_on(started(), FIRST_ID, steps, after)
}

/// From a board that is there. New IDs start after `next`.
pub fn walk_on(
    mut campaign: Campaign,
    mut next: u128,
    steps: &[Vec<u16>],
    mut after: impl FnMut(&Campaign, &Campaign),
) -> Campaign {
    for numbers in steps {
        let before = campaign.clone();
        if step(&mut campaign, numbers, &mut next).is_err() {
            assert_eq!(campaign.board, before.board);
        }
        after(&before, &campaign);
    }
    campaign
}

/// The board without its positions in the log and without proposals, which undo doesn't remove.
fn shape(board: &Board) -> serde_json::Value {
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                for key in ["content_seq", "written_from", "base_seq"] {
                    map.remove(key);
                }
                map.values_mut().for_each(strip);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut value = serde_json::to_value(board).unwrap();
    value.as_object_mut().unwrap().remove("seq");
    strip(&mut value);
    value
}

fn public_items(board: &Board) -> BTreeMap<ItemId, serde_json::Value> {
    fn shown<T: serde::Serialize>(it: &Visibility<T>) -> Option<serde_json::Value> {
        match it {
            Visibility::Public { shown, .. } => Some(serde_json::to_value(shown).unwrap()),
            _ => None,
        }
    }
    let problems = board.problems().values();
    let problems = problems.filter_map(|it| Some((ItemId::Problem(it.id), shown(&it.visibility)?)));
    let nodes = board.nodes().values();
    let nodes = nodes.filter_map(|it| Some((ItemId::Node(it.id), shown(&it.visibility)?)));
    let links = board.links().values();
    let links = links.filter_map(|it| Some((ItemId::Link(it.id), shown(&it.visibility)?)));
    problems.chain(nodes).chain(links).collect()
}

/// What says that a person checked it, or that they published it.
fn checked_items(board: &Board) -> BTreeSet<ItemId> {
    let problems = board.problems().values();
    let problems = problems.filter(|it| it.verified.is_some());
    let nodes = board.nodes().values().filter(|it| it.verified.is_some());
    let links = board.links().values().filter(|it| it.verified.is_some());
    (problems.map(|it| ItemId::Problem(it.id)))
        .chain(nodes.map(|it| ItemId::Node(it.id)))
        .chain(links.map(|it| ItemId::Link(it.id)))
        .chain(public_items(board).into_keys())
        .collect()
}

/// Links this user can't see go with their card, so they are left out.
fn seen_items(board: &Board, user: Option<UserId>) -> BTreeSet<ItemId> {
    fn open<T>(it: &Visibility<T>, user: Option<UserId>) -> bool {
        !matches!(it, Visibility::Private { owner } if Some(*owner) != user)
    }
    let seen = |id: &NodeId| open(&board.nodes()[id].visibility, user);
    let links = board.links().values();
    let links = links.filter(|it| open(&it.visibility, user) && seen(&it.from) && seen(&it.to));
    (board.problems().keys().map(|id| ItemId::Problem(*id)))
        .chain(board.nodes().keys().map(|id| ItemId::Node(*id)))
        .chain(links.map(|it| ItemId::Link(it.id)))
        .collect()
}

/// Every item, and whether it remembers a check.
fn remembered(board: &Board) -> BTreeMap<ItemId, bool> {
    let problems = board.problems().values();
    let nodes = board.nodes().values();
    let links = board.links().values();
    (problems.map(|it| (ItemId::Problem(it.id), it.was_checked)))
        .chain(nodes.map(|it| (ItemId::Node(it.id), it.was_checked)))
        .chain(links.map(|it| (ItemId::Link(it.id), it.was_checked)))
        .collect()
}

/// The shape without that memory, which undo keeps.
fn without_memory(board: &Board) -> serde_json::Value {
    let mut shape = shape(board);
    for kind in ["problems", "nodes", "links"] {
        for item in shape[kind].as_object_mut().unwrap().values_mut() {
            item.as_object_mut().unwrap().remove("was_checked").unwrap();
        }
    }
    shape
}

fn check_rules(board: &Board) {
    let everyone =
        |id: NodeId| !matches!(board.nodes()[&id].visibility, Visibility::Private { .. });
    let mut causes = BTreeMap::<NodeId, Vec<NodeId>>::new();
    for link in board.links().values() {
        let (from, to) = (&board.nodes()[&link.from], &board.nodes()[&link.to]);
        assert!(may_join(
            link.content.kind,
            &from.content.kind,
            &to.content.kind
        ));
        let private = matches!(link.visibility, Visibility::Private { .. });
        let seen = !private && everyone(link.from) && everyone(link.to);
        if seen && link.content.kind == LinkKind::Causes {
            causes.entry(link.from).or_default().push(link.to);
        }
    }
    for start in causes.keys() {
        let mut next = causes[start].clone();
        let mut seen = BTreeSet::new();
        while let Some(card) = next.pop() {
            assert_ne!(card, *start, "the causes form a circle");
            if seen.insert(card) {
                next.extend(causes.get(&card).into_iter().flatten());
            }
        }
    }
    for node in board.nodes().values() {
        let evidence = matches!(node.content.kind, NodeKind::Evidence { .. });
        assert_eq!(node.home.is_none(), evidence);
        if let Some(home) = node.home {
            assert!(board.problems().contains_key(&home.problem));
        }
        if let Visibility::Public { shown, .. } = &node.visibility {
            let confirmed = match &shown.kind {
                NodeKind::Hypothesis { status, .. } => {
                    matches!(status, HypothesisStatus::Confirmed { .. })
                }
                NodeKind::RootCause { confirmed, .. } => confirmed.is_some(),
                _ => true,
            };
            assert!(confirmed, "a public idea isn't confirmed");
        }
    }
}

/// `domain.md` again, written apart from the code it checks.
fn may_join(link: LinkKind, from: &NodeKind, to: &NodeKind) -> bool {
    let name = |kind: &NodeKind| {
        let value = serde_json::to_value(kind).unwrap();
        value["type"].as_str().unwrap().to_owned()
    };
    let (from, to) = (name(from), name(to));
    let (starts, ends): (&[&str], &[&str]) = match link {
        LinkKind::Supports => (&["evidence"], &["symptom", "hypothesis", "root_cause"]),
        LinkKind::Contradicts => (&["evidence"], &["hypothesis", "root_cause"]),
        LinkKind::About => (
            &["evidence"],
            &["symptom", "hypothesis", "root_cause", "open_question"],
        ),
        LinkKind::Causes => (&["hypothesis", "root_cause"], &["symptom", "hypothesis"]),
        LinkKind::Fixes => (&["recommendation"], &["root_cause"]),
        LinkKind::Answers => (&["evidence"], &["open_question"]),
        LinkKind::Recurs => (&["symptom"], &["symptom"]),
        LinkKind::Affects => (&["change"], &["symptom", "evidence", "hypothesis"]),
        LinkKind::Needs => (&["symptom", "hypothesis", "root_cause"], &["open_question"]),
    };
    starts.contains(&from.as_str()) && ends.contains(&to.as_str())
}

/// The texts on a board, by where they are, apart from those hidden from this user.
fn texts(board: &Board, user: Option<UserId>) -> BTreeMap<String, String> {
    fn open<T>(visibility: &Visibility<T>, user: Option<UserId>) -> bool {
        !matches!(visibility, Visibility::Private { owner } if user != Some(*owner))
    }
    let open_card = |id| open(&board.nodes()[id].visibility, user);
    let mut found = BTreeMap::new();
    for (id, problem) in board.problems() {
        found.insert(format!("{id:?} name"), problem.name.text.clone());
    }
    for (id, node) in board.nodes().iter().filter(|(id, _)| open_card(id)) {
        found.insert(format!("{id:?} title"), node.content.title.clone());
        found.insert(format!("{id:?} body"), node.content.body.clone());
    }
    for (id, link) in board.links() {
        if open(&link.visibility, user) && open_card(&link.from) && open_card(&link.to) {
            found.insert(format!("{id:?} reason"), link.content.rationale.clone());
        }
    }
    found.retain(|_, text| !text.is_empty());
    found
}

/// Where an op writes a text.
fn writes(op: &Op) -> Vec<String> {
    let (id, fields) = match op {
        Op::AddProblem { id, .. } | Op::RenameProblem { id, .. } => {
            (format!("{id:?}"), vec!["name"])
        }
        Op::AddNode { id, .. } => (format!("{id:?}"), vec!["title", "body"]),
        Op::EditNode { id, title, body } => {
            let title = title.as_ref().map(|_| "title");
            let body = body.as_ref().map(|_| "body");
            (format!("{id:?}"), title.into_iter().chain(body).collect())
        }
        Op::AddLink { id, .. } | Op::EditLink { id, .. } => (format!("{id:?}"), vec!["reason"]),
        _ => return Vec::new(),
    };
    fields.iter().map(|field| format!("{id} {field}")).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn replaying_the_log_gives_the_same_board(steps in steps()) {
        let campaign = walk(&steps, |_, _| {});
        let mut direct = Board::default();
        let mut stored = Board::default();
        for record in &campaign.log {
            direct = apply(&direct, record).unwrap();
            let text = write_record(record).unwrap();
            stored = apply(&stored, &read_record(&text).unwrap()).unwrap();
        }
        prop_assert_eq!(&direct, &campaign.board);
        prop_assert_eq!(&stored, &campaign.board);
        let text = serde_json::to_string(&campaign.board).unwrap();
        prop_assert_eq!(&serde_json::from_str::<Board>(&text).unwrap(), &campaign.board);
    }

    #[test]
    fn the_rules_hold_after_every_step(steps in steps()) {
        walk(&steps, |_, after| check_rules(&after.board));
    }

    #[test]
    fn undo_and_redo_never_publish(steps in steps()) {
        walk(&steps, |before, after| {
            let Some(last) = after.log.get(before.log.len()) else { return };
            if last.batch_kind != BatchKind::Change {
                let old = public_items(&before.board);
                for (item, shown) in public_items(&after.board) {
                    assert_eq!(old.get(&item), Some(&shown));
                }
            }
        });
    }

    #[test]
    fn undo_gives_back_the_board_before(steps in steps()) {
        walk(&steps, |before, after| {
            let Some(first) = after.log.get(before.log.len()) else { return };
            let records = &after.log[before.log.len()..];
            let left_alone =
                |it: &OpRecord| matches!(it.op, Op::Propose { .. } | Op::Publish { .. });
            if !public_items(&before.board).is_empty()
                || !public_items(&after.board).is_empty()
                || records.iter().any(left_alone)
            {
                return;
            }
            let user = first.actor.user().unwrap_or(ANA);
            let mut undone = after.clone();
            match undone.undo(user, first.batch) {
                Err(UndoError::NotYours) => assert_eq!(first.actor.user(), None),
                Err(UndoError::Nothing) => assert!(records.iter().all(|it| it.before.is_empty())),
                Err(error) => panic!("{error}: {records:?}"),
                Ok(id) => {
                    assert_eq!(without_memory(&undone.board), without_memory(&before.board));
                    // A check is all it keeps.
                    let mut kept = remembered(&before.board);
                    for record in records {
                        if let Op::Verify { item } = &record.op
                            && let Some(was_checked) = kept.get_mut(item)
                        {
                            *was_checked = true;
                        }
                    }
                    assert_eq!(remembered(&undone.board), kept);
                    undone.undo(user, id).unwrap();
                    assert_eq!(shape(&undone.board), shape(&after.board));
                }
            }
        });
    }

    /// Follows what was checked by itself, without what the board remembers.
    #[test]
    fn an_ai_never_removes_what_a_person_ever_checked(steps in steps()) {
        let mut checked = BTreeSet::new();
        walk(&steps, |before, after| {
            let Some(first) = after.log.get(before.log.len()) else { return };
            let now = remembered(&after.board);
            let user = first.actor.user();
            if first.batch_kind == BatchKind::Change && !matches!(first.actor, Actor::Person { .. }) {
                let seen = seen_items(&before.board, user);
                for item in checked.intersection(&seen) {
                    assert!(now.contains_key(item), "{item:?} is gone");
                }
            }
            // It stays on the list while it is gone, because undo can bring it back. Only adding it
            // makes a new one: a suggested link whose acceptance was undone can be accepted again.
            for record in &after.log[before.log.len()..] {
                match &record.op {
                    Op::AddProblem { id, .. } => checked.remove(&ItemId::Problem(*id)),
                    Op::AddNode { id, .. } => checked.remove(&ItemId::Node(*id)),
                    Op::AddLink { id, .. } => checked.remove(&ItemId::Link(*id)),
                    _ => false,
                };
            }
            checked.extend(checked_items(&after.board));
            for item in &checked {
                assert_ne!(now.get(item), Some(&false), "{item:?} forgot its check");
            }
        });
    }

    /// Follows what people wrote by itself, without the marks on the board.
    #[test]
    fn an_ai_never_replaces_what_a_person_wrote(steps in steps()) {
        let mut theirs = BTreeSet::<String>::new();
        walk(&steps, |before, after| {
            let records = &after.log[before.log.len()..];
            let Some(first) = records.first() else { return };
            let everything = |board: &Board| {
                let users = [None, Some(ANA), Some(BEN), Some(CARL)];
                let all = users.into_iter().flat_map(|user| texts(board, user));
                all.collect::<BTreeMap<_, _>>()
            };
            if first.batch_kind != BatchKind::Change {
                // Undo brings back marks too, which this doesn't follow.
                let (old, new) = (everything(&before.board), everything(&after.board));
                theirs.retain(|key| old.get(key) == new.get(key));
                for part in records.iter().flat_map(|record| &record.before) {
                    let item = match part {
                        Part::ProblemName { id, .. } => format!("{id:?} "),
                        Part::NodeContent { id, .. } => format!("{id:?} "),
                        Part::LinkContent { id, .. } => format!("{id:?} "),
                        _ => continue,
                    };
                    theirs.retain(|key| !key.starts_with(&item));
                }
                return;
            }
            if !matches!(first.actor, Actor::Person { .. }) {
                let seen = texts(&before.board, first.actor.user());
                let now = everything(&after.board);
                for key in theirs.iter().filter(|key| seen.contains_key(*key)) {
                    assert_eq!(seen.get(key), now.get(key), "{key} {records:?}");
                }
            }
            let mut board = before.board.clone();
            for record in records {
                let old = everything(&board);
                board = apply(&board, record).unwrap();
                let new = everything(&board);
                // The same text again stays the person's.
                theirs.retain(|key| old.get(key) == new.get(key));
                let author = match record.from_proposal {
                    Some(id) => &after.board.proposals()[&id].actor,
                    None => &record.actor,
                };
                if matches!(author, Actor::Person { .. }) {
                    theirs.extend(writes(&record.op));
                }
                theirs.retain(|key| new.contains_key(key));
            }
        });
    }

    /// Follows whose paragraph it is by itself, without what the board says about it.
    #[test]
    fn only_a_person_changes_a_paragraph_that_a_person_edited(steps in steps()) {
        let mut theirs = BTreeSet::<ParagraphId>::new();
        walk(&steps, |before, after| {
            let records = &after.log[before.log.len()..];
            let Some(first) = records.first() else { return };
            let [old, new] = [before, after].map(|it| it.board.paragraphs());
            if first.batch_kind != BatchKind::Change {
                // Undo brings back whose it was too, which this doesn't follow.
                theirs.retain(|id| old.get(id) == new.get(id));
                return;
            }
            if !matches!(first.actor, Actor::Person { .. }) {
                for id in &theirs {
                    assert_eq!(old.get(id), new.get(id), "{records:?}");
                }
            }
            for record in records {
                let author = match record.from_proposal {
                    Some(id) => &after.board.proposals()[&id].actor,
                    None => &record.actor,
                };
                match &record.op {
                    Op::WriteParagraph { id, text, fixed, .. }
                        if matches!(author, Actor::Person { .. }) =>
                    {
                        if fixed.as_ref() == Some(text) {
                            theirs.remove(id);
                        } else {
                            theirs.insert(*id);
                        }
                    }
                    Op::RemoveParagraph { id } => {
                        theirs.remove(id);
                    }
                    _ => {}
                }
            }
        });
    }

    /// Everything one person did, all the way back and forth again.
    #[test]
    fn undoing_and_redoing_a_sequence_gives_back_the_board(steps in steps()) {
        let mut campaign = walk(&steps, |_, _| {});
        let user = ANA;
        let mut boards = vec![campaign.board.clone()];
        while let Some(id) = next_undo(&campaign.log, user) {
            if campaign.undo(user, id).is_err() {
                break;
            }
            boards.push(campaign.board.clone());
        }
        // The last board is where undo stopped.
        boards.pop();
        while let Some(board) = boards.pop() {
            let id = next_redo(&campaign.log, user).unwrap();
            campaign.undo(user, id).unwrap();
            prop_assert_eq!(shape(&campaign.board), shape(&board));
        }
    }
}

/// Without this, a generator that is always refused would make every property above pass.
#[test]
fn the_random_batches_reach_every_op() {
    let rng = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let mut done = BTreeMap::<&str, u32>::new();
    let mut kinds = BTreeMap::<&str, u32>::new();
    let mut filled = 0;
    let mut hidden = 0;
    let mut given_back = 0;
    for _ in 0..200 {
        let steps = steps().new_tree(&mut runner).unwrap().current();
        let campaign = walk(&steps, |_, _| {});
        let nodes = campaign.board.nodes();
        let proposals = campaign.board.proposals().values();
        let named = proposals.flat_map(|it| &it.rests_on);
        let private = |id: &&NodeId| {
            let node = nodes.get(*id);
            node.is_some_and(|it| matches!(it.visibility, Visibility::Private { .. }))
        };
        hidden += named.filter(private).count();
        for record in campaign.log {
            *done.entry(record.op.name()).or_default() += 1;
            let agent = matches!(record.actor, Actor::Agent { .. });
            if agent && matches!(record.op, Op::EditNode { .. }) && record.from_proposal.is_none() {
                filled += 1;
            }
            let edited = record.before.iter().any(|part| {
                matches!(part, Part::Paragraph { was: Some(was), .. } if was.edited_by.is_some())
            });
            if let (Op::WriteParagraph { text, fixed, .. }, Actor::Person { .. }) =
                (&record.op, &record.actor)
                && edited
                && fixed.as_ref() == Some(text)
            {
                given_back += 1;
            }
            let kind = match record.batch_kind {
                BatchKind::Change if record.from_proposal.is_some() => "accepted",
                BatchKind::Change => "change",
                BatchKind::Undo { .. } => "undo",
                BatchKind::Redo { .. } => "redo",
            };
            *kinds.entry(kind).or_default() += 1;
        }
    }
    println!("{done:?} {kinds:?} {filled}");
    assert!(filled >= 50, "{filled}");
    assert!(hidden >= 30, "{hidden}");
    assert!(given_back >= 5, "{given_back}");
    assert_eq!(done.len(), 34, "{done:?}");
    assert!(done.values().all(|count| *count >= 5), "{done:?}");
    assert!(
        kinds.len() == 4 && kinds.values().all(|count| *count >= 50),
        "{kinds:?}"
    );
}
