//! Who may do what. The choices most likely to change each have one function here:
//! what an AI or algorithm writes directly (`writes_directly`), whether an AI can accept
//! (`may_accept`), and that notes start private (`first_level`). What a person entered is safe from
//! both (`keeps_what_a_person_entered`).

use super::entered::{changes_left_out, changes_what_was_checked, replaces_a_persons};
use super::rules::filled;
use super::{
    Actor, Board, EvidenceContent, Filled, ItemId, Level, LinkKind, NodeId, NodeKind, Op, OpError,
    Part, Proposal, ProposalStatus, Source, TITLE_CHARS, Visibility,
};

/// The level of a new item when nobody chose one.
pub(super) fn first_level(kind: &NodeKind, actor: &Actor) -> Level {
    match kind {
        NodeKind::Note if actor.user().is_some() => Level::Private,
        _ => Level::Internal,
    }
}

/// Whether the actor may do this without a proposal.
pub(super) fn may_do(board: &Board, actor: &Actor, op: &Op) -> Result<(), OpError> {
    if actor.is_person() || writes_directly(board, actor, op)? {
        Ok(())
    } else {
        Err(OpError::NotAllowed)
    }
}

/// What an AI or an algorithm writes without a proposal. Everything else has to be proposed.
fn writes_directly(board: &Board, actor: &Actor, op: &Op) -> Result<bool, OpError> {
    let user = actor.user();
    let node = |id: &NodeId| board.node_for(user, *id);
    let agent = matches!(actor, Actor::Agent { .. });
    Ok(match op {
        Op::Propose { .. } | Op::WriteParagraph { .. } => true,

        Op::AddNode { content, .. } => match content.kind {
            NodeKind::Note => agent,
            NodeKind::Symptom { .. } | NodeKind::OpenQuestion { .. } => !agent,
            // It only points at a file, and says nothing itself.
            NodeKind::Evidence {
                content:
                    EvidenceContent::Drawing {
                        source: Source::File { .. },
                        ..
                    },
                ..
            } => !agent,
            _ => false,
        },
        Op::AddProblem { .. } | Op::WithdrawProposal { .. } => !agent,
        // Only to a question of its own.
        Op::AddLink { to, content, .. } if content.kind == LinkKind::Needs => {
            same_algorithm(actor, &node(to)?.added.by)
        }
        // Evidence of its own on a symptom of its own.
        Op::AddLink {
            from, to, content, ..
        } if content.kind == LinkKind::About => {
            let (from, to) = (node(from)?, node(to)?);
            matches!(to.content.kind, NodeKind::Symptom { .. })
                && same_algorithm(actor, &from.added.by)
                && same_algorithm(actor, &to.added.by)
        }
        Op::SetFindings { id, .. } => {
            node(id)?;
            !agent
        }

        // `resolve_proposal` checks the `approve` permission, as it does for accepting.
        Op::DecideProposal { .. } => agent,
        Op::SetLevel { item, level } => agent && is_less_visible(board, actor, *item, *level)?,
        Op::EditNode { id, title, body } => {
            let open = matches!(
                node(id)?.content.kind,
                NodeKind::Evidence {
                    body_by: Filled::Open,
                    ..
                }
            );
            agent && open && title.is_none() && body.is_some()
        }
        Op::SetTime { id, time } => {
            let open = node(id)?.content.kind.time().is_none();
            agent && open && time.is_some()
        }
        Op::SetSide { id, .. } => {
            let link = board.link_for(user, *id)?;
            agent && link.content.side_by == Filled::Open
        }
        _ => false,
    })
}

fn same_algorithm(actor: &Actor, other: &Actor) -> bool {
    match (actor, other) {
        (Actor::Algorithm { name, .. }, Actor::Algorithm { name: other, .. }) => name == other,
        _ => false,
    }
}

/// An algorithm takes back its own suggestions, whoever started it. It also takes back those that
/// an AI made for the person who started it, because what it asked the AI for may be off. Nobody can accept
/// a stale one, so any algorithm takes back that of another.
pub(super) fn may_withdraw(actor: &Actor, proposal: &Proposal, is_stale: bool) -> bool {
    match (actor, &proposal.actor) {
        (Actor::Algorithm { .. }, Actor::Algorithm { .. }) if is_stale => true,
        (
            Actor::Algorithm {
                started_by: Some(user),
                ..
            },
            Actor::Agent { on_behalf_of, .. },
        ) => user == on_behalf_of,
        (actor, author) => same_algorithm(actor, author),
    }
}

/// Only the person who said no knows why. An AI says it with its no.
pub(super) fn may_explain(actor: &Actor, proposal: &Proposal) -> bool {
    let decided = proposal.decided.as_ref();
    proposal.status == ProposalStatus::Denied
        && actor.is_person()
        && decided.is_some_and(|decided| decided.by == *actor)
}

/// What an agent says about its model has to be a name.
pub(super) fn says_who_it_is(actor: &Actor) -> Result<(), OpError> {
    match actor {
        Actor::Agent {
            model: Some(model), ..
        } => filled(model, TITLE_CHARS),
        _ => Ok(()),
    }
}

fn is_less_visible(
    board: &Board,
    actor: &Actor,
    item: ItemId,
    level: Level,
) -> Result<bool, OpError> {
    fn rank<T>(visibility: &Visibility<T>) -> u8 {
        match visibility {
            Visibility::Private { .. } => 0,
            Visibility::Internal => 1,
            Visibility::Public { .. } => 2,
        }
    }
    let now = match item {
        ItemId::Problem(id) => rank(&board.problem_for(actor.user(), id)?.visibility),
        ItemId::Node(id) => rank(&board.node_for(actor.user(), id)?.visibility),
        ItemId::Link(id) => rank(&board.link_for(actor.user(), id)?.visibility),
    };
    let wanted = match level {
        Level::Private => 0,
        Level::Internal => 1,
    };
    Ok(wanted < now)
}

/// Whether the actor may accept this proposal. An AI also needs the `approve` permission, which
/// `service` checks. With it, an AI can confirm a hypothesis or a root cause, but not leave time out
/// of the numbers a client reads.
pub(super) fn may_accept(actor: &Actor, proposal: &Proposal) -> Result<(), OpError> {
    let allowed = match actor {
        Actor::Person { .. } => true,
        Actor::Agent { .. } => !proposal.publishes() && !proposal.ops.iter().any(sets_left_out),
        Actor::Algorithm { .. } => false,
    };
    allowed.then_some(()).ok_or(OpError::NotAllowed)
}

fn sets_left_out(op: &Op) -> bool {
    match op {
        Op::SetLeftOut { .. } => true,
        Op::AddNode { content, .. } => matches!(
            content.kind,
            NodeKind::Hypothesis {
                left_out: Some(_),
                ..
            } | NodeKind::RootCause {
                left_out: Some(_),
                ..
            }
        ),
        _ => false,
    }
}

/// Holds for what an AI or an algorithm does directly and for what an AI accepts, whoever wrote the
/// proposal. `replaced` is what the op just replaced on the board. Which results count is a
/// person's choice too, whoever wrote the card.
pub(super) fn keeps_what_a_person_entered(
    board: &Board,
    actor: &Actor,
    replaced: &[Part],
) -> Result<(), OpError> {
    if actor.is_person() {
        return Ok(());
    }
    if replaced.iter().any(|part| changes_left_out(board, part)) {
        return Err(OpError::NotAllowed);
    }
    let theirs = |part| replaces_a_persons(board, actor.user(), part);
    // An algorithm may still update a symptom's measurements. A person then checks them again.
    let checked =
        matches!(actor, Actor::Agent { .. }) && replaced.iter().any(changes_what_was_checked);
    if checked || replaced.iter().any(theirs) {
        return Err(OpError::EnteredByAPerson);
    }
    Ok(())
}
