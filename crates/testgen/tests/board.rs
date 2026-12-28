//! The board of the front end's demo is committed. To write it again:
//! `REGENERATE_TYPES=1 cargo test -p redthread-testgen --test board`
#![allow(clippy::unwrap_used, reason = "test helpers")]

use std::path::PathBuf;

use redthread_core::{Board, HypothesisStatus, LinkKind, Node, NodeId, NodeKind, Op};
use redthread_testgen::board::forty_incidents;

#[test]
fn the_committed_board_is_up_to_date() {
    // Read when the test runs, not when it is built: worktrees can share a build folder.
    let path = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../../web/src/generated/forty-incidents.json");
    let text = forty_incidents().unwrap();
    if std::env::var_os("REGENERATE_TYPES").is_some() {
        std::fs::write(path, text).unwrap();
        return;
    }
    assert!(
        std::fs::read_to_string(path).unwrap_or_default() == text,
        "web/src/generated/forty-incidents.json differs from what this crate writes.\n\
         Run: REGENERATE_TYPES=1 cargo test -p redthread-testgen --test board"
    );
}

#[test]
fn it_is_as_large_as_a_board_gets() {
    let demo: serde_json::Value = serde_json::from_str(&forty_incidents().unwrap()).unwrap();
    let board: Board = serde_json::from_value(demo["board"].clone()).unwrap();
    assert_eq!(board.problems().len(), 40);

    let cards = board.nodes().values().filter(|node| node.home.is_some());
    let suggested = board.proposals().values().flat_map(|it| &it.ops);
    let suggested = suggested.filter(|op| matches!(op, Op::AddNode { .. }));
    assert_eq!(cards.count() + suggested.count(), 200);

    let proven = |id: NodeId| {
        let Node { content, .. } = &board.nodes()[&id];
        match &content.kind {
            NodeKind::Hypothesis { status, .. } => {
                matches!(status, HypothesisStatus::Confirmed { .. })
            }
            NodeKind::RootCause { confirmed, .. } => confirmed.is_some(),
            _ => true,
        }
    };
    let threads = board.links().values().filter(|link| {
        link.content.kind == LinkKind::Causes && proven(link.from) && proven(link.to)
    });
    assert_eq!(threads.count(), 50);
}
