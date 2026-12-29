//! What each person gets of a board, and what differs between two of those.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::rules::joins;
use super::sight::Subject;
use super::stale::Need;
use super::{
    Actor, Board, Consequence, EvidenceContent, FileId, Filled, HypothesisStatus, Link,
    LinkContent, LinkId, LinkKind, Measured, Node, NodeContent, NodeId, NodeKind, ObservedTime, Op,
    Paragraph, ParagraphId, Problem, ProblemId, ProblemName, Proposal, ProposalId, ProposalStatus,
    RunId, Seq, Source, Stamp, TimeSource, Verification, Visibility,
};
use crate::UserId;

/// Who a board is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    /// An editor or an admin.
    Team(UserId),
    /// Anyone with the view role.
    Client,
}

/// The board as this person may see it. Whatever leaves the server goes through here.
pub fn visible_to(board: &Board, viewer: Viewer) -> Board {
    match viewer {
        Viewer::Team(user) => for_team(board, user),
        Viewer::Client => for_client(board),
    }
}

fn kept<I: Copy + Ord, T: Clone>(
    all: &BTreeMap<I, T>,
    keep: impl Fn(I, &T) -> bool,
) -> BTreeMap<I, T> {
    let kept = all.iter().filter(|(id, item)| keep(**id, item));
    kept.map(|(id, item)| (*id, item.clone())).collect()
}

fn for_team(board: &Board, user: UserId) -> Board {
    let user = Some(user);
    let shows = |paragraph: &Paragraph| {
        let cards = paragraph.rests_on.iter().copied();
        let mut cards = cards.chain(paragraph.section.card());
        // One that is gone hides nothing: the text only says that it changed since.
        cards.all(|id| !board.nodes.contains_key(&id) || board.node_for(user, id).is_ok())
    };
    let suggests = |id: ProposalId, proposal: &Proposal| {
        let sees = |(subject, need)| match subject {
            Subject::Paragraph(id) => board.paragraphs.get(&id).is_none_or(shows),
            // Nobody is left to say whether it was private.
            _ if proposal.actor.user().is_none() => need == Need::SameIfThere || board.has(subject),
            _ => true,
        };
        // What it added can have become private since. Once that is gone, nobody can tell.
        let accepted = proposal.status == ProposalStatus::Accepted;
        let shows_added = |added| {
            if board.has(added) {
                board.sees(user, added)
            } else {
                !accepted || proposal.actor.user() == user
            }
        };
        board.proposal_for(user, id).is_ok()
            && proposal.touches().into_iter().all(sees)
            && proposal.ops.iter().filter_map(Op::adds).all(shows_added)
    };
    let mut proposals = kept(&board.proposals, suggests);
    for proposal in proposals.values_mut() {
        // A card that is gone goes too: nobody is left to say whether it was private.
        let sees = |id: &NodeId| board.node_for(user, *id).is_ok();
        proposal.rests_on.retain(sees);
    }
    Board {
        seq: board.seq,
        problems: kept(&board.problems, |id, _| board.problem_for(user, id).is_ok()),
        nodes: kept(&board.nodes, |id, _| board.node_for(user, id).is_ok()),
        links: kept(&board.links, |_, link| board.sees_link(user, link)),
        paragraphs: kept(&board.paragraphs, |_, paragraph| shows(paragraph)),
        proposals,
    }
}

/// Only what is public, as it was last checked. Nothing in it tells of an AI, a guess, a position
/// in the log or anything the client doesn't see.
fn for_client(board: &Board) -> Board {
    let public = board.nodes.values().filter_map(|node| {
        let (content, verified) = published(&node.visibility)?;
        Some((node, content, verified))
    });
    let runs: BTreeSet<RunId> = public
        .clone()
        // A client doesn't read which run a question is about.
        .filter(|(_, content, _)| !matches!(content.kind, NodeKind::OpenQuestion { .. }))
        .flat_map(|(_, content, _)| content.kind.about_runs())
        .collect();
    let nodes: BTreeMap<NodeId, Node> = public
        .map(|(node, content, verified)| {
            let content = card_for_client(content, verified, &runs);
            let node = Node {
                id: node.id,
                added: stamp_for_client(&node.added, verified),
                suggested_by: None,
                home: node.home,
                visibility: Visibility::Public {
                    shown: content.clone(),
                    verified,
                },
                verified: Some(verified),
                was_checked: true,
                content,
                content_seq: Seq(0),
            };
            (node.id, node)
        })
        .collect();

    let homes: BTreeSet<ProblemId> = nodes
        .values()
        .filter_map(|node| node.home.map(|home| home.problem))
        .collect();
    let problems = homes.iter().filter_map(|id| {
        let problem = board.problems.get(id)?;
        Some((*id, problem_for_client(problem)))
    });

    // Those that say what causes what go out as pairs: see `causes_for_client`.
    let links = links_for_client(board, &nodes)
        .filter(|link| link.content.kind != LinkKind::Causes)
        .map(|link| (link.id, link))
        .collect();

    Board {
        seq: Seq(0),
        problems: problems.collect(),
        links,
        nodes,
        paragraphs: BTreeMap::new(),
        proposals: BTreeMap::new(),
    }
}

/// The public links between cards that the client sees, given as they see them.
pub(super) fn links_for_client(
    board: &Board,
    nodes: &BTreeMap<NodeId, Node>,
) -> impl Iterator<Item = Link> {
    board.links.values().filter_map(|link| {
        let (content, verified) = published(&link.visibility)?;
        let (from, to) = (nodes.get(&link.from)?, nodes.get(&link.to)?);
        // The kind of a card can have changed since someone last checked it.
        if !joins(content.kind, &from.content.kind, &to.content.kind) {
            return None;
        }
        let content = LinkContent {
            kind: content.kind,
            // No screen shows it to whoever makes the card public.
            rationale: String::new(),
            rationale_by: Filled::Person,
            side_by: Filled::Person,
        };
        Some(Link {
            id: link.id,
            added: stamp_for_client(&link.added, verified),
            suggested_by: None,
            from: link.from,
            to: link.to,
            visibility: Visibility::Public {
                shown: content.clone(),
                verified,
            },
            verified: Some(verified),
            was_checked: true,
            content,
            content_seq: Seq(0),
        })
    })
}

fn published<T>(visibility: &Visibility<T>) -> Option<(&T, Verification)> {
    match visibility {
        Visibility::Public { shown, verified } => Some((shown, *verified)),
        Visibility::Private { .. } | Visibility::Internal => None,
    }
}

/// It holds a card that the client sees, so it shows even while its name isn't public.
fn problem_for_client(problem: &Problem) -> Problem {
    let public = published(&problem.visibility);
    let name = ProblemName {
        text: public.map_or_else(String::new, |(name, _)| name.text.clone()),
        by: Filled::Person,
    };
    let verified = public.map(|(_, verified)| verified);
    Problem {
        id: problem.id,
        name: name.clone(),
        place: problem.place,
        visibility: match verified {
            Some(verified) => Visibility::Public {
                shown: name,
                verified,
            },
            None => Visibility::Internal,
        },
        verified,
        was_checked: true,
        content_seq: Seq(0),
    }
}

/// The person behind it, or else the one who checked it.
fn stamp_for_client(stamp: &Stamp, verified: Verification) -> Stamp {
    Stamp {
        by: Actor::Person {
            user: stamp.by.user().unwrap_or(verified.by),
        },
        at: stamp.at,
        seq: Seq(0),
    }
}

fn card_for_client(
    content: &NodeContent,
    verified: Verification,
    runs: &BTreeSet<RunId>,
) -> NodeContent {
    let mut content = content.clone();
    content.by_person.clear();
    let by_a_person = |stamp: &mut Stamp| *stamp = stamp_for_client(stamp, verified);
    let sure = |time: &mut Option<ObservedTime>| {
        if let Some(time) = time {
            time.source = TimeSource::Human;
        }
    };
    // Every kind and field is named, so that a new one can't be forgotten here.
    match &mut content.kind {
        NodeKind::Symptom {
            run: _,
            time,
            measured,
            consequences,
            phases: _,
            affected: _,
            codes: _,
            cut_off: _,
        } => {
            sure(time);
            if let Some(Measured {
                metric: _,
                value: _,
                limit: _,
                per_run,
                without_consequences: _,
                normal: _,
            }) = measured
            {
                per_run.retain(|(run, _)| runs.contains(run));
            }
            for Consequence {
                element: _,
                name: _,
                failed_samples: _,
                skipped_samples: _,
                via,
            } in consequences
            {
                via.clear();
            }
        }
        NodeKind::Evidence {
            run: _,
            time,
            content,
            strokes: _,
            body_by,
        } => {
            sure(time);
            *body_by = Filled::Person;
            match content {
                EvidenceContent::File { file } => *file = FileId(0),
                EvidenceContent::Drawing { kind: _, source } => {
                    *source = Source::Query { sql: String::new() };
                }
                EvidenceContent::Text { text: _ } => {}
            }
        }
        NodeKind::Hypothesis {
            runs: _,
            status,
            would_settle,
            left_out: _,
        } => match status {
            HypothesisStatus::Open => {}
            HypothesisStatus::Confirmed { by } | HypothesisStatus::RuledOut { reason: _, by } => {
                // The board shows it only while the question is open.
                would_settle.clear();
                by_a_person(by);
            }
        },
        NodeKind::RootCause {
            runs: _,
            confirmed,
            left_out: _,
        } => {
            if let Some(by) = confirmed {
                by_a_person(by);
            }
        }
        NodeKind::OpenQuestion {
            impact: _,
            answer,
            run,
            element,
        } => {
            *run = None;
            *element = None;
            if let Some(answer) = answer {
                by_a_person(&mut answer.by);
            }
        }
        NodeKind::Recommendation { .. } | NodeKind::Change { .. } | NodeKind::Note => {}
    }
    content
}

impl Board {
    /// The runs its cards are about.
    pub fn runs(&self) -> BTreeSet<RunId> {
        let kinds = self.nodes.values().map(|node| &node.content.kind);
        kinds.flat_map(NodeKind::about_runs).collect()
    }

    /// Everyone behind something on it.
    pub fn people(&self) -> BTreeSet<UserId> {
        let said = |stamp: &Stamp| stamp.by.user();
        let checked = |check: Option<Verification>| check.map(|check| check.by);
        let cards = self.nodes.values().flat_map(|node| {
            let decided = match &node.content.kind {
                NodeKind::Hypothesis {
                    status:
                        HypothesisStatus::Confirmed { by } | HypothesisStatus::RuledOut { by, .. },
                    ..
                } => said(by),
                NodeKind::RootCause { confirmed, .. } => confirmed.as_ref().and_then(said),
                NodeKind::OpenQuestion { answer, .. } => {
                    answer.as_ref().and_then(|answer| said(&answer.by))
                }
                _ => None,
            };
            [said(&node.added), checked(node.verified), decided]
        });
        let links = self.links.values();
        let links = links.flat_map(|link| [said(&link.added), checked(link.verified)]);
        let problems = self.problems.values().map(|it| checked(it.verified));
        cards.chain(links).chain(problems).flatten().collect()
    }
}

impl NodeKind {
    /// The runs a card is about. The values of other runs beside a symptom's number don't count.
    pub fn about_runs(&self) -> Vec<RunId> {
        match self {
            Self::Symptom { run, .. } => vec![*run],
            Self::Evidence { run, .. } | Self::OpenQuestion { run, .. } => {
                run.iter().copied().collect()
            }
            Self::Hypothesis { runs, left_out, .. } | Self::RootCause { runs, left_out, .. } => {
                let left_out = left_out.map(|left_out| left_out.run);
                runs.iter().copied().chain(left_out).collect()
            }
            Self::Change { after, before, .. } => after.iter().chain(before).copied().collect(),
            Self::Recommendation { .. } | Self::Note => Vec::new(),
        }
    }
}

/// What turns one visible board into the next: whole items that are new or different, and nothing
/// for each that is gone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Changes {
    pub problems: BTreeMap<ProblemId, Option<Problem>>,
    pub nodes: BTreeMap<NodeId, Option<Node>>,
    pub links: BTreeMap<LinkId, Option<Link>>,
    pub paragraphs: BTreeMap<ParagraphId, Option<Paragraph>>,
    pub proposals: BTreeMap<ProposalId, Option<Proposal>>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Compares two boards that went through `visible_to` for the same person. Another position alone
/// is no difference: it would tell that something hidden changed.
pub fn changes(before: &Board, after: &Board) -> Changes {
    Changes {
        problems: differing(&before.problems, &after.problems),
        nodes: differing(&before.nodes, &after.nodes),
        links: differing(&before.links, &after.links),
        paragraphs: differing(&before.paragraphs, &after.paragraphs),
        proposals: differing(&before.proposals, &after.proposals),
    }
}

fn differing<I: Copy + Ord, T: Clone + PartialEq>(
    before: &BTreeMap<I, T>,
    after: &BTreeMap<I, T>,
) -> BTreeMap<I, Option<T>> {
    let new = after
        .iter()
        .filter(|(id, item)| before.get(id) != Some(item));
    let new = new.map(|(id, item)| (*id, Some(item.clone())));
    let gone = before.keys().filter(|id| !after.contains_key(id));
    new.chain(gone.map(|id| (*id, None))).collect()
}
