//! New results that come to a board. The runs here are made by hand.

use proptest::prelude::*;
use redthread_core::*;

use crate::help::*;
use crate::incidents::*;
use crate::properties::{steps, walk, walk_on};

fn reconciler(user: UserId) -> Actor {
    Actor::Algorithm {
        name: "reconcile".to_owned(),
        version: "1".to_owned(),
        started_by: Some(user),
    }
}

/// A campaign with what `service` keeps beside its board.
#[derive(Clone, Default)]
struct Desk {
    campaign: Campaign,
    known: Vec<IncidentCard>,
    runs: Vec<(Findings, Newness)>,
    ids: u128,
}

impl Desk {
    /// Gives a run its newest result.
    fn analyzed(&mut self, run: u128, mut findings: Findings) {
        findings.run = RunId(run);
        findings.runs[0].run = RunId(run);
        let old = self.runs.iter_mut().find(|(it, _)| it.run == findings.run);
        match old {
            Some(old) => *old = (findings, Newness::Again),
            None => self.runs.push((findings, Newness::New)),
        }
    }

    fn reconcile(&mut self, user: UserId) -> Reconciled {
        let mut results = Results::default();
        for (findings, newness) in &self.runs {
            let it = findings.clone();
            results.runs.extend(it.runs);
            results.judged.push(JudgedRun {
                run: it.run,
                newness: *newness,
                phases: it.phases,
                incidents: it.incidents,
                skipped: it.skipped,
                beside: it.beside,
            });
        }
        let batch = self.campaign.batch(&reconciler(user));
        let new_id = || {
            self.ids += 1;
            10_000 + self.ids
        };
        let Campaign { board, log, .. } = &self.campaign;
        let done = reconcile(board, &batch, results, &self.known, log, &words(), new_id).unwrap();
        for card in &done.cards {
            self.known.retain(|it| it.card != card.card);
            self.known.push(card.clone());
        }
        self.campaign.board = done.board.clone();
        self.campaign.log.extend(done.records.clone());
        for (_, newness) in &mut self.runs {
            *newness = Newness::Known;
        }
        done
    }

    fn does(&mut self, user: UserId, op: Op) {
        self.campaign.try_do(&person(user), vec![op]).unwrap();
    }

    fn cards(&self) -> Vec<NodeId> {
        self.campaign.board.nodes().keys().copied().collect()
    }

    /// The suggestions that wait.
    fn waiting(&self) -> Vec<&Proposal> {
        let all = self.campaign.board.proposals().values();
        all.filter(|it| it.status == ProposalStatus::Pending)
            .collect()
    }

    fn assert_nothing_new(&mut self, user: UserId) {
        let before = self.campaign.board.clone();
        let done = self.reconcile(user);
        assert_eq!((done.records, done.facts), (vec![], vec![]));
        assert_eq!(done.cards, []);
        assert_eq!(self.campaign.board, before);
    }
}

fn clean() -> Findings {
    let mut found = findings(Vec::new());
    found.runs[0].figures = vec![figures(SESSION, 0, 200)];
    found
}

fn run_fact(run: u128, again: bool) -> ReconcileFact {
    let run = RunId(run);
    ReconcileFact::Run { run, again }
}

#[test]
fn a_clean_run_says_that_a_problem_is_over_and_changes_no_card() {
    let mut desk = Desk::default();
    desk.analyzed(1, login());
    let first = desk.reconcile(ANA);
    let [card] = desk.cards()[..] else {
        panic!("not one card");
    };
    let new = ReconcileFact::New {
        card,
        amount: share(40),
    };
    assert_eq!(first.facts, [run_fact(1, false), new]);

    desk.analyzed(2, clean());
    let second = desk.reconcile(ANA);
    let gone = ReconcileFact::Gone {
        card,
        run: RunId(2),
        before: share(40),
        after: share(0),
    };
    assert_eq!(second.facts, [run_fact(2, false), gone]);
    assert_eq!(second.records, []);
    desk.assert_nothing_new(ANA);

    // It is said once, not with every clean run.
    desk.analyzed(3, clean());
    assert_eq!(desk.reconcile(ANA).facts, [run_fact(3, false)]);
}

#[test]
fn a_problem_that_came_back_is_suggested_as_the_same_once() {
    let mut desk = Desk::default();
    desk.analyzed(1, login());
    desk.reconcile(ANA);
    let earlier = desk.cards()[0];
    desk.analyzed(2, clean());
    desk.analyzed(3, login());
    let done = desk.reconcile(ANA);
    let card = desk.cards()[1];
    let again = ReconcileFact::Again {
        card,
        earlier,
        at: Timestamp::from_millis(100),
    };
    assert_eq!(done.facts, [run_fact(2, false), run_fact(3, false), again]);
    let id = {
        let [suggested] = desk.waiting()[..] else {
            panic!("not one suggestion");
        };
        assert_eq!(suggested.reason, "It came back");
        let [
            Op::AddLink {
                from, to, content, ..
            },
        ] = suggested.ops.as_slice()
        else {
            panic!("not a link");
        };
        assert_eq!((*from, *to), (card, earlier));
        assert_eq!(content.kind, LinkKind::Recurs);
        suggested.id
    };
    desk.assert_nothing_new(ANA);
    desk.assert_nothing_new(BEN);

    let mut denied = desk.clone();
    denied.does(
        ANA,
        Op::DecideProposal {
            id,
            accepted: false,
            why: None,
            position: None,
        },
    );
    desk.campaign.accept(&person(ANA), &[id.0]).unwrap();
    for desk in [&mut desk, &mut denied] {
        desk.assert_nothing_new(ANA);
        desk.analyzed(3, login());
        assert_eq!(desk.reconcile(ANA).records, []);
    }
}

#[test]
fn new_numbers_go_on_the_card_and_what_a_person_wrote_stays() {
    let mut desk = Desk::default();
    desk.analyzed(1, login());
    desk.reconcile(ANA);
    let id = desk.cards()[0];
    let item = ItemId::Node(id);
    let title = Some("The login breaks".to_owned());
    let body = Some("At the peak".to_owned());
    desk.does(ANA, Op::EditNode { id, title, body });
    let time = time(TimeSource::Human);
    desk.does(ANA, Op::SetTime { id, time });
    desk.does(ANA, Op::Verify { item });

    // The same numbers leave the check.
    desk.analyzed(1, login());
    assert_eq!(desk.reconcile(ANA).records, []);
    // So does another run.
    desk.analyzed(2, clean());
    assert_eq!(desk.reconcile(ANA).records, []);

    let mut worse = login();
    worse.incidents[0].signs[0].worst = share(70);
    worse.incidents[0].window = window(120, 240);
    desk.analyzed(1, worse);
    let done = desk.reconcile(ANA);
    assert_eq!(done.records.len(), 1);
    assert_eq!(done.cards[0].window, window(120, 240));
    let card = &desk.campaign.board.nodes()[&id];
    assert_eq!(card.content.title, "The login breaks");
    assert_eq!(card.content.body, "At the peak");
    assert_eq!(card.verified, None);
    let NodeKind::Symptom {
        time: now,
        measured: Some(measured),
        ..
    } = &card.content.kind
    else {
        panic!("no findings");
    };
    assert_eq!((*now, measured.value), (time, share(70)));
    desk.assert_nothing_new(ANA);
}

#[test]
fn a_card_whose_incident_is_gone_is_suggested_to_go_until_it_comes_back() {
    let mut desk = Desk::default();
    desk.analyzed(1, login());
    desk.reconcile(ANA);
    let id = desk.cards()[0];
    desk.analyzed(1, clean());
    desk.reconcile(ANA);
    let [suggested] = desk.waiting()[..] else {
        panic!("not one suggestion");
    };
    assert_eq!(suggested.ops, [Op::RemoveNode { id }]);
    assert_eq!(desk.cards(), [id]);
    desk.assert_nothing_new(ANA);

    let mut denied = desk.clone();
    let no = Op::DecideProposal {
        id: denied.waiting()[0].id,
        accepted: false,
        why: None,
        position: None,
    };
    denied.does(ANA, no);
    denied.analyzed(1, clean());
    denied.reconcile(ANA);
    assert_eq!(denied.waiting(), Vec::<&Proposal>::new());

    desk.analyzed(1, login());
    let done = desk.reconcile(BEN);
    let ops: Vec<_> = done.records.iter().map(|it| &it.op).collect();
    assert!(matches!(ops[..], [Op::WithdrawProposal { .. }]), "{ops:?}");
    assert_eq!(desk.cards(), [id]);
}

#[test]
fn nothing_tells_of_a_card_that_is_private_to_someone_else() {
    let mut desk = Desk::default();
    desk.analyzed(1, login());
    desk.reconcile(ANA);
    let private = desk.cards()[0];
    let item = ItemId::Node(private);
    let level = Level::Private;
    desk.does(ANA, Op::SetLevel { item, level });
    // As if the first run had been clean, except that its incident gets no second card.
    desk.analyzed(1, clean());
    desk.analyzed(2, login());
    let done = desk.reconcile(BEN);
    let card = desk.cards()[1];
    let new = ReconcileFact::New {
        card,
        amount: share(40),
    };
    assert_eq!(done.facts, [run_fact(1, true), run_fact(2, false), new]);
    assert_eq!(desk.waiting(), Vec::<&Proposal>::new());
    desk.assert_nothing_new(BEN);

    // Its owner gets both, and that says nothing to the other.
    desk.reconcile(ANA);
    assert_eq!(desk.waiting().len(), 1);
    desk.assert_nothing_new(BEN);
    desk.assert_nothing_new(ANA);
}

fn is_measured(field: Field) -> bool {
    matches!(field, Field::Measured | Field::Consequences)
}

/// What Reconcile may not touch of a card.
fn kept(node: &Node) -> impl PartialEq + std::fmt::Debug + use<> {
    let mut kind = node.content.kind.clone();
    if let NodeKind::Symptom {
        time,
        measured,
        consequences,
        phases,
        affected,
        ..
    } = &mut kind
    {
        let by_person = |field| node.content.by_person.contains(&field);
        *time = time.filter(|it| it.source == TimeSource::Human);
        measured.take_if(|_| !by_person(Field::Measured));
        if !by_person(Field::Consequences) {
            consequences.clear();
        }
        phases.clear();
        affected.clear();
    }
    let entered = node.content.by_person.clone();
    let level = node.visibility.clone();
    let text = (node.content.title.clone(), node.content.body.clone());
    (kind, entered, level, text, node.home)
}

fn check(before: &Campaign, after: &Campaign, user: UserId, known: &[IncidentCard]) {
    let (old, new) = (&before.board, &after.board);
    let seen = visible_to(old, Viewer::Team(user));
    for (id, node) in old.nodes() {
        let now = &new.nodes()[id];
        assert_eq!(kept(node), kept(now));
        let is_card = known.iter().any(|it| it.card == *id);
        if !is_card || !seen.nodes().contains_key(id) {
            assert_eq!(node, now);
        }
        if node.content.by_person.iter().copied().all(is_measured) {
            assert_eq!(node.content.by_person, now.content.by_person);
        }
    }
    for (id, problem) in old.problems() {
        assert_eq!(&new.problems()[id], problem);
    }
    assert_eq!(old.links(), new.links());
    assert_eq!(old.paragraphs(), new.paragraphs());
    for (id, proposal) in old.proposals() {
        let now = &new.proposals()[id];
        if proposal != now {
            assert_eq!(proposal.actor, reconciler(user_of(&proposal.actor)));
            assert_eq!(now.status, ProposalStatus::Withdrawn);
        }
    }
    assert_eq!(&after.replayed(), new);
}

fn user_of(actor: &Actor) -> UserId {
    actor.user().unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Whatever people did with the cards before: what they entered stays, everything they don't
    /// see stays, and a second Reconcile by anyone finds nothing more to do.
    #[test]
    fn nothing_that_a_person_entered_changes(
        start in steps(),
        between in steps(),
        results in prop::collection::vec((1..4_u128, any_findings(), any::<bool>()), 1..6),
    ) {
        let campaign = walk(&start, |_, _| ());
        let mut desk = Desk { campaign, ..Desk::default() };
        let mut steps = between.chunks(between.len().div_ceil(results.len()).max(1));
        let mut next = 5_000;
        for (run, findings, is_ana) in results {
            let (user, other) = if is_ana { (ANA, BEN) } else { (BEN, ANA) };
            desk.analyzed(run, findings);
            desk.runs.sort_by_key(|(it, _)| it.run);
            for user in [user, other] {
                let before = desk.campaign.clone();
                let known = desk.known.clone();
                let done = desk.reconcile(user);
                check(&before, &desk.campaign, user, &known);
                let seen = facts_for(&desk.campaign.board, user, &done.facts);
                prop_assert_eq!(seen, done.facts);
            }
            desk.assert_nothing_new(user);
            desk.assert_nothing_new(other);
            if let Some(steps) = steps.next() {
                desk.campaign = walk_on(desk.campaign, next, steps, |_, _| ());
                next += 1_000;
            }
        }
    }
}
