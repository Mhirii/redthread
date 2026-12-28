//! What each op does to a board. Rules are not checked here, so a stricter rule later never
//! breaks the replay of an old log.

use std::collections::BTreeMap;
use std::mem;

use super::item::BoardItem;
use super::{
    Actor, Answer, Board, CampaignId, CardRole, Filled, Home, HypothesisStatus, ItemId, Level,
    Link, LinkId, LinkKind, Node, NodeContent, NodeId, NodeKind, ObservedTime, Op, OpError,
    OpRecord, Paragraph, Part, Problem, ProblemId, ProblemName, Proposal, ProposalId,
    ProposalStatus, Seq, Side, Stamp, TimeSource, Verdict, Verification, Visibility,
};
use crate::Timestamp;

/// Replays one record. It fails only on a damaged log.
pub fn apply(board: &Board, record: &OpRecord) -> Result<Board, OpError> {
    let mut board = board.clone();
    replay(&mut board, record)?;
    Ok(board)
}

/// Like `apply`, without copying the board. After an error the board is no longer usable.
pub(super) fn replay(board: &mut Board, record: &OpRecord) -> Result<(), OpError> {
    if record.seq != board.next_seq() {
        return Err(OpError::Damaged(record.seq));
    }
    // The links a change of role removed are read back, not worked out again: which links are
    // allowed may be different by now.
    let dropped = record.before.iter().filter_map(|part| match part {
        Part::Link { id, was: Some(_) } => Some(*id),
        _ => None,
    });
    let entry = Entry {
        campaign: record.campaign,
        seq: record.seq,
        at: record.at,
        actor: &record.actor,
        from_proposal: record.from_proposal,
    };
    entry.run(board, &record.op, &dropped.collect::<Vec<_>>())?;
    Ok(())
}

/// Who changes the board, when, and at which position.
#[derive(Clone, Copy)]
pub(super) struct Entry<'a> {
    pub campaign: CampaignId,
    pub seq: Seq,
    pub at: Timestamp,
    pub actor: &'a Actor,
    pub from_proposal: Option<ProposalId>,
}

impl Board {
    pub(super) fn next_seq(&self) -> Seq {
        Seq(self.seq.0 + 1)
    }
}

impl Entry<'_> {
    fn stamp(&self) -> Stamp {
        Stamp {
            by: self.actor.clone(),
            at: self.at,
            seq: self.seq,
        }
    }

    fn verification(&self) -> Option<Verification> {
        match self.actor {
            Actor::Person { user } => Some(Verification {
                by: *user,
                at: self.at,
            }),
            _ => None,
        }
    }

    fn damaged(&self) -> OpError {
        OpError::Damaged(self.seq)
    }

    /// The author of the proposal it comes from, if any.
    fn suggested_by(&self, board: &Board) -> Option<Actor> {
        let proposal = board.proposals.get(&self.from_proposal?)?;
        Some(proposal.actor.clone())
    }

    /// Does the op and returns the parts it replaced, in the order it replaced them.
    /// `dropped` holds the links that a change of role removes.
    pub(super) fn run(
        &self,
        board: &mut Board,
        op: &Op,
        dropped: &[LinkId],
    ) -> Result<Vec<Part>, OpError> {
        let suggested_by = self.suggested_by(board);
        let author = suggested_by.as_ref().unwrap_or(self.actor);
        let before = match op {
            Op::AddProblem { id, name, place } => {
                let problem = Problem {
                    id: *id,
                    name: ProblemName {
                        text: name.clone(),
                        by: author.mark(),
                    },
                    place: *place,
                    visibility: Visibility::Internal,
                    verified: None,
                    was_checked: false,
                    content_seq: self.seq,
                };
                vec![self.put_problem(board, *id, Some(problem))]
            }
            Op::RenameProblem { id, name } => {
                vec![self.edit(&mut board.problems, *id, |old| {
                    let same = old.text == *name;
                    old.text.clone_from(name);
                    old.by = author.mark_over(&old.by, same, name);
                    Ok(())
                })?]
            }
            Op::PlaceProblem { id, place } => {
                let problem = board.problems.get_mut(id).ok_or(self.damaged())?;
                let was = mem::replace(&mut problem.place, *place);
                vec![Part::ProblemPlace { id: *id, was }]
            }
            Op::MergeProblems { from, into } => {
                let mut before = vec![self.put_problem(board, *from, None)];
                for node in board.nodes.values_mut() {
                    if let Some(home) = node.home.as_mut().filter(|home| home.problem == *from) {
                        before.push(Part::NodeHome {
                            id: node.id,
                            was: *home,
                        });
                        home.problem = *into;
                        home.place = None;
                    }
                }
                before
            }

            Op::AddNode {
                id,
                home,
                level,
                content,
            } => {
                let node = Node {
                    id: *id,
                    added: self.stamp(),
                    suggested_by,
                    home: *home,
                    visibility: self.visibility(level.unwrap_or(Level::Internal), self.actor)?,
                    verified: None,
                    was_checked: false,
                    content: content.clone(),
                    content_seq: self.seq,
                };
                vec![self.put_node(board, *id, Some(node))]
            }
            Op::MoveNode { id, home } => vec![self.put_home(board, *id, *home)?],
            Op::RemoveNode { id } => {
                let joined = |link: &&Link| link.from == *id || link.to == *id;
                let links: Vec<_> = board.links.values().filter(joined).map(|l| l.id).collect();
                let mut before = self.drop_links(board, &links);
                before.push(self.put_node(board, *id, None));
                before
            }
            Op::SetRole { id, role } => {
                let mut before = self.drop_links(board, dropped);
                before.push(self.edit(&mut board.nodes, *id, |content| {
                    let was = content.clone();
                    content.kind = change_role(&content.kind, *role).ok_or(self.damaged())?;
                    content.mark_edited(&was, author, op);
                    Ok(())
                })?);
                before
            }
            Op::EditNode { id, .. }
            | Op::SetHypothesis { id, .. }
            | Op::SetCause { id, .. }
            | Op::SetRuns { id, .. }
            | Op::SetWouldSettle { id, .. }
            | Op::SetLeftOut { id, .. }
            | Op::SetTime { id, .. }
            | Op::SetFindings { id, .. }
            | Op::SetEvidence { id, .. }
            | Op::SetRecommendation { id, .. }
            | Op::SetChange { id, .. }
            | Op::AnswerQuestion { id, .. } => {
                vec![self.edit(&mut board.nodes, *id, |content| {
                    let was = content.clone();
                    self.edit_card(content, op, author)?;
                    content.mark_edited(&was, author, op);
                    Ok(())
                })?]
            }

            Op::AddLink {
                id,
                from,
                to,
                level,
                content,
            } => {
                let link = Link {
                    id: *id,
                    added: self.stamp(),
                    suggested_by,
                    from: *from,
                    to: *to,
                    visibility: self.visibility(*level, self.actor)?,
                    verified: self.verification(),
                    was_checked: self.verification().is_some(),
                    content: content.clone(),
                    content_seq: self.seq,
                };
                vec![self.put_link(board, *id, Some(link))]
            }
            Op::EditLink { id, rationale } => {
                vec![self.edit(&mut board.links, *id, |content| {
                    let same = content.rationale == *rationale;
                    content.rationale.clone_from(rationale);
                    content.rationale_by = author.mark_over(&content.rationale_by, same, rationale);
                    Ok(())
                })?]
            }
            Op::SetSide { id, side } => vec![self.edit(&mut board.links, *id, |content| {
                let same = content.kind == side.link_kind();
                content.kind = side.link_kind();
                if !(same && content.side_by == Filled::Person) {
                    content.side_by = author.mark();
                }
                Ok(())
            })?],
            Op::RemoveLink { id } => vec![self.put_link(board, *id, None)],

            Op::Verify { item } => match item {
                ItemId::Problem(id) => self.verify(&mut board.problems, *id)?,
                ItemId::Node(id) => self.verify(&mut board.nodes, *id)?,
                ItemId::Link(id) => self.verify(&mut board.links, *id)?,
            },
            Op::Publish { item } => {
                match item {
                    ItemId::Problem(id) => self.publish(&mut board.problems, *id)?,
                    ItemId::Node(id) => self.publish(&mut board.nodes, *id)?,
                    ItemId::Link(id) => self.publish(&mut board.links, *id)?,
                }
                Vec::new()
            }
            Op::SetLevel { item, level } => {
                let part = self.put_level(board, *item, *level)?;
                part.into_iter().collect()
            }

            Op::Propose {
                id,
                base_seq,
                ops,
                reason,
                publish_case,
                confidence,
                rests_on,
            } => {
                let proposal = Proposal {
                    id: *id,
                    campaign: self.campaign,
                    actor: self.actor.clone(),
                    at: self.at,
                    base_seq: *base_seq,
                    ops: ops.clone(),
                    reason: reason.clone(),
                    publish_case: publish_case.clone(),
                    rewrites: ops
                        .iter()
                        .filter_map(|op| match op {
                            Op::WriteParagraph { id, .. } => Some(*id),
                            _ => None,
                        })
                        .filter(|id| board.paragraphs.contains_key(id))
                        .collect(),
                    status: ProposalStatus::Pending,
                    confidence: *confidence,
                    rests_on: rests_on.clone(),
                    decided: None,
                    why_not: None,
                };
                // Suggesting changes nothing on the board, so there is nothing to undo.
                board.proposals.insert(*id, proposal);
                Vec::new()
            }
            Op::DecideProposal {
                id,
                accepted,
                why,
                position,
            } => {
                let proposal = board.proposals.get_mut(id).ok_or(self.damaged())?;
                let was = Box::new(proposal.clone());
                proposal.status = if *accepted {
                    ProposalStatus::Accepted
                } else {
                    ProposalStatus::Denied
                };
                proposal.decided = position.map(|seq| Stamp {
                    seq,
                    ..self.stamp()
                });
                proposal.why_not.clone_from(why);
                // Publishing can't be undone, so neither can the yes to it.
                if *accepted && proposal.publishes() {
                    Vec::new()
                } else {
                    vec![Part::Proposal { id: *id, was }]
                }
            }
            Op::WithdrawProposal { id } => {
                let proposal = board.proposals.get_mut(id).ok_or(self.damaged())?;
                let was = Box::new(proposal.clone());
                proposal.status = ProposalStatus::Withdrawn;
                proposal.decided = Some(self.stamp());
                vec![Part::Proposal { id: *id, was }]
            }
            Op::ExplainNo { id, why } => {
                let proposal = board.proposals.get_mut(id).ok_or(self.damaged())?;
                let was = Box::new(proposal.clone());
                proposal.why_not.clone_from(why);
                vec![Part::Proposal { id: *id, was }]
            }

            Op::WriteParagraph {
                id,
                base_seq,
                version,
                section,
                order,
                text,
                fixed,
                rests_on,
            } => {
                let was = board.paragraphs.get(id);
                let edited_by = match author {
                    // Who writes the fixed sentence gives the paragraph back.
                    Actor::Person { .. } if fixed.as_ref() == Some(text) => None,
                    Actor::Person { user } => Some(*user),
                    _ => was.and_then(|paragraph| paragraph.edited_by),
                };
                let paragraph = Paragraph {
                    id: *id,
                    version: *version,
                    section: section.clone(),
                    order: *order,
                    text: text.clone(),
                    fixed: fixed.clone(),
                    rests_on: rests_on.clone(),
                    written_from: *base_seq,
                    edited_by,
                    content_seq: self.seq,
                };
                let was = board.paragraphs.insert(*id, paragraph);
                vec![Part::Paragraph { id: *id, was }]
            }
            Op::RemoveParagraph { id } => {
                let was = board.paragraphs.remove(id);
                vec![Part::Paragraph { id: *id, was }]
            }

            Op::Restore { parts } => {
                let put = parts.iter().map(|part| self.put_back(board, part));
                put.collect::<Result<_, _>>()?
            }
        };
        board.seq = self.seq;
        Ok(before)
    }

    fn edit_card(&self, content: &mut NodeContent, op: &Op, author: &Actor) -> Result<(), OpError> {
        match (op, &mut content.kind) {
            (Op::EditNode { title, body, .. }, kind) => {
                if let Some(title) = title {
                    content.title.clone_from(title);
                }
                if let Some(body) = body {
                    let same = content.body == *body;
                    content.body.clone_from(body);
                    if let NodeKind::Evidence { body_by, .. } = kind {
                        *body_by = author.mark_over(body_by, same, body);
                    }
                }
            }
            (Op::SetHypothesis { verdict, .. }, NodeKind::Hypothesis { status, .. }) => {
                let by = self.stamp();
                *status = match verdict {
                    Verdict::Open => HypothesisStatus::Open,
                    Verdict::Confirmed => HypothesisStatus::Confirmed { by },
                    Verdict::RuledOut { reason } => HypothesisStatus::RuledOut {
                        reason: reason.clone(),
                        by,
                    },
                };
            }
            (Op::SetCause { confirmed, .. }, NodeKind::RootCause { confirmed: old, .. }) => {
                *old = confirmed.then(|| self.stamp());
            }
            (
                Op::SetRuns { runs, .. },
                NodeKind::Hypothesis { runs: old, .. } | NodeKind::RootCause { runs: old, .. },
            ) => old.clone_from(runs),
            (Op::SetWouldSettle { text, .. }, NodeKind::Hypothesis { would_settle, .. }) => {
                would_settle.clone_from(text);
            }
            (
                Op::SetLeftOut { left_out, .. },
                NodeKind::Hypothesis { left_out: old, .. }
                | NodeKind::RootCause { left_out: old, .. },
            ) => *old = *left_out,
            (
                Op::SetTime { time, .. },
                NodeKind::Symptom { time: old, .. } | NodeKind::Evidence { time: old, .. },
            ) => {
                let window = |time: &Option<ObservedTime>| time.map(|time| time.window);
                let by_hand = old.is_some_and(|time| time.source == TimeSource::Human);
                if author.is_person() || !by_hand || window(old) != window(time) {
                    *old = *time;
                }
            }
            (
                Op::SetFindings {
                    id: _,
                    measured,
                    consequences,
                    time,
                    phases,
                    affected,
                },
                NodeKind::Symptom {
                    run: _,
                    measured: old_measured,
                    consequences: old_consequences,
                    time: old_time,
                    phases: old_phases,
                    affected: old_affected,
                    codes: _,
                    cut_off: _,
                },
            ) => {
                old_measured.clone_from(measured);
                old_consequences.clone_from(consequences);
                let by_hand = old_time.is_some_and(|time| time.source == TimeSource::Human);
                if time.is_some() && !by_hand {
                    *old_time = *time;
                }
                if let Some(phases) = phases {
                    old_phases.clone_from(phases);
                }
                if let Some(affected) = affected {
                    old_affected.clone_from(affected);
                }
            }
            (
                Op::SetEvidence {
                    run,
                    content,
                    strokes,
                    ..
                },
                NodeKind::Evidence {
                    run: old_run,
                    content: old_content,
                    strokes: old_strokes,
                    ..
                },
            ) => {
                *old_run = *run;
                old_content.clone_from(content);
                old_strokes.clone_from(strokes);
            }
            (
                Op::SetRecommendation {
                    status,
                    effort,
                    values,
                    ..
                },
                kind @ NodeKind::Recommendation { .. },
            ) => {
                *kind = NodeKind::Recommendation {
                    status: *status,
                    effort: effort.clone(),
                    values: values.clone(),
                };
            }
            (
                Op::SetChange {
                    after,
                    before,
                    values,
                    ..
                },
                kind @ NodeKind::Change { .. },
            ) => {
                *kind = NodeKind::Change {
                    after: *after,
                    before: *before,
                    values: values.clone(),
                };
            }
            (Op::AnswerQuestion { text, .. }, NodeKind::OpenQuestion { answer, .. }) => {
                *answer = text.clone().map(|text| Answer {
                    text,
                    by: self.stamp(),
                });
            }
            _ => return Err(self.damaged()),
        }
        Ok(())
    }

    /// Changes the content of an item. What a person checked before no longer counts.
    fn edit<T: BoardItem>(
        &self,
        items: &mut BTreeMap<T::Id, T>,
        id: T::Id,
        change: impl FnOnce(&mut T::Content) -> Result<(), OpError>,
    ) -> Result<Part, OpError> {
        let item = items.get_mut(&id).ok_or(self.damaged())?;
        let state = item.state();
        let was = state.content.clone();
        change(state.content)?;
        *state.content_seq = self.seq;
        let verified = state.verified.take();
        Ok(T::content_part(id, was, verified))
    }

    /// Checking a public item shows its content to viewers, which can't be undone.
    fn verify<T: BoardItem>(
        &self,
        items: &mut BTreeMap<T::Id, T>,
        id: T::Id,
    ) -> Result<Vec<Part>, OpError> {
        let new = self.verification().ok_or(self.damaged())?;
        let state = items.get_mut(&id).ok_or(self.damaged())?.state();
        let was = state.verified.replace(new);
        *state.was_checked = true;
        if let Visibility::Public { shown, verified } = state.visibility {
            shown.clone_from(state.content);
            *verified = new;
            return Ok(Vec::new());
        }
        let item = T::item(id);
        Ok(vec![Part::Verified { item, was }])
    }

    fn publish<T: BoardItem>(
        &self,
        items: &mut BTreeMap<T::Id, T>,
        id: T::Id,
    ) -> Result<(), OpError> {
        let state = items.get_mut(&id).ok_or(self.damaged())?.state();
        *state.visibility = Visibility::Public {
            shown: state.content.clone(),
            verified: (*state.verified).ok_or(self.damaged())?,
        };
        Ok(())
    }

    fn visibility<T>(&self, level: Level, adder: &Actor) -> Result<Visibility<T>, OpError> {
        Ok(match level {
            Level::Internal => Visibility::Internal,
            Level::Private => Visibility::Private {
                owner: adder.user().ok_or(self.damaged())?,
            },
        })
    }

    /// Returns nothing when the item was public: that can't be brought back.
    fn put_level(
        &self,
        board: &mut Board,
        item: ItemId,
        level: Level,
    ) -> Result<Option<Part>, OpError> {
        let gone = self.damaged();
        Ok(match item {
            ItemId::Problem(id) => {
                board.problems.get_mut(&id).ok_or(gone)?.visibility = Visibility::Internal;
                None
            }
            ItemId::Node(id) => {
                let node = board.nodes.get_mut(&id).ok_or(gone)?;
                let new = self.visibility(level, &node.added.by)?;
                let was = level_of(&mem::replace(&mut node.visibility, new));
                was.map(|was| Part::NodeLevel { id, was })
            }
            ItemId::Link(id) => {
                let link = board.links.get_mut(&id).ok_or(gone)?;
                let new = self.visibility(level, &link.added.by)?;
                let was = level_of(&mem::replace(&mut link.visibility, new));
                was.map(|was| Part::LinkLevel { id, was })
            }
        })
    }

    fn put_problem(&self, board: &mut Board, id: ProblemId, new: Option<Problem>) -> Part {
        let was = swap(&mut board.problems, id, new);
        Part::Problem { id, was }
    }

    fn put_node(&self, board: &mut Board, id: NodeId, new: Option<Node>) -> Part {
        let was = swap(&mut board.nodes, id, new).map(Box::new);
        Part::Node { id, was }
    }

    fn put_link(&self, board: &mut Board, id: LinkId, new: Option<Link>) -> Part {
        let was = swap(&mut board.links, id, new).map(Box::new);
        Part::Link { id, was }
    }

    fn drop_links(&self, board: &mut Board, links: &[LinkId]) -> Vec<Part> {
        let drop = |id: &LinkId| self.put_link(board, *id, None);
        links.iter().map(drop).collect()
    }

    fn put_home(&self, board: &mut Board, id: NodeId, new: Home) -> Result<Part, OpError> {
        let node = board.nodes.get_mut(&id).ok_or(self.damaged())?;
        let was = node.home.replace(new).ok_or(self.damaged())?;
        Ok(Part::NodeHome { id, was })
    }

    /// Puts one part back and returns what it replaced, so that a redo works the same way.
    fn put_back(&self, board: &mut Board, part: &Part) -> Result<Part, OpError> {
        Ok(match part {
            Part::Problem { id, was } => {
                let back = was.clone().map(|problem| self.brought_back(problem));
                self.put_problem(board, *id, back)
            }
            Part::Node { id, was } => {
                let back = was.as_deref().cloned().map(|node| self.brought_back(node));
                self.put_node(board, *id, back)
            }
            Part::Link { id, was } => {
                let back = was.as_deref().cloned().map(|link| self.brought_back(link));
                self.put_link(board, *id, back)
            }
            Part::ProblemName { id, was, verified } => {
                self.put_content(&mut board.problems, *id, was, *verified)?
            }
            Part::NodeContent { id, was, verified } => {
                self.put_content(&mut board.nodes, *id, was, *verified)?
            }
            Part::LinkContent { id, was, verified } => {
                self.put_content(&mut board.links, *id, was, *verified)?
            }
            Part::ProblemPlace { id, was } => {
                let problem = board.problems.get_mut(id).ok_or(self.damaged())?;
                let was = mem::replace(&mut problem.place, *was);
                Part::ProblemPlace { id: *id, was }
            }
            Part::NodeHome { id, was } => self.put_home(board, *id, *was)?,
            Part::NodeLevel { id, was } => {
                let part = self.put_level(board, ItemId::Node(*id), *was)?;
                part.ok_or(self.damaged())?
            }
            Part::LinkLevel { id, was } => {
                let part = self.put_level(board, ItemId::Link(*id), *was)?;
                part.ok_or(self.damaged())?
            }
            Part::Verified { item, was } => {
                let was = match item {
                    ItemId::Problem(id) => self.put_verified(&mut board.problems, *id, *was)?,
                    ItemId::Node(id) => self.put_verified(&mut board.nodes, *id, *was)?,
                    ItemId::Link(id) => self.put_verified(&mut board.links, *id, *was)?,
                };
                Part::Verified { item: *item, was }
            }
            Part::Paragraph { id, was } => {
                let back = was.clone().map(|paragraph| Paragraph {
                    content_seq: self.seq,
                    ..paragraph
                });
                let was = swap(&mut board.paragraphs, *id, back);
                Part::Paragraph { id: *id, was }
            }
            Part::Proposal { id, was } => {
                let proposal = board.proposals.get_mut(id).ok_or(self.damaged())?;
                let was = Box::new(mem::replace(proposal, (**was).clone()));
                Part::Proposal { id: *id, was }
            }
        })
    }

    /// An item that was removed. One that was public comes back internal.
    fn brought_back<T: BoardItem>(&self, mut item: T) -> T {
        let state = item.state();
        *state.content_seq = self.seq;
        if state.visibility.is_public() {
            *state.visibility = Visibility::Internal;
        }
        item
    }

    fn put_content<T: BoardItem>(
        &self,
        items: &mut BTreeMap<T::Id, T>,
        id: T::Id,
        content: &T::Content,
        verified: Option<Verification>,
    ) -> Result<Part, OpError> {
        let item = items.get_mut(&id).ok_or(self.damaged())?;
        let mut state = item.state();
        *state.content_seq = self.seq;
        let (was, verified) = state.put_content(content.clone(), verified);
        Ok(T::content_part(id, was, verified))
    }

    fn put_verified<T: BoardItem>(
        &self,
        items: &mut BTreeMap<T::Id, T>,
        id: T::Id,
        verified: Option<Verification>,
    ) -> Result<Option<Verification>, OpError> {
        let item = items.get_mut(&id).ok_or(self.damaged())?;
        Ok(item.state().put_verified(verified))
    }
}

fn swap<K: Ord, V>(items: &mut BTreeMap<K, V>, id: K, new: Option<V>) -> Option<V> {
    match new {
        Some(new) => items.insert(id, new),
        None => items.remove(&id),
    }
}

fn level_of<T>(visibility: &Visibility<T>) -> Option<Level> {
    match visibility {
        Visibility::Private { .. } => Some(Level::Private),
        Visibility::Internal => Some(Level::Internal),
        Visibility::Public { .. } => None,
    }
}

/// The card in its other role, open again. Nothing for any other card.
pub(super) fn change_role(kind: &NodeKind, role: CardRole) -> Option<NodeKind> {
    match (kind, role) {
        (NodeKind::Hypothesis { runs, left_out, .. }, CardRole::RootCause) => {
            Some(NodeKind::RootCause {
                runs: runs.clone(),
                confirmed: None,
                left_out: *left_out,
            })
        }
        (NodeKind::RootCause { runs, left_out, .. }, CardRole::Hypothesis) => {
            Some(NodeKind::Hypothesis {
                runs: runs.clone(),
                status: HypothesisStatus::Open,
                would_settle: String::new(),
                left_out: *left_out,
            })
        }
        _ => None,
    }
}

impl Actor {
    /// The mark on something it filled in.
    pub(super) fn mark(&self) -> Filled {
        match self {
            Self::Person { .. } => Filled::Person,
            Self::Agent { name, .. } => Filled::Ai {
                agent: name.clone(),
            },
            Self::Algorithm { name, .. } => Filled::Algorithm { name: name.clone() },
        }
    }

    /// The mark on a text it wrote over another one. The same text stays the person's.
    fn mark_over(&self, was: &Filled, same: bool, text: &str) -> Filled {
        if same && *was == Filled::Person {
            Filled::Person
        } else {
            self.mark_of(text)
        }
    }

    pub(super) fn mark_of(&self, text: &str) -> Filled {
        if text.is_empty() {
            Filled::Open
        } else {
            self.mark()
        }
    }
}

impl Side {
    pub(super) fn link_kind(self) -> LinkKind {
        match self {
            Self::For => LinkKind::Supports,
            Self::Against => LinkKind::Contradicts,
            Self::Neither => LinkKind::About,
        }
    }
}
