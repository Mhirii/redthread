//! Every rule a change has to follow. `who.rs` says who may make it.

use std::collections::BTreeSet;

use super::apply::{Entry, change_role};
use super::sight::Subject;
use super::stale::is_stale;
use super::who::{first_level, may_explain, may_withdraw};
use super::{
    Actor, BeforeAfter, Board, CardRole, Consequence, EvidenceContent, Filled, Home,
    HypothesisStatus, ItemId, LONG_TEXT_CHARS, LeftOut, Level, Lines, Link, LinkContent, LinkId,
    LinkKind, Measured, Node, NodeContent, NodeId, NodeKind, ObservedTime, Op, OpError, Part,
    ProposalStatus, PublishCase, ReportVersion, RunId, SHORT_TEXT_CHARS, STROKE_POINTS, Section,
    Seq, Source, Stroke, TITLE_CHARS, TimeSource, Verdict,
};
use crate::{FailureCode, UserId};

/// The size of a drawing, in the units of a stroke's points.
const DRAWING: (u16, u16) = (2880, 1520);

/// Checks one op and does it. The op that comes back is the one to store: it has the marks that
/// only this crate may set.
pub(super) fn checked(
    board: &mut Board,
    entry: &Entry<'_>,
    op: Op,
) -> Result<(Op, Vec<Part>), OpError> {
    let rules = Rules {
        user: entry.actor.user(),
        actor: entry.actor,
        author: match entry.from_proposal {
            Some(id) => &board
                .proposals
                .get(&id)
                .ok_or(OpError::NotFound)?
                .actor
                .clone(),
            None => entry.actor,
        },
    };
    let op = rules.check(board, entry, op)?;
    let dropped = match &op {
        Op::SetRole { id, role } => rules.links_a_role_drops(board, *id, *role)?,
        _ => Vec::new(),
    };
    let before = entry.run(board, &op, &dropped)?;
    // These can show a link to the whole team that closes a circle with links its owner never saw.
    if let Op::SetLevel { .. } | Op::Publish { .. } = op
        && let Some(error) = tangle(board)
    {
        return Err(error);
    }
    Ok((op, before))
}

struct Rules<'a> {
    /// Whose view of the board counts.
    user: Option<UserId>,
    actor: &'a Actor,
    /// Who gets the marks: the author of a proposal, not who accepts it.
    author: &'a Actor,
}

impl Rules<'_> {
    fn check(&self, board: &Board, entry: &Entry<'_>, mut op: Op) -> Result<Op, OpError> {
        match &mut op {
            Op::AddProblem { id, name, .. } => {
                unused(board, Subject::Problem(*id))?;
                filled(name, TITLE_CHARS)?;
            }
            Op::RenameProblem { id, name } => {
                board.problem_for(self.user, *id)?;
                filled(name, TITLE_CHARS)?;
            }
            Op::PlaceProblem { id, .. } => {
                board.problem_for(self.user, *id)?;
            }
            Op::MergeProblems { from, into } => {
                board.problem_for(self.user, *from)?;
                board.problem_for(self.user, *into)?;
                refuse_if(from == into, OpError::MergedIntoItself)?;
            }

            Op::AddNode {
                id,
                home,
                level,
                content,
            } => {
                unused(board, Subject::Node(*id))?;
                let level = level.get_or_insert_with(|| first_level(&content.kind, self.actor));
                self.owned(*level)?;
                self.in_a_problem(board, &content.kind, *home)?;
                self.new_content(content)?;
            }
            Op::EditNode { id, title, body } => {
                let node = self.node(board, *id)?;
                refuse_if(title.is_none() && body.is_none(), OpError::Empty)?;
                if let Some(title) = title {
                    check_title(title, &node.content.kind)?;
                }
                if let Some(body) = body {
                    short_enough(body, LONG_TEXT_CHARS)?;
                }
            }
            Op::MoveNode { id, home } => {
                let node = self.node(board, *id)?;
                self.in_a_problem(board, &node.content.kind, Some(*home))?;
            }
            Op::RemoveNode { id } => {
                self.node(board, *id)?;
            }
            Op::SetHypothesis { id, verdict } => {
                let node = self.node(board, *id)?;
                needs(matches!(node.content.kind, NodeKind::Hypothesis { .. }))?;
                if let Verdict::RuledOut { reason } = verdict {
                    filled(reason, SHORT_TEXT_CHARS)?;
                }
            }
            Op::SetCause { id, .. } => {
                let node = self.node(board, *id)?;
                needs(matches!(node.content.kind, NodeKind::RootCause { .. }))?;
            }
            Op::SetRole { id, role } => {
                let node = self.node(board, *id)?;
                needs(change_role(&node.content.kind, *role).is_some())?;
            }
            Op::SetRuns { id, runs } => {
                let (_, left_out) = runs_of(self.node(board, *id)?)?;
                check_runs(runs, left_out)?;
            }
            Op::SetWouldSettle { id, text } => {
                let node = self.node(board, *id)?;
                needs(matches!(node.content.kind, NodeKind::Hypothesis { .. }))?;
                short_enough(text, SHORT_TEXT_CHARS)?;
            }
            Op::SetLeftOut { id, left_out } => {
                let (runs, _) = runs_of(self.node(board, *id)?)?;
                check_runs(runs, *left_out)?;
            }
            Op::SetTime { id, time } => {
                let kind = &self.node(board, *id)?.content.kind;
                needs(matches!(
                    kind,
                    NodeKind::Symptom { .. } | NodeKind::Evidence { .. }
                ))?;
                self.mark_time(time);
            }
            Op::SetFindings {
                id,
                measured,
                consequences,
                time,
                phases: _,
                affected,
            } => {
                let node = self.node(board, *id)?;
                needs(matches!(node.content.kind, NodeKind::Symptom { .. }))?;
                check_measured(measured.as_ref())?;
                check_consequences(consequences)?;
                self.mark_time(time);
                check_names(affected.as_deref().unwrap_or_default())?;
            }
            Op::SetEvidence {
                id,
                run,
                content,
                strokes,
            } => {
                let node = self.node(board, *id)?;
                needs(matches!(node.content.kind, NodeKind::Evidence { .. }))?;
                check_evidence(*run, content, strokes)?;
            }
            Op::SetRecommendation {
                id, effort, values, ..
            } => {
                let node = self.node(board, *id)?;
                needs(matches!(node.content.kind, NodeKind::Recommendation { .. }))?;
                short_enough(effort, SHORT_TEXT_CHARS)?;
                check_values(values)?;
            }
            Op::SetChange { id, values, .. } => {
                let node = self.node(board, *id)?;
                needs(matches!(node.content.kind, NodeKind::Change { .. }))?;
                check_values(values)?;
            }
            Op::AnswerQuestion { id, text } => {
                let node = self.node(board, *id)?;
                needs(matches!(node.content.kind, NodeKind::OpenQuestion { .. }))?;
                if let Some(text) = text {
                    filled(text, LONG_TEXT_CHARS)?;
                }
            }

            Op::AddLink {
                id,
                from,
                to,
                level,
                content,
            } => {
                unused(board, Subject::Link(*id))?;
                self.owned(*level)?;
                short_enough(&content.rationale, SHORT_TEXT_CHARS)?;
                self.mark_side(content);
                content.rationale_by = self.author.mark_of(&content.rationale);
                self.check_new_link(board, *from, *to, content.kind)?;
            }
            Op::EditLink { id, rationale } => {
                board.link_for(self.user, *id)?;
                short_enough(rationale, SHORT_TEXT_CHARS)?;
            }
            Op::SetSide { id, side } => {
                let link = board.link_for(self.user, *id)?;
                needs(takes_a_side(link.content.kind))?;
                let from = &self.node(board, link.from)?.content.kind;
                let to = &self.node(board, link.to)?.content.kind;
                refuse_if(!joins(side.link_kind(), from, to), OpError::PairNotAllowed)?;
            }
            Op::RemoveLink { id } => {
                board.link_for(self.user, *id)?;
            }

            Op::Verify { item } => self.check_verify(board, *item)?,
            Op::Publish { item } => self.check_publish(board, *item)?,
            Op::SetLevel { item, level } => self.check_level(board, *item, *level)?,

            Op::Propose {
                id,
                base_seq,
                ops,
                reason,
                publish_case,
                confidence: _,
                rests_on,
            } => {
                unused(board, Subject::Proposal(*id))?;
                refuse_if(*base_seq > board.seq, OpError::FromTheFuture)?;
                short_enough(reason, SHORT_TEXT_CHARS)?;
                if let Some(case) = publish_case {
                    short_enough(&case.impact, SHORT_TEXT_CHARS)?;
                    short_enough(&case.if_hidden, SHORT_TEXT_CHARS)?;
                }
                for card in rests_on.iter() {
                    self.node(board, *card)?;
                }
                *ops = self.check_proposed(board, entry, std::mem::take(ops))?;
                if ops.iter().any(|op| matches!(op, Op::Publish { .. })) {
                    check_publish_request(reason, publish_case.as_ref())?;
                }
            }
            Op::DecideProposal {
                id,
                accepted,
                why,
                position,
            } => {
                let proposal = board.proposal_for(self.user, *id)?;
                // Accepting has its own action, which also makes the changes.
                refuse_if(*accepted, OpError::NotAllowed)?;
                let waiting = proposal.status == ProposalStatus::Pending;
                refuse_if(!waiting, OpError::AlreadyDecidedProposal)?;
                check_why(why.as_deref())?;
                *position = Some(entry.seq);
            }
            Op::WithdrawProposal { id } => {
                let proposal = board.proposal_for(self.user, *id)?;
                let may = may_withdraw(self.actor, proposal, is_stale(board, proposal));
                refuse_if(!may, OpError::NotAllowed)?;
                let waiting = proposal.status == ProposalStatus::Pending;
                refuse_if(!waiting, OpError::AlreadyDecidedProposal)?;
            }
            Op::ExplainNo { id, why } => {
                let proposal = board.proposal_for(self.user, *id)?;
                refuse_if(!may_explain(self.actor, proposal), OpError::NotAllowed)?;
                check_why(why.as_deref())?;
            }

            Op::WriteParagraph {
                base_seq,
                version,
                section,
                text,
                fixed,
                rests_on,
                ..
            } => {
                refuse_if(*base_seq > board.seq, OpError::FromTheFuture)?;
                short_enough(text, LONG_TEXT_CHARS)?;
                short_enough(fixed.as_deref().unwrap_or_default(), LONG_TEXT_CHARS)?;
                self.check_paragraph(board, *version, section, rests_on)?;
            }
            Op::RemoveParagraph { id } => {
                refuse_if(!board.has(Subject::Paragraph(*id)), OpError::NotFound)?;
            }
            Op::Restore { .. } => return Err(OpError::NotAllowed),
        }
        Ok(op)
    }

    fn node<'b>(&self, board: &'b Board, id: NodeId) -> Result<&'b Node, OpError> {
        board.node_for(self.user, id)
    }

    /// Evidence is in no problem. Every other card is in one that exists.
    fn in_a_problem(
        &self,
        board: &Board,
        kind: &NodeKind,
        home: Option<Home>,
    ) -> Result<(), OpError> {
        match (kind, home) {
            (NodeKind::Evidence { .. }, None) => Ok(()),
            (NodeKind::Evidence { .. }, Some(_)) | (_, None) => Err(OpError::WrongHome),
            (_, Some(home)) => board.problem_for(self.user, home.problem).map(|_| ()),
        }
    }

    fn owned(&self, level: Level) -> Result<(), OpError> {
        let nobody = level == Level::Private && self.user.is_none();
        refuse_if(nobody, OpError::PrivateWithoutOwner)
    }

    fn new_content(&self, content: &mut NodeContent) -> Result<(), OpError> {
        check_title(&content.title, &content.kind)?;
        short_enough(&content.body, LONG_TEXT_CHARS)?;
        content.mark_new(self.author);
        match &mut content.kind {
            NodeKind::Symptom {
                time,
                measured,
                consequences,
                affected,
                codes,
                ..
            } => {
                self.mark_time(time);
                check_measured(measured.as_ref())?;
                check_consequences(consequences)?;
                check_codes(codes)?;
                check_names(affected)
            }
            NodeKind::Evidence {
                run,
                time,
                content: shown,
                strokes,
                body_by,
            } => {
                self.mark_time(time);
                *body_by = self.author.mark_of(&content.body);
                check_evidence(*run, shown, strokes)
            }
            NodeKind::Hypothesis {
                runs,
                status,
                would_settle,
                left_out,
            } => {
                refuse_if(*status != HypothesisStatus::Open, OpError::AlreadyDecided)?;
                short_enough(would_settle, SHORT_TEXT_CHARS)?;
                check_runs(runs, *left_out)
            }
            NodeKind::RootCause {
                runs,
                confirmed,
                left_out,
            } => {
                refuse_if(confirmed.is_some(), OpError::AlreadyDecided)?;
                check_runs(runs, *left_out)
            }
            NodeKind::Recommendation { effort, values, .. } => {
                short_enough(effort, SHORT_TEXT_CHARS)?;
                check_values(values)
            }
            NodeKind::Change { values, .. } => check_values(values),
            NodeKind::OpenQuestion { impact, answer, .. } => {
                refuse_if(answer.is_some(), OpError::AlreadyDecided)?;
                refuse_if(*impact > 100, OpError::ImpactTooHigh)
            }
            NodeKind::Note => Ok(()),
        }
    }

    /// Only a person can say that a person set it. What an AI read itself says so.
    fn mark_time(&self, time: &mut Option<ObservedTime>) {
        let Some(time) = time else { return };
        time.source = match (time.source, self.author) {
            (TimeSource::Human | TimeSource::Ai, Actor::Person { .. }) => TimeSource::Human,
            (TimeSource::Human | TimeSource::Ai, Actor::Agent { .. }) => TimeSource::Ai,
            (TimeSource::Human | TimeSource::Ai, Actor::Algorithm { .. }) => TimeSource::Data,
            (known, _) => known,
        };
    }

    /// A side is open only when none was chosen: `about` with an open mark.
    fn mark_side(&self, content: &mut LinkContent) {
        let undecided = content.kind == LinkKind::About && content.side_by == Filled::Open;
        content.side_by = if undecided || !takes_a_side(content.kind) {
            Filled::Open
        } else {
            self.author.mark()
        };
    }

    fn check_new_link(
        &self,
        board: &Board,
        from: NodeId,
        to: NodeId,
        kind: LinkKind,
    ) -> Result<(), OpError> {
        let (start, end) = (self.node(board, from)?, self.node(board, to)?);
        refuse_if(from == to, OpError::LinkToItself)?;
        let (start, end) = (&start.content.kind, &end.content.kind);
        refuse_if(!joins(kind, start, end), OpError::PairNotAllowed)?;
        if let (NodeKind::Symptom { run: a, .. }, NodeKind::Symptom { run: b, .. }) = (start, end) {
            refuse_if(a == b, OpError::SameRun)?;
        }
        let new = sameness(kind, from, to);
        let mut seen = board
            .links
            .values()
            .filter(|l| board.sees_link(self.user, l));
        let twice = seen.any(|link| sameness(link.content.kind, link.from, link.to) == new);
        refuse_if(twice, OpError::DuplicateLink)?;
        let circle = kind == LinkKind::Causes && leads_to(board, self.user, to, from);
        refuse_if(circle, OpError::Circle)
    }

    /// The links that no longer fit a card in its new role. Refused when the actor can see one,
    /// because they can remove it first.
    fn links_a_role_drops(
        &self,
        board: &Board,
        id: NodeId,
        role: CardRole,
    ) -> Result<Vec<LinkId>, OpError> {
        let kind = &self.node(board, id)?.content.kind;
        let new = change_role(kind, role).ok_or(OpError::WrongKind)?;
        let mut dropped = Vec::new();
        for link in board.links.values() {
            let kind_of = |end: NodeId| match board.nodes.get(&end) {
                _ if end == id => Some(&new),
                node => node.map(|node| &node.content.kind),
            };
            let fits = match (kind_of(link.from), kind_of(link.to)) {
                (Some(from), Some(to)) => joins(link.content.kind, from, to),
                _ => false,
            };
            if !fits {
                refuse_if(board.sees_link(self.user, link), OpError::PairNotAllowed)?;
                dropped.push(link.id);
            }
        }
        Ok(dropped)
    }

    fn check_verify(&self, board: &Board, item: ItemId) -> Result<(), OpError> {
        self.seen(board, item)?;
        refuse_if(!self.actor.is_person(), OpError::NotAllowed)?;
        if let ItemId::Node(id) = item {
            let node = self.node(board, id)?;
            // Checking a public card shows it to viewers.
            let unproven = node.visibility.is_public() && node.content.kind.is_unconfirmed();
            refuse_if(unproven, OpError::NotConfirmed)?;
        }
        Ok(())
    }

    fn check_publish(&self, board: &Board, item: ItemId) -> Result<(), OpError> {
        refuse_if(!self.actor.is_person(), OpError::NotAllowed)?;
        let (public, verified) = match item {
            ItemId::Problem(id) => {
                let problem = board.problem_for(self.user, id)?;
                (problem.visibility.is_public(), problem.verified)
            }
            ItemId::Node(id) => {
                let node = self.node(board, id)?;
                refuse_if(node.content.kind.is_unconfirmed(), OpError::NotConfirmed)?;
                (node.visibility.is_public(), node.verified)
            }
            ItemId::Link(id) => {
                let link = board.link_for(self.user, id)?;
                let shown = |id| Ok(self.node(board, id)?.visibility.is_public());
                let both = shown(link.from)? && shown(link.to)?;
                refuse_if(!both, OpError::CardsNotPublic)?;
                (link.visibility.is_public(), link.verified)
            }
        };
        refuse_if(public, OpError::AlreadyPublic)?;
        refuse_if(verified.is_none(), OpError::NotVerified)
    }

    fn check_level(&self, board: &Board, item: ItemId, level: Level) -> Result<(), OpError> {
        self.seen(board, item)?;
        if level == Level::Internal {
            return Ok(());
        }
        let added = match item {
            ItemId::Problem(_) => return Err(OpError::PrivateProblem),
            ItemId::Node(id) => &self.node(board, id)?.added,
            ItemId::Link(id) => &board.link_for(self.user, id)?.added,
        };
        self.owned(level)?;
        refuse_if(added.by.user() != self.user, OpError::AddedBySomeoneElse)
    }

    fn seen(&self, board: &Board, item: ItemId) -> Result<(), OpError> {
        refuse_if(!board.sees(self.user, item.into()), OpError::NotFound)
    }

    /// Tries the ops one after the other on a copy, so that a proposal nobody could ever accept
    /// is refused when it is written. A request to publish may come before the check it needs.
    fn check_proposed(
        &self,
        board: &Board,
        entry: &Entry<'_>,
        ops: Vec<Op>,
    ) -> Result<Vec<Op>, OpError> {
        refuse_if(ops.is_empty(), OpError::Empty)?;
        let mut trial = board.clone();
        let mut added = BTreeSet::new();
        let mut checked_ops = Vec::with_capacity(ops.len());
        for op in ops {
            added.extend(op.adds());
            let op = match op {
                Op::Verify { .. }
                | Op::Propose { .. }
                | Op::DecideProposal { .. }
                | Op::WithdrawProposal { .. }
                | Op::ExplainNo { .. }
                | Op::Restore { .. } => return Err(OpError::NotInAProposal),
                Op::Publish { item } => {
                    self.seen(&trial, item)?;
                    // Nobody can have checked what this same proposal changes.
                    let unchecked = trial.changed_after(board.seq, item);
                    refuse_if(unchecked, OpError::NotVerified)?;
                    Op::Publish { item }
                }
                op => {
                    let decides = match &op {
                        Op::SetHypothesis { id, verdict } => {
                            (*verdict != Verdict::Open).then_some(*id)
                        }
                        Op::SetCause { id, confirmed } => confirmed.then_some(*id),
                        _ => None,
                    };
                    let own = decides.is_some_and(|id| added.contains(&Subject::Node(id)));
                    refuse_if(own, OpError::DecidesItsOwnCard)?;
                    let entry = Entry {
                        seq: trial.next_seq(),
                        ..*entry
                    };
                    checked(&mut trial, &entry, op)?.0
                }
            };
            checked_ops.push(op);
        }
        Ok(checked_ops)
    }

    fn check_paragraph(
        &self,
        board: &Board,
        version: ReportVersion,
        section: &Section,
        rests_on: &BTreeSet<NodeId>,
    ) -> Result<(), OpError> {
        if let Some(id) = section.card() {
            let kind = &self.node(board, id)?.content.kind;
            needs(match section {
                Section::Finding { .. } => matches!(kind, NodeKind::RootCause { .. }),
                _ => matches!(kind, NodeKind::Recommendation { .. }),
            })?;
        }
        for id in rests_on.iter().copied().chain(section.card()) {
            let node = self.node(board, id)?;
            let proven = match node.content.kind {
                NodeKind::Symptom { .. }
                | NodeKind::Change { .. }
                | NodeKind::Recommendation { .. } => true,
                NodeKind::Hypothesis { .. } | NodeKind::RootCause { .. } => {
                    !node.content.kind.is_unconfirmed()
                }
                _ => false,
            };
            let seen = match version {
                ReportVersion::Internal => node.visibility.open_to(None),
                ReportVersion::Client => node.visibility.is_public(),
            };
            refuse_if(!proven || !seen, OpError::UnprovenCard)?;
        }
        Ok(())
    }
}

impl Board {
    /// Whether an item's content changed after a position. A new link doesn't count, because
    /// accepting it is the check.
    fn changed_after(&self, seq: Seq, item: ItemId) -> bool {
        match item {
            ItemId::Problem(id) => (self.problems.get(&id)).is_some_and(|it| it.content_seq > seq),
            ItemId::Node(id) => (self.nodes.get(&id)).is_some_and(|it| it.content_seq > seq),
            ItemId::Link(id) => (self.links.get(&id))
                .is_some_and(|it| it.content_seq > seq && it.content_seq != it.added.seq),
        }
    }
}

impl NodeKind {
    /// A hypothesis or root cause that nobody confirmed. Never true for another kind.
    fn is_unconfirmed(&self) -> bool {
        match self {
            Self::Hypothesis { status, .. } => {
                !matches!(status, HypothesisStatus::Confirmed { .. })
            }
            Self::RootCause { confirmed, .. } => confirmed.is_none(),
            _ => false,
        }
    }

    /// The results that don't count, once the card is confirmed.
    pub fn left_out(&self) -> Option<LeftOut> {
        match self {
            Self::Hypothesis { left_out, .. } | Self::RootCause { left_out, .. } => {
                left_out.filter(|_| !self.is_unconfirmed())
            }
            _ => None,
        }
    }
}

/// Which items a link can join, and in which direction.
pub(super) fn joins(link: LinkKind, from: &NodeKind, to: &NodeKind) -> bool {
    use NodeKind::{
        Change, Evidence, Hypothesis, OpenQuestion, Recommendation, RootCause, Symptom,
    };
    match link {
        LinkKind::Supports => matches!(
            (from, to),
            (
                Evidence { .. },
                Symptom { .. } | Hypothesis { .. } | RootCause { .. }
            )
        ),
        LinkKind::Contradicts => {
            matches!(
                (from, to),
                (Evidence { .. }, Hypothesis { .. } | RootCause { .. })
            )
        }
        LinkKind::About => matches!(
            (from, to),
            (
                Evidence { .. },
                Symptom { .. } | Hypothesis { .. } | RootCause { .. } | OpenQuestion { .. }
            )
        ),
        LinkKind::Causes => matches!(
            (from, to),
            (
                Hypothesis { .. } | RootCause { .. },
                Symptom { .. } | Hypothesis { .. }
            )
        ),
        LinkKind::Fixes => matches!((from, to), (Recommendation { .. }, RootCause { .. })),
        LinkKind::Answers => matches!((from, to), (Evidence { .. }, OpenQuestion { .. })),
        LinkKind::Recurs => matches!((from, to), (Symptom { .. }, Symptom { .. })),
        LinkKind::Affects => matches!(
            (from, to),
            (
                Change { .. },
                Symptom { .. } | Evidence { .. } | Hypothesis { .. }
            )
        ),
        LinkKind::Needs => matches!(
            (from, to),
            (
                Symptom { .. } | Hypothesis { .. } | RootCause { .. },
                OpenQuestion { .. }
            )
        ),
    }
}

fn takes_a_side(kind: LinkKind) -> bool {
    matches!(
        kind,
        LinkKind::Supports | LinkKind::Contradicts | LinkKind::About
    )
}

/// Two links are the same when this is equal. The side is a choice on one link, and `recurs` has
/// no direction.
fn sameness(kind: LinkKind, from: NodeId, to: NodeId) -> (LinkKind, NodeId, NodeId) {
    match kind {
        LinkKind::Recurs => (kind, from.min(to), from.max(to)),
        _ if takes_a_side(kind) => (LinkKind::About, from, to),
        _ => (kind, from, to),
    }
}

/// Whether following the causes this person can see leads from one card to another.
fn leads_to(board: &Board, user: Option<UserId>, from: NodeId, to: NodeId) -> bool {
    let causes: Vec<&Link> = board
        .links
        .values()
        .filter(|link| link.content.kind == LinkKind::Causes && board.sees_link(user, link))
        .collect();
    let mut seen = BTreeSet::from([from]);
    let mut next = vec![from];
    while let Some(card) = next.pop() {
        if card == to {
            return true;
        }
        let effects = causes.iter().filter(|link| link.from == card);
        next.extend(effects.map(|link| link.to).filter(|id| seen.insert(*id)));
    }
    false
}

/// Whether a link closes a circle or repeats another one, among those the whole team sees.
pub(super) fn tangle(board: &Board) -> Option<OpError> {
    let mut seen = BTreeSet::new();
    for link in board.links.values().filter(|l| board.sees_link(None, l)) {
        if !seen.insert(sameness(link.content.kind, link.from, link.to)) {
            return Some(OpError::DuplicateLink);
        }
        let causes = link.content.kind == LinkKind::Causes;
        if causes && leads_to(board, None, link.to, link.from) {
            return Some(OpError::Circle);
        }
    }
    None
}

fn refuse_if(wrong: bool, error: OpError) -> Result<(), OpError> {
    if wrong { Err(error) } else { Ok(()) }
}

fn needs(right_kind: bool) -> Result<(), OpError> {
    refuse_if(!right_kind, OpError::WrongKind)
}

fn unused(board: &Board, subject: Subject) -> Result<(), OpError> {
    refuse_if(board.has(subject), OpError::IdInUse)
}

fn short_enough(text: &str, most: usize) -> Result<(), OpError> {
    refuse_if(text.chars().count() > most, OpError::TextTooLong)
}

pub(super) fn filled(text: &str, most: usize) -> Result<(), OpError> {
    refuse_if(text.trim().is_empty(), OpError::EmptyText)?;
    short_enough(text, most)
}

fn check_title(title: &str, kind: &NodeKind) -> Result<(), OpError> {
    match kind {
        NodeKind::Note => short_enough(title, TITLE_CHARS),
        _ => filled(title, TITLE_CHARS),
    }
}

fn runs_of(node: &Node) -> Result<(&BTreeSet<RunId>, Option<LeftOut>), OpError> {
    match &node.content.kind {
        NodeKind::Hypothesis { runs, left_out, .. }
        | NodeKind::RootCause { runs, left_out, .. } => Ok((runs, *left_out)),
        _ => Err(OpError::WrongKind),
    }
}

fn check_runs(runs: &BTreeSet<RunId>, left_out: Option<LeftOut>) -> Result<(), OpError> {
    refuse_if(runs.is_empty(), OpError::NoRun)?;
    let elsewhere = left_out.is_some_and(|left_out| !runs.contains(&left_out.run));
    refuse_if(elsewhere, OpError::LeftOutOfAnotherRun)
}

fn check_why(why: Option<&str>) -> Result<(), OpError> {
    why.map_or(Ok(()), |why| filled(why, SHORT_TEXT_CHARS))
}

fn check_measured(measured: Option<&Measured>) -> Result<(), OpError> {
    measured.map_or(Ok(()), |it| filled(&it.metric, SHORT_TEXT_CHARS))
}

fn check_names(names: &[String]) -> Result<(), OpError> {
    let mut names = names.iter();
    names.try_for_each(|name| filled(name, SHORT_TEXT_CHARS))
}

/// A name can be empty, as in every record from before format 3.
fn check_consequences(consequences: &[Consequence]) -> Result<(), OpError> {
    let mut names = consequences.iter().map(|it| &it.name);
    names.try_for_each(|name| short_enough(name, SHORT_TEXT_CHARS))
}

fn check_codes(codes: &[FailureCode]) -> Result<(), OpError> {
    let mut texts = codes.iter().flat_map(|it| [&it.code, &it.message]);
    texts.try_for_each(|text| short_enough(text, SHORT_TEXT_CHARS))
}

fn check_values(values: &[BeforeAfter]) -> Result<(), OpError> {
    let mut texts = values
        .iter()
        .flat_map(|it| [&it.what, &it.before, &it.after]);
    texts.try_for_each(|text| short_enough(text, SHORT_TEXT_CHARS))
}

fn check_evidence(
    run: Option<RunId>,
    content: &EvidenceContent,
    strokes: &[Stroke],
) -> Result<(), OpError> {
    match content {
        EvidenceContent::File { .. } => {}
        EvidenceContent::Text { text } => short_enough(text, LONG_TEXT_CHARS)?,
        EvidenceContent::Drawing { source, .. } => match source {
            Source::Query { sql } => {
                refuse_if(run.is_none(), OpError::QueryWithoutRun)?;
                filled(sql, LONG_TEXT_CHARS)?;
            }
            Source::File {
                lines,
                columns,
                highlight,
                ..
            } => {
                let wrong = |lines: &Lines| lines.first == 0 || lines.last < lines.first;
                let any = lines.iter().chain(highlight).any(wrong);
                refuse_if(any, OpError::WrongLines)?;
                for column in columns {
                    filled(column, SHORT_TEXT_CHARS)?;
                }
            }
        },
    }
    let mut points = strokes.iter().flat_map(|stroke| &stroke.0);
    let count = strokes.iter().map(|stroke| stroke.0.len()).sum::<usize>();
    refuse_if(count > STROKE_POINTS, OpError::TooManyPoints)?;
    let outside = points.any(|point| point.x > DRAWING.0 || point.y > DRAWING.1);
    refuse_if(outside, OpError::PointOutside)
}

fn check_publish_request(reason: &str, case: Option<&PublishCase>) -> Result<(), OpError> {
    let parts = case.map(|case| [reason, &case.impact, &case.if_hidden]);
    let complete = parts.is_some_and(|parts| parts.iter().all(|part| !part.trim().is_empty()));
    refuse_if(!complete, OpError::IncompletePublishRequest)
}
