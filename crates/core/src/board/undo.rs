//! Undo puts back the parts a batch replaced. Redo is the undo of an undo.

use std::collections::BTreeSet;

use super::rules::{joins, tangle};
use super::sight::Subject;
use super::{
    Actor, Batch, BatchId, BatchKind, Board, ItemId, NodeId, Op, OpError, OpRecord, Part,
    ProposalStatus,
};
use crate::{Timestamp, UserId};

/// Why a batch can't be undone.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UndoError {
    #[error("only a person can undo, and only their own changes")]
    NotYours,
    #[error("there is nothing to undo")]
    Nothing,
    #[error("this was already undone")]
    AlreadyUndone,
    #[error("the same part of an item was changed since")]
    ChangedSince {
        item: Subject,
        by: Box<Actor>,
        at: Timestamp,
    },
    #[error("someone built on it since")]
    NeededBy { item: Subject, by: Box<Actor> },
    /// Says no more, because the user can't see what is in the way.
    #[error("something hidden from this user is in the way")]
    Hidden,
    #[error("it is public now and has to be made internal first")]
    Public(ItemId),
    #[error(transparent)]
    Refused(#[from] OpError),
}

/// The batch that undo takes back next for this user. Give it the campaign's recent records,
/// oldest first.
pub fn next_undo(records: &[OpRecord], user: UserId) -> Option<BatchId> {
    stacks(records, user).0.pop()
}

/// The undo that redo takes back next, until the user changes something else.
pub fn next_redo(records: &[OpRecord], user: UserId) -> Option<BatchId> {
    stacks(records, user).1.pop()
}

fn stacks(records: &[OpRecord], user: UserId) -> (Vec<BatchId>, Vec<BatchId>) {
    let (mut undo, mut redo) = (Vec::new(), Vec::new());
    for batch in records.chunk_by(|a, b| a.batch == b.batch) {
        let first = &batch[0];
        let nothing = batch.iter().all(|record| record.before.is_empty());
        if nothing || first.actor.user() != Some(user) {
            continue;
        }
        match first.batch_kind {
            BatchKind::Change => {
                redo.clear();
                undo.push(first.batch);
            }
            BatchKind::Undo { of } => {
                undo.retain(|id| *id != of);
                redo.push(first.batch);
            }
            BatchKind::Redo { of } => {
                redo.retain(|id| *id != of);
                undo.push(first.batch);
            }
        }
    }
    (undo, redo)
}

/// Undoes or redoes a batch. `undone` holds its records, and `later` every record after it.
pub fn undo(
    board: &Board,
    batch: &Batch,
    undone: &[OpRecord],
    later: &[OpRecord],
) -> Result<(Board, Vec<OpRecord>), UndoError> {
    let Actor::Person { user } = batch.actor else {
        return Err(UndoError::NotYours);
    };
    let first = undone.first().ok_or(UndoError::Nothing)?;
    if first.actor.user() != Some(user) {
        return Err(UndoError::NotYours);
    }
    let undo = Undo {
        user,
        board,
        later,
        dead: reversed(later),
    };
    // After a redo, only the redo can be undone: what this batch replaced may be out of date.
    let reverses = |record: &OpRecord| record.batch_kind.reverses() == Some(first.batch);
    if later.iter().any(reverses) {
        return Err(UndoError::AlreadyUndone);
    }

    let parts = undone.iter().rev().flat_map(|it| it.before.iter().rev());
    let mut parts: Vec<Part> = parts.cloned().collect();
    if parts.is_empty() {
        return Err(UndoError::Nothing);
    }
    undo.check_unchanged(&parts)?;
    undo.check_hidden(board, &parts)?;
    undo.check_public(&parts)?;
    undo.wait_again(&mut parts);

    let kind = match first.batch_kind {
        BatchKind::Undo { .. } => BatchKind::Redo { of: first.batch },
        BatchKind::Change | BatchKind::Redo { .. } => BatchKind::Undo { of: first.batch },
    };
    let mut new = board.clone();
    let entry = batch.entry(board, None);
    let op = Op::Restore { parts };
    let before = entry.run(&mut new, &op, &[])?;
    undo.check_result(&new, &op)?;
    let record = batch.record(kind, &entry, op, before);
    Ok((new, vec![record]))
}

impl BatchKind {
    fn reverses(self) -> Option<BatchId> {
        match self {
            Self::Change => None,
            Self::Undo { of } | Self::Redo { of } => Some(of),
        }
    }
}

/// The batches in this part of the log that were undone again within it, with their undo. Together
/// they changed nothing.
fn reversed(records: &[OpRecord]) -> BTreeSet<BatchId> {
    let known: BTreeSet<BatchId> = records.iter().map(|record| record.batch).collect();
    let mut dead = BTreeSet::new();
    for record in records.iter().rev() {
        let of = record.batch_kind.reverses().filter(|of| known.contains(of));
        if let Some(of) = of.filter(|_| !dead.contains(&record.batch)) {
            dead.extend([record.batch, of]);
        }
    }
    dead
}

/// What two people can change on the same item without being in each other's way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Aspect {
    Whole,
    Content,
    Place,
    Level,
}

type Touch = (Subject, Aspect);

fn overlaps(a: Touch, b: Touch) -> bool {
    a.0 == b.0 && (a.1 == b.1 || a.1 == Aspect::Whole || b.1 == Aspect::Whole)
}

impl Part {
    fn touch(&self) -> Touch {
        match self {
            Self::Problem { id, .. } => (Subject::Problem(*id), Aspect::Whole),
            Self::ProblemName { id, .. } => (Subject::Problem(*id), Aspect::Content),
            Self::ProblemPlace { id, .. } => (Subject::Problem(*id), Aspect::Place),
            Self::Node { id, .. } => (Subject::Node(*id), Aspect::Whole),
            Self::NodeContent { id, .. } => (Subject::Node(*id), Aspect::Content),
            Self::NodeHome { id, .. } => (Subject::Node(*id), Aspect::Place),
            Self::NodeLevel { id, .. } => (Subject::Node(*id), Aspect::Level),
            Self::Link { id, .. } => (Subject::Link(*id), Aspect::Whole),
            Self::LinkContent { id, .. } => (Subject::Link(*id), Aspect::Content),
            Self::LinkLevel { id, .. } => (Subject::Link(*id), Aspect::Level),
            Self::Verified { item, .. } => ((*item).into(), Aspect::Content),
            Self::Paragraph { id, .. } => (Subject::Paragraph(*id), Aspect::Whole),
            Self::Proposal { id, .. } => (Subject::Proposal(*id), Aspect::Whole),
        }
    }
}

struct Undo<'a> {
    user: UserId,
    board: &'a Board,
    later: &'a [OpRecord],
    dead: BTreeSet<BatchId>,
}

impl Undo<'_> {
    /// What a later record changed and still counts.
    fn touches(&self, record: &OpRecord) -> Vec<Touch> {
        if record.before.is_empty() {
            // These record nothing to undo on a public item, and no undo takes them back.
            return match record.op {
                Op::Verify { item } => vec![(item.into(), Aspect::Content)],
                Op::Publish { item } | Op::SetLevel { item, .. } => {
                    vec![(item.into(), Aspect::Level)]
                }
                _ => Vec::new(),
            };
        }
        if self.dead.contains(&record.batch) {
            return Vec::new();
        }
        record.before.iter().map(Part::touch).collect()
    }

    fn check_unchanged(&self, parts: &[Part]) -> Result<(), UndoError> {
        let mine: Vec<Touch> = parts.iter().map(Part::touch).collect();
        for record in self.later {
            let own = record.actor.user() == Some(self.user);
            if own && record.before.is_empty() {
                continue;
            }
            for touch in self.touches(record) {
                if mine.iter().any(|part| overlaps(*part, touch)) {
                    return Err(self.name(touch.0, &record.actor, |item, by| {
                        UndoError::ChangedSince {
                            item,
                            by,
                            at: record.at,
                        }
                    }));
                }
            }
        }
        Ok(())
    }

    /// An item that someone made private since. One that was already private when the batch moved
    /// or removed it along with its own card isn't in the way.
    fn check_hidden(&self, board: &Board, parts: &[Part]) -> Result<(), UndoError> {
        for part in parts {
            let subject = part.touch().0;
            let nodes = match subject {
                Subject::Node(id) => vec![id],
                Subject::Link(id) => match board.links.get(&id) {
                    Some(link) => vec![link.from, link.to],
                    None => Vec::new(),
                },
                _ => continue,
            };
            if !board.has(subject) || board.sees(Some(self.user), subject) {
                continue;
            }
            let behind = nodes.into_iter().map(Subject::Node).chain([subject]);
            let behind: Vec<Touch> = behind.map(|it| (it, Aspect::Level)).collect();
            let since = self.later.iter().flat_map(|record| self.touches(record));
            if since.into_iter().any(|touch| behind.contains(&touch)) {
                return Err(UndoError::Hidden);
            }
        }
        Ok(())
    }

    /// A problem whose last visible card someone made private since. If the user still sees it, or
    /// will after the undo, it was their own batch that hides it or brings it back.
    fn check_hidden_problems(&self, new: &Board, parts: &[Part]) -> Result<(), UndoError> {
        for part in parts {
            if let Part::ProblemName { id, .. } | Part::ProblemPlace { id, .. } = part {
                let hidden = |board: &Board| board.problem_for(Some(self.user), *id).is_err();
                let there = self.board.has(Subject::Problem(*id)) && new.has(Subject::Problem(*id));
                if there && hidden(self.board) && hidden(new) {
                    return Err(UndoError::Hidden);
                }
            }
        }
        Ok(())
    }

    /// Something public is never removed or hidden by an undo.
    fn check_public(&self, parts: &[Part]) -> Result<(), UndoError> {
        for part in parts {
            let removes_or_hides = matches!(
                part,
                Part::Problem { was: None, .. }
                    | Part::Node { was: None, .. }
                    | Part::Link { was: None, .. }
                    | Part::NodeLevel { .. }
                    | Part::LinkLevel { .. }
            );
            let public = match part.touch().0 {
                Subject::Problem(id) => self.public(ItemId::Problem(id)),
                Subject::Node(id) => self.public(ItemId::Node(id)),
                Subject::Link(id) => self.public(ItemId::Link(id)),
                Subject::Paragraph(_) | Subject::Proposal(_) => None,
            };
            if let Some(item) = public.filter(|_| removes_or_hides) {
                return Err(UndoError::Public(item));
            }
        }
        Ok(())
    }

    fn public(&self, item: ItemId) -> Option<ItemId> {
        let board = self.board;
        let public = match item {
            ItemId::Problem(id) => board.problems.get(&id)?.visibility.is_public(),
            ItemId::Node(id) => board.nodes.get(&id)?.visibility.is_public(),
            ItemId::Link(id) => board.links.get(&id)?.visibility.is_public(),
        };
        public.then_some(item)
    }

    /// A proposal whose acceptance is undone waits again. It must not be stale because of its own
    /// changes, so it counts as written now, unless others changed what it touches meanwhile.
    fn wait_again(&self, parts: &mut [Part]) {
        let changed: Vec<Subject> = (self.later.iter())
            .flat_map(|record| self.touches(record))
            .filter(|touch| matches!(touch.1, Aspect::Whole | Aspect::Content))
            .map(|touch| touch.0)
            .collect();
        for part in parts {
            let Part::Proposal { id, was } = part else {
                continue;
            };
            let now = self.board.proposals.get(id).map(|proposal| proposal.status);
            let undone = now == Some(ProposalStatus::Accepted);
            if undone && was.status == ProposalStatus::Pending {
                let touched = was.touches();
                if !touched.iter().any(|(it, _)| changed.contains(it)) {
                    was.base_seq = self.board.next_seq();
                }
            }
        }
    }

    /// The board that undo gives has to follow the rules for any board.
    fn check_result(&self, new: &Board, op: &Op) -> Result<(), UndoError> {
        let Op::Restore { parts } = op else {
            return Ok(());
        };
        self.check_hidden(new, parts)?;
        self.check_hidden_problems(new, parts)?;
        for node in new.nodes.values() {
            if let Some(home) = node
                .home
                .filter(|it| !new.problems.contains_key(&it.problem))
            {
                let node = (Subject::Node(node.id), &node.added.by);
                return Err(self.needs(node, &[Subject::Problem(home.problem)]));
            }
        }
        for link in new.links.values() {
            let kind = |id: NodeId| new.nodes.get(&id).map(|node| &node.content.kind);
            let fits = match (kind(link.from), kind(link.to)) {
                (Some(from), Some(to)) => joins(link.content.kind, from, to),
                _ => false,
            };
            if !fits {
                let cards = [Subject::Node(link.from), Subject::Node(link.to)];
                return Err(self.needs((Subject::Link(link.id), &link.added.by), &cards));
            }
        }
        match tangle(new) {
            Some(error) => Err(error.into()),
            None => Ok(()),
        }
    }

    /// An item would be left without what it needs. Either someone put it there since, or this
    /// undo brings it back and what it needs has changed.
    fn needs(&self, (item, adder): (Subject, &Actor), needed: &[Subject]) -> UndoError {
        if self.board.has(item) {
            let by = self.last_change(item).map_or(adder, |record| &record.actor);
            return self.name(item, by, |item, by| UndoError::NeededBy { item, by });
        }
        let changed = needed
            .iter()
            .find_map(|it| Some((*it, self.last_change(*it)?)));
        changed.map_or(UndoError::Hidden, |(item, record)| {
            let at = record.at;
            self.name(item, &record.actor, |item, by| UndoError::ChangedSince {
                item,
                by,
                at,
            })
        })
    }

    fn last_change(&self, item: Subject) -> Option<&OpRecord> {
        let mut later = self.later.iter().rev();
        later.find(|record| self.touches(record).iter().any(|touch| touch.0 == item))
    }

    /// Names who is in the way, unless the user can't see the item.
    fn name(
        &self,
        item: Subject,
        by: &Actor,
        error: impl FnOnce(Subject, Box<Actor>) -> UndoError,
    ) -> UndoError {
        if self.saw(item) {
            error(item, Box::new(by.clone()))
        } else {
            UndoError::Hidden
        }
    }

    /// Whether the user sees the item, or saw it when it was removed.
    fn saw(&self, item: Subject) -> bool {
        let user = Some(self.user);
        if self.board.has(item) {
            return self.board.sees(user, item);
        }
        let removed = || self.later.iter().rev().flat_map(|record| &record.before);
        let saw_node = |id: NodeId| match self.board.nodes.get(&id) {
            Some(node) => node.visibility.open_to(user),
            None => removed()
                .find_map(|part| match part {
                    Part::Node { id: it, was } if *it == id => was.as_ref(),
                    _ => None,
                })
                .is_some_and(|node| node.visibility.open_to(user)),
        };
        match item {
            Subject::Node(id) => saw_node(id),
            Subject::Link(id) => removed()
                .find_map(|part| match part {
                    Part::Link { id: it, was } if *it == id => was.as_ref(),
                    _ => None,
                })
                .is_some_and(|link| {
                    link.visibility.open_to(user) && saw_node(link.from) && saw_node(link.to)
                }),
            Subject::Problem(_) | Subject::Paragraph(_) | Subject::Proposal(_) => true,
        }
    }
}
