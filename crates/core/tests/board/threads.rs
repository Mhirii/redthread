//! Red threads, for the team and for a client. The front end works them out by itself too, and must
//! agree. To write its cases again: `REGENERATE_TYPES=1 cargo test -p redthread-core cases`

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use redthread_core::*;
use serde_json::json;

use crate::help::*;

const WALKS: usize = 20;

/// The cards of a random board: root causes, hypotheses and symptoms, by ID.
const ROOTS: std::ops::Range<u128> = 10..13;
const IDEAS: std::ops::Range<u128> = 20..26;
const SYMPTOMS: std::ops::Range<u128> = 30..33;

fn confirm(id: u128) -> Op {
    if ROOTS.contains(&id) {
        let id = NodeId(id);
        return Op::SetCause {
            id,
            confirmed: true,
        };
    }
    Op::SetHypothesis {
        id: NodeId(id),
        verdict: Verdict::Confirmed,
    }
}

fn reopen(id: u128) -> Op {
    if ROOTS.contains(&id) {
        let id = NodeId(id);
        return Op::SetCause {
            id,
            confirmed: false,
        };
    }
    Op::SetHypothesis {
        id: NodeId(id),
        verdict: Verdict::Open,
    }
}

fn link_item(id: u128) -> ItemId {
    ItemId::Link(LinkId(id))
}

fn causes(id: u128, from: u128, to: u128, to_level: Level) -> Op {
    let mut op = link(id, from, to, LinkKind::Causes);
    if let Op::AddLink { level, .. } = &mut op {
        *level = to_level;
    }
    op
}

/// For each card and each link, numbers that say what is done with it.
type Plan = (Vec<(u8, u8, bool)>, Vec<(u8, u8, u8, bool)>);

fn plans() -> impl Strategy<Value = Plan> {
    (
        prop::collection::vec((0..10_u8, 0..10_u8, any::<bool>()), 12),
        prop::collection::vec((0..9_u8, 0..9_u8, 0..10_u8, any::<bool>()), 8..24),
    )
}

/// Two people link cards of every level. What isn't allowed is left out.
fn board_of((cards, links): &Plan) -> Campaign {
    let ids = || ROOTS.chain(IDEAS).chain(SYMPTOMS);
    let mut campaign = Campaign::default();
    let mut attempt = |ops: Vec<Op>, ana: bool| {
        let user = if ana { ANA } else { BEN };
        campaign.try_do(&person(user), ops).is_ok()
    };
    assert!(attempt(vec![add_problem(1)], true));
    for id in ids() {
        let kind = match id {
            _ if ROOTS.contains(&id) => root_cause(),
            _ if IDEAS.contains(&id) => hypothesis(),
            _ => symptom(1),
        };
        assert!(attempt(vec![add(id, kind)], true));
    }
    for (id, (confirmed, _, ana)) in ids().zip(cards) {
        if *confirmed != 0 && !SYMPTOMS.contains(&id) {
            attempt(vec![confirm(id)], *ana);
        }
    }
    let starts: Vec<u128> = ROOTS.chain(IDEAS).collect();
    let ends: Vec<u128> = IDEAS.chain(SYMPTOMS).collect();
    for (id, (from, to, private, ana)) in (100..).zip(links) {
        let (from, to) = (starts[usize::from(*from)], ends[usize::from(*to)]);
        let level = if *private == 0 {
            Level::Private
        } else {
            Level::Internal
        };
        attempt(vec![causes(id, from, to, level)], *ana);
    }
    for (id, (_, shown, ana)) in ids().zip(cards) {
        match shown {
            0 => attempt(vec![level(node(id), Level::Private)], *ana),
            1..=6 => attempt(vec![verify(node(id)), publish(node(id))], *ana),
            _ => true,
        };
    }
    for (id, (.., shown, ana)) in (100..).zip(links) {
        if *shown < 8 {
            attempt(vec![verify(link_item(id)), publish(link_item(id))], *ana);
        }
    }
    // Not checked since, so a client doesn't hear of it unless the card is internal.
    for (id, (confirmed, ..)) in ids().zip(cards) {
        if *confirmed == 1 && !SYMPTOMS.contains(&id) {
            attempt(vec![reopen(id)], true);
        }
    }
    campaign
}

/// One line for each person and board, with the threads that they see.
fn cases() -> String {
    let rng = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let mut text = String::new();
    let random = (0..WALKS).map(|_| board_of(&plans().new_tree(&mut runner).unwrap().current()));
    // Rare in the random ones.
    let boards = [(circle(), ANA), (across(), ANA)];
    for (campaign, me) in boards.into_iter().chain(random.map(|it| (it, BEN))) {
        let board = campaign.board;
        let team = visible_to(&board, Viewer::Team(me));
        let client = visible_to(&board, Viewer::Client);
        let causes = causes_for_client(&board);
        for case in [
            json!({ "me": me, "causes": null, "threads": threads(&team), "board": team }),
            json!({
                "me": me, "causes": causes, "threads": threads_for_client(&client, &causes),
                "board": client,
            }),
        ] {
            text.push_str(&case.to_string());
            text.push('\n');
        }
    }
    text
}

#[test]
fn the_committed_thread_cases_are_up_to_date() {
    // Read when the test runs, not when it is built: worktrees can share a build folder.
    let path = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../web/src/generated/thread-cases.jsonl");
    let cases = cases();
    if std::env::var_os("REGENERATE_TYPES").is_some() {
        std::fs::write(path, cases).unwrap();
        return;
    }
    assert!(
        std::fs::read_to_string(path).unwrap_or_default() == cases,
        "web/src/generated/thread-cases.jsonl differs from what this crate does.\n\
         Run: REGENERATE_TYPES=1 cargo test -p redthread-core cases"
    );
}

/// Every way from a card to a symptom, over cards that count.
fn ways(from: u128, next: &BTreeMap<u128, Vec<u128>>) -> Vec<Vec<u128>> {
    if SYMPTOMS.contains(&from) {
        return vec![vec![from]];
    }
    let further = next.get(&from).into_iter().flatten();
    let ways = further.flat_map(|to| ways(*to, next));
    ways.map(|way| [vec![from], way].concat()).collect()
}

/// The pairs a client should get, by walking every single way. Slow, and simple to follow.
fn expected_pairs(board: &Board) -> (BTreeSet<CausePair>, BTreeSet<CausePair>) {
    let is_public = |id: NodeId| {
        let node = &board.nodes()[&id];
        matches!(node.visibility, Visibility::Public { .. })
    };
    let is_internal = |id: NodeId| matches!(board.nodes()[&id].visibility, Visibility::Internal);
    // A public card counts as it was when it was shown, and only a confirmed one can be.
    let counts = |id: NodeId| {
        let kind = &board.nodes()[&id].content.kind;
        let confirmed = matches!(
            kind,
            NodeKind::Hypothesis {
                status: HypothesisStatus::Confirmed { .. },
                ..
            }
        );
        is_public(id) || (is_internal(id) && confirmed)
    };
    let mut direct = BTreeSet::new();
    let mut next: BTreeMap<u128, Vec<u128>> = BTreeMap::new();
    for link in board.links().values() {
        let (from, to) = (link.from, link.to);
        let shown = matches!(link.visibility, Visibility::Public { .. });
        if shown {
            direct.insert(CausePair { from, to });
        }
        let hidden =
            matches!(link.visibility, Visibility::Internal) && !(is_public(from) && is_public(to));
        if (shown || hidden) && counts(from) && counts(to) {
            next.entry(from.0).or_default().push(to.0);
        }
    }
    let mut red = BTreeSet::new();
    for root in ROOTS.filter(|id| is_public(NodeId(*id))) {
        for way in ways(root, &next) {
            if !is_public(NodeId(way[way.len() - 1])) {
                continue;
            }
            let seen: Vec<NodeId> = way.into_iter().map(NodeId).collect();
            let seen: Vec<NodeId> = seen.into_iter().filter(|id| is_public(*id)).collect();
            red.extend(seen.windows(2).map(|pair| CausePair {
                from: pair[0],
                to: pair[1],
            }));
        }
    }
    (direct.union(&red).copied().collect(), red)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// A pair for each public link and each internal step on a thread, sorted, each once, and
    /// nothing else.
    #[test]
    fn a_client_gets_exactly_the_pairs_of_what_they_may_know(plan in plans()) {
        let board = board_of(&plan).board;
        let (all, red) = expected_pairs(&board);
        let causes = causes_for_client(&board);
        prop_assert_eq!(&causes, &all.into_iter().collect::<Vec<_>>());
        let client = visible_to(&board, Viewer::Client);
        let threads = threads_for_client(&client, &causes);
        let threads: BTreeSet<_> = threads
            .into_iter()
            .map(|thread| CausePair { from: thread.cause, to: thread.effect })
            .collect();
        prop_assert_eq!(threads, red);
        for pair in &causes {
            prop_assert!(client.nodes().contains_key(&pair.from));
            prop_assert!(client.nodes().contains_key(&pair.to));
        }
        let kinds = client.links().values().map(|link| link.content.kind);
        prop_assert!(kinds.into_iter().all(|kind| kind != LinkKind::Causes));
    }
}

fn pair(from: u128, to: u128) -> CausePair {
    CausePair {
        from: NodeId(from),
        to: NodeId(to),
    }
}

fn thread(cause: u128, effect: u128, step: u32) -> Thread {
    Thread {
        cause: NodeId(cause),
        effect: NodeId(effect),
        step,
    }
}

fn show(item: ItemId) -> Vec<Op> {
    vec![verify(item), publish(item)]
}

/// A confirmed root cause and a symptom that a client sees, and a confirmed internal hypothesis.
fn three_cards() -> Campaign {
    let mut campaign = Campaign::default();
    let ops = vec![
        add_problem(1),
        add(10, root_cause()),
        add(20, hypothesis()),
        add(30, symptom(1)),
        confirm(10),
        confirm(20),
    ];
    campaign.try_do(&person(ANA), ops).unwrap();
    for id in [10, 30] {
        campaign.try_do(&person(ANA), show(node(id))).unwrap();
    }
    campaign
}

fn seen(campaign: &Campaign) -> (Vec<CausePair>, Vec<Thread>) {
    let causes = causes_for_client(&campaign.board);
    let client = visible_to(&campaign.board, Viewer::Client);
    let threads = threads_for_client(&client, &causes);
    (causes, threads)
}

/// With the internal hypothesis between the other two.
fn across() -> Campaign {
    let mut campaign = three_cards();
    let ops = vec![
        causes(100, 10, 20, Level::Internal),
        causes(101, 20, 30, Level::Internal),
    ];
    campaign.try_do(&person(ANA), ops).unwrap();
    campaign
}

/// And another hypothesis beside it, in a circle that only Ana can see.
fn circle() -> Campaign {
    let mut campaign = across();
    let ops = vec![
        add(21, hypothesis()),
        confirm(21),
        causes(102, 21, 20, Level::Private),
    ];
    campaign.try_do(&person(ANA), ops).unwrap();
    // Ben can't know that this closes it.
    let back = vec![causes(103, 20, 21, Level::Internal)];
    campaign.try_do(&person(BEN), back).unwrap();
    campaign
}

#[test]
fn a_thread_across_an_internal_step_is_the_same_as_a_link() {
    let ana = person(ANA);
    let mut across = across();
    // The work on it is as hidden as the card.
    across.try_do(&person(BEN), vec![retitle(20, "A")]).unwrap();
    let mut direct = three_cards();
    let link = causes(100, 10, 30, Level::Internal);
    direct.try_do(&person(BEN), vec![link]).unwrap();
    assert_eq!(seen(&direct), (Vec::new(), Vec::new()));
    direct.try_do(&ana, show(link_item(100))).unwrap();

    let everything = |campaign: &Campaign| {
        let client = visible_to(&campaign.board, Viewer::Client);
        let histories = [10, 20, 30].map(|id| {
            let history = history(&campaign.log, Viewer::Client, NodeId(id)).unwrap();
            serde_json::to_string(&history).unwrap()
        });
        let board = serde_json::to_string(&client).unwrap();
        (seen(campaign), board, client.people(), histories)
    };
    assert_eq!(everything(&across), everything(&direct));
    assert_eq!(seen(&across), (vec![pair(10, 30)], vec![thread(10, 30, 0)]));
    let team = visible_to(&across.board, Viewer::Team(BEN));
    assert_eq!(threads(&team), [thread(10, 20, 1), thread(20, 30, 0)]);

    // Both at once are still one pair.
    across
        .try_do(&ana, vec![causes(102, 10, 30, Level::Internal)])
        .unwrap();
    across.try_do(&ana, show(link_item(102))).unwrap();
    assert_eq!(seen(&across).0, [pair(10, 30)]);
}

#[test]
fn an_unchecked_edit_changes_no_thread_of_a_client() {
    let mut campaign = three_cards();
    let ops = vec![causes(100, 10, 30, Level::Internal)];
    campaign.try_do(&person(ANA), ops).unwrap();
    campaign.try_do(&person(ANA), show(link_item(100))).unwrap();
    let before = seen(&campaign);
    assert_eq!(before.1, [thread(10, 30, 0)]);
    campaign.try_do(&person(ANA), vec![reopen(10)]).unwrap();
    assert_eq!(seen(&campaign), before);
    let team = visible_to(&campaign.board, Viewer::Team(ANA));
    assert_eq!(threads(&team), []);
}

#[test]
fn an_internal_root_cause_leaves_a_client_only_the_public_link() {
    let mut campaign = across();
    campaign.try_do(&person(ANA), show(node(20))).unwrap();
    for id in [100, 101] {
        campaign.try_do(&person(ANA), show(link_item(id))).unwrap();
    }
    assert_eq!(seen(&campaign).1.len(), 2);
    let hide = vec![level(node(10), Level::Internal)];
    campaign.try_do(&person(ANA), hide).unwrap();
    assert_eq!(seen(&campaign), (vec![pair(20, 30)], Vec::new()));
}

#[test]
fn only_the_owner_of_a_private_card_has_a_thread_over_it() {
    let mut campaign = three_cards();
    let ops = vec![
        level(node(20), Level::Private),
        causes(100, 10, 20, Level::Private),
        causes(101, 20, 30, Level::Private),
    ];
    campaign.try_do(&person(ANA), ops).unwrap();
    let of = |user| threads(&visible_to(&campaign.board, Viewer::Team(user)));
    assert_eq!(of(ANA), [thread(10, 20, 1), thread(20, 30, 0)]);
    assert_eq!(of(BEN), []);
    assert_eq!(seen(&campaign), (Vec::new(), Vec::new()));
}

#[test]
fn a_circle_of_private_links_ends() {
    let campaign = circle();
    let of = |user| threads(&visible_to(&campaign.board, Viewer::Team(user)));
    let all = [
        thread(10, 20, 1),
        thread(20, 21, 2),
        thread(20, 30, 0),
        thread(21, 20, 1),
    ];
    assert_eq!(of(ANA), all);
    assert_eq!(of(BEN), [all[0], all[2]]);
}
