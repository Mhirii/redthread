//! What a report may rest on.

use std::collections::BTreeSet;

use redthread_core::{
    Board, HypothesisStatus, Node, NodeId, NodeKind, ReportVersion, Thread, UserId, Viewer,
    causes_for_client, threads, threads_for_client, visible_to,
};

/// An editor who owns nothing, so they see every card but the private ones.
const NOBODY: UserId = UserId(0);

/// The board as the readers of one version see it.
#[derive(Clone, Debug)]
pub struct Sight {
    pub version: ReportVersion,
    pub board: Board,
    pub threads: Vec<Thread>,
    /// What is confirmed right now. A client can still see a card as it was before.
    pub confirmed: BTreeSet<NodeId>,
}

impl Sight {
    /// From the whole board. A report is for more than one person, so not even the private cards
    /// of whoever asks for it are in it.
    pub fn new(board: &Board, version: ReportVersion) -> Self {
        let now = board.nodes();
        let confirmed = board.nodes().values().filter(|node| is_confirmed(node));
        let mut confirmed: BTreeSet<NodeId> = confirmed.map(|node| node.id).collect();
        let (board, threads) = match version {
            ReportVersion::Internal => {
                let seen = visible_to(board, Viewer::Team(NOBODY));
                let threads = threads(&seen);
                (seen, threads)
            }
            ReportVersion::Client => {
                let seen = visible_to(board, Viewer::Client);
                let threads = threads_for_client(&seen, &causes_for_client(board));
                (seen, threads)
            }
        };
        // A client can still see a cause that is only an idea now.
        confirmed.retain(|id| {
            let was_cause = board.nodes().get(id).is_some_and(is_cause);
            !was_cause || now.get(id).is_some_and(is_cause)
        });
        Self {
            version,
            board,
            threads,
            confirmed,
        }
    }

    /// A symptom, or an idea or cause that is confirmed both for the reader and right now.
    pub(crate) fn proven(&self, id: NodeId) -> Option<&Node> {
        let node = self.board.nodes().get(&id)?;
        let is_symptom = matches!(node.content.kind, NodeKind::Symptom { .. });
        let is_proven = is_symptom || (is_confirmed(node) && self.confirmed.contains(&id));
        is_proven.then_some(node)
    }

    pub(crate) fn causes(&self) -> impl Iterator<Item = &Node> {
        let nodes = self.board.nodes().values();
        let causes = nodes.filter(|node| is_cause(node));
        causes.filter(|node| self.proven(node.id).is_some())
    }

    /// The proven cards that a cause leads to, itself included.
    pub(crate) fn chain(&self, cause: NodeId) -> BTreeSet<NodeId> {
        let mut found = BTreeSet::from([cause]);
        let mut next = vec![cause];
        while let Some(from) = next.pop() {
            for thread in self.threads.iter().filter(|it| it.cause == from) {
                if self.proven(thread.effect).is_some() && found.insert(thread.effect) {
                    next.push(thread.effect);
                }
            }
        }
        found
    }
}

fn is_cause(node: &Node) -> bool {
    matches!(node.content.kind, NodeKind::RootCause { .. })
}

fn is_confirmed(node: &Node) -> bool {
    matches!(
        node.content.kind,
        NodeKind::Hypothesis {
            status: HypothesisStatus::Confirmed { .. },
            ..
        } | NodeKind::RootCause {
            confirmed: Some(_),
            ..
        }
    )
}
