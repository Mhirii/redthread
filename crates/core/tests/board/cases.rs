//! Boards and answers for the front end, which applies changes and checks links by itself before
//! the server answers. It must agree with this crate. To write them again:
//! `REGENERATE_TYPES=1 cargo test -p redthread-core cases`

use std::path::PathBuf;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use redthread_core::*;
use serde_json::{Map, Value, json};

use crate::help::*;
use crate::properties::{steps, walk};
use crate::who::all_names;

/// One record of each op, since a few are rare in the random batches.
const EACH: &str = include_str!("../format/v5.jsonl");

const WALKS: usize = 6;

const KINDS: [LinkKind; 9] = [
    LinkKind::Supports,
    LinkKind::Contradicts,
    LinkKind::About,
    LinkKind::Causes,
    LinkKind::Fixes,
    LinkKind::Answers,
    LinkKind::Recurs,
    LinkKind::Affects,
    LinkKind::Needs,
];

/// What differs between two boards, by item. Null for one that is gone.
fn changed(before: &Value, after: &Value) -> Value {
    let mut parts = Map::new();
    for (name, now) in after.as_object().unwrap() {
        let Some(now) = now.as_object() else { continue };
        let was = before[name].as_object().unwrap();
        let mut items = Map::new();
        for (id, item) in now {
            if was.get(id) != Some(item) {
                items.insert(id.clone(), item.clone());
            }
        }
        for id in was.keys().filter(|id| !now.contains_key(*id)) {
            items.insert(id.clone(), Value::Null);
        }
        if !items.is_empty() {
            parts.insert(name.clone(), Value::Object(items));
        }
    }
    Value::Object(parts)
}

/// The front end's name for each reason to refuse a new link.
fn answer(result: Result<(Board, Vec<OpRecord>), OpError>) -> Option<&'static str> {
    let error = result.err()?;
    Some(match error {
        OpError::NotFound => "not_found",
        OpError::LinkToItself => "link_to_itself",
        OpError::PairNotAllowed => "pair_not_allowed",
        OpError::SameRun => "same_run",
        OpError::DuplicateLink => "duplicate_link",
        OpError::Circle => "circle",
        other => panic!("a new link was refused with {other:?}"),
    })
}

fn link_case(
    board: &Board,
    user: UserId,
    kind: LinkKind,
    from: NodeId,
    to: NodeId,
) -> (Value, Option<&'static str>) {
    let batch = Batch {
        id: BatchId(u128::MAX),
        campaign: CAMPAIGN,
        actor: person(user),
        at: Timestamp::from_millis(0),
    };
    let op = link(u128::MAX, from.0, to.0, kind);
    let answer = answer(change(board, &batch, Action::Do(vec![op])));
    let case = json!({"user": user, "kind": kind, "from": from, "to": to, "answer": answer});
    (case, answer)
}

/// One line per change, with what it changed, then one per link.
fn cases() -> String {
    let rng = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let mut text = String::new();
    let mut answers = std::collections::BTreeSet::new();
    let mut done = std::collections::BTreeSet::new();
    let mut write = |line: &Value| {
        text.push_str(&line.to_string());
        text.push('\n');
    };
    let (each, _) = EACH.trim_end().rsplit_once('\n').unwrap();
    let each = each.lines().map(|line| read_record(line).unwrap());
    let mut logs: Vec<Vec<OpRecord>> = vec![each.collect()];
    // Three in a row, or the random ones below could miss a circle.
    let mut chain = Campaign::default();
    let mut ops = vec![add_problem(1)];
    ops.extend([2, 3, 4].map(|id| add(id, hypothesis())));
    ops.extend([(5, 2, 3), (6, 3, 4)].map(|(id, from, to)| link(id, from, to, LinkKind::Causes)));
    chain.try_do(&person(ANA), ops).unwrap();
    logs.push(chain.log);
    for _ in 0..WALKS {
        let steps = steps().new_tree(&mut runner).unwrap().current();
        logs.push(walk(&steps, |_, _| {}).log);
    }
    for log in logs {
        write(&json!({"start": true}));
        let mut board = Board::default();
        for record in &log {
            done.insert(record.op.name());
            let after = apply(&board, record).unwrap();
            let [was, now] = [&board, &after].map(|board| serde_json::to_value(board).unwrap());
            let mut record = serde_json::to_value(record).unwrap();
            // Never leaves the server.
            record.as_object_mut().unwrap().remove("before");
            if record["op"]["type"] == "restore" {
                record["op"].as_object_mut().unwrap().remove("parts");
            }
            write(&json!({"record": record, "changed": changed(&was, &now)}));
            board = after;
        }

        let nodes: Vec<NodeId> = board.nodes().keys().copied().collect();
        let mut ask = |user, kind, from, to| {
            let (case, answer) = link_case(&board, user, kind, from, to);
            answers.insert(answer);
            write(&json!({"link": case}));
        };
        for link in board.links().values() {
            for user in [ANA, BEN] {
                ask(user, link.content.kind, link.from, link.to);
                ask(user, link.content.kind, link.to, link.from);
            }
        }
        let symptoms = nodes.iter().filter(|id| {
            let kind = &board.nodes()[id].content.kind;
            matches!(kind, NodeKind::Symptom { .. })
        });
        let symptoms: Vec<NodeId> = symptoms.copied().take(4).collect();
        for from in &symptoms {
            for to in &symptoms {
                ask(ANA, LinkKind::Recurs, *from, *to);
            }
        }
        // One card of each kind to a question, or the random ones below could miss some.
        let of = |wanted: fn(&NodeKind) -> bool| {
            let mut found = board.nodes().values();
            found
                .find(|node| wanted(&node.content.kind))
                .map(|node| node.id)
        };
        let question = of(|kind| matches!(kind, NodeKind::OpenQuestion { .. }));
        let cards = [
            of(|kind| matches!(kind, NodeKind::Symptom { .. })),
            of(|kind| matches!(kind, NodeKind::Hypothesis { .. })),
            of(|kind| matches!(kind, NodeKind::RootCause { .. })),
            of(|kind| matches!(kind, NodeKind::Recommendation { .. })),
        ];
        for (from, to) in cards.into_iter().flatten().zip(question.iter().cycle()) {
            ask(ANA, LinkKind::Needs, from, *to);
        }
        let some = (
            0..nodes.len(),
            0..nodes.len(),
            0..KINDS.len(),
            any::<bool>(),
        );
        for _ in 0..150 {
            let (from, to, kind, ana) = some.new_tree(&mut runner).unwrap().current();
            let user = if ana { ANA } else { BEN };
            ask(user, KINDS[kind], nodes[from], nodes[to]);
        }
    }
    // Each reason, and none.
    assert_eq!(answers.len(), 7, "{answers:?}");
    let missing: Vec<_> = all_names()
        .into_iter()
        .filter(|name| !done.contains(name.as_str()))
        .collect();
    assert!(missing.is_empty(), "no case for {missing:?}");
    text
}

#[test]
fn the_committed_cases_are_up_to_date() {
    // Read when the test runs, not when it is built: worktrees can share a build folder.
    let path = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../web/src/generated/board-cases.jsonl");
    let cases = cases();
    if std::env::var_os("REGENERATE_TYPES").is_some() {
        std::fs::write(path, cases).unwrap();
        return;
    }
    assert!(
        std::fs::read_to_string(path).unwrap_or_default() == cases,
        "web/src/generated/board-cases.jsonl differs from what this crate does.\n\
         Run: REGENERATE_TYPES=1 cargo test -p redthread-core cases"
    );
}
