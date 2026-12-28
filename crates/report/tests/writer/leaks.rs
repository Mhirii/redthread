//! Random boards with a marker in every card. Threads are random too, and run through cards that
//! the reader can't see or that nothing proves: whatever they say, the writer has to stay silent.

use proptest::prelude::*;
use redthread_core::ReportVersion::{Client, Internal};
use redthread_core::*;

use crate::help::*;

#[derive(Clone, Debug)]
struct Card {
    kind: u8,
    level: u8,
    /// Changed after it was published, reopened, or neither.
    since: u8,
}

fn card() -> impl Strategy<Value = Card> {
    (0..9_u8, 0..4_u8, 0..4_u8).prop_map(|(kind, level, since)| Card { kind, level, since })
}

fn marker(at: usize, what: &str) -> String {
    format!("marker{what}{at}x")
}

const OPEN: &str = "open";
const RULED_OUT: &str = "ruledout";
const QUESTION: &str = "question";
const PRIVATE: &str = "private";
const INTERNAL: &str = "internal";
const NOT_CHECKED: &str = "unchecked";
const EVIDENCE: &str = "evidence";
const FINE: &str = "fine";

/// Adds a card with the marker of the worst that is true of it.
fn put(desk: &mut Desk, at: usize, card: &Card) {
    let id = 100 + at as u128;
    let (kind, verdict) = match card.kind {
        0 | 1 => (symptom(LOAD, i64::try_from(at).unwrap()), None),
        2 | 3 => (hypothesis(), Some(Verdict::Confirmed)),
        4 | 5 => (root_cause(), Some(Verdict::Confirmed)),
        6 => {
            let reason = marker(at, RULED_OUT);
            (hypothesis(), Some(Verdict::RuledOut { reason }))
        }
        7 => (recommendation(), None),
        _ => (
            NodeKind::OpenQuestion {
                impact: 50,
                answer: None,
                run: None,
                element: None,
            },
            None,
        ),
    };
    let is_cause = matches!(kind, NodeKind::RootCause { .. });
    let is_idea = matches!(card.kind, 2..=5);
    let is_public = card.level > 1 && card.kind != 6 && card.kind != 8;
    let reopened = is_idea && card.since == 1;
    let word = match card {
        Card { level: 0, .. } => PRIVATE,
        Card { kind: 6, .. } => RULED_OUT,
        Card { kind: 8, .. } => QUESTION,
        _ if reopened => OPEN,
        _ if is_public => FINE,
        _ => INTERNAL,
    };
    let mark = marker(at, word);
    let level = match card.level {
        0 => Level::Private,
        _ => Level::Internal,
    };
    let mut ops = vec![add(
        id,
        &format!("T {mark}"),
        &format!("B {mark}"),
        kind,
        level,
    )];
    let decide = |confirmed| match is_cause {
        true => Op::SetCause {
            id: NodeId(id),
            confirmed,
        },
        false => Op::SetHypothesis {
            id: NodeId(id),
            verdict: if confirmed {
                Verdict::Confirmed
            } else {
                Verdict::Open
            },
        },
    };
    match verdict {
        Some(Verdict::Confirmed) => ops.push(decide(true)),
        Some(verdict) => ops.push(Op::SetHypothesis {
            id: NodeId(id),
            verdict,
        }),
        None => {}
    }
    if is_public {
        ops.extend([
            Op::Verify { item: node(id) },
            Op::Publish { item: node(id) },
        ]);
    }
    if reopened {
        ops.push(decide(false));
    } else if is_public && card.since == 2 {
        ops.push(Op::EditNode {
            id: NodeId(id),
            title: None,
            body: Some(marker(at, NOT_CHECKED)),
        });
    }
    let supports = Op::AddNode {
        id: NodeId(id + 1_000),
        home: None,
        level: Some(level),
        content: NodeContent {
            title: marker(at, EVIDENCE),
            body: marker(at, EVIDENCE),
            kind: NodeKind::Evidence {
                run: Some(LOAD),
                time: None,
                content: EvidenceContent::Text {
                    text: marker(at, EVIDENCE),
                },
                strokes: Vec::new(),
                body_by: Filled::Person,
            },
            by_person: [].into(),
        },
    };
    ops.push(supports);
    desk.act(ops).unwrap();
}

proptest! {
    #[test]
    fn nothing_hidden_or_unproven_is_in_a_report(
        cards in proptest::collection::vec(card(), 1..12),
        ends in proptest::collection::vec((0..12_u128, 0..12_u128, 0..3_u8), 0..30),
    ) {
        let mut desk = Desk::default();
        desk.act(vec![problem()]).unwrap();
        for (at, card) in cards.iter().enumerate() {
            put(&mut desk, at, card);
        }
        for (at, (from, to, publish)) in ends.iter().enumerate() {
            let kinds = [LinkKind::Causes, LinkKind::Fixes];
            for (more, kind) in kinds.into_iter().enumerate() {
                let id = (at * 2 + more) as u128 + 1;
                // Most pairs don't fit, and those stay out.
                if desk.act(vec![link(id, 100 + from, 100 + to, kind)]).is_ok() && *publish > 0 {
                    let item = ItemId::Link(LinkId(id));
                    let _ = desk.act(vec![Op::Verify { item }, Op::Publish { item }]);
                }
            }
        }
        let threads: Vec<_> = ends
            .iter()
            .map(|(from, to, step)| (100 + from, 100 + to, u32::from(*step)))
            .collect();
        for version in [Internal, Client] {
            let sight = desk.sight(version, &threads);
            let text = file(&sight, &runs(true), Some(&limits()), version);
            // The board takes all of it, and a second time there is nothing to do.
            let written = report(&sight, &runs(true), Some(&limits()));
            let paragraphs = desk.update(&written, version);
            prop_assert!(!paragraphs.is_empty());
            prop_assert_eq!(desk.update(&written, version), []);
            let paragraphs = format!("{paragraphs:?}");
            let mut hidden = vec![OPEN, RULED_OUT, QUESTION, PRIVATE, EVIDENCE];
            if version == Client {
                hidden.extend([INTERNAL, NOT_CHECKED]);
            }
            for word in hidden {
                let is_told = text.contains(&format!("marker{word}"));
                prop_assert!(!is_told, "{word} in the {version:?} version: {text}");
                let is_told = paragraphs.contains(&format!("marker{word}"));
                prop_assert!(!is_told, "{word} in {version:?}: {paragraphs}");
            }
            // Or the test would pass with an empty report.
            for cause in sight.board.nodes().values() {
                let is_cause = matches!(cause.content.kind, NodeKind::RootCause { confirmed: Some(_), .. });
                if is_cause && sight.confirmed.contains(&cause.id) {
                    prop_assert!(text.contains(&cause.content.title));
                }
            }
        }
    }
}
