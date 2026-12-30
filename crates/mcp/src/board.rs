//! Reading a board. What comes from the service is already only what this person sees.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::{
    Board, CampaignId, FixStatus, HypothesisStatus, Link, LinkId, Node, NodeId, NodeKind, Proposal,
    ProposalStatus, Role, Subject, Visibility, describe, is_stale,
};
use redthread_service::{AuthContext, BoardPage, Service, ServiceError};
use serde_json::{Value, json};

use crate::short::shorten;
use crate::tools::{Arguments, Result};

/// In one word, what a card is and how far it got.
fn kind_and_state(kind: &NodeKind) -> (&'static str, Option<&'static str>) {
    match kind {
        NodeKind::Symptom { .. } => ("symptom", None),
        NodeKind::Evidence { .. } => ("evidence", None),
        NodeKind::Hypothesis { status, .. } => (
            "hypothesis",
            Some(match status {
                HypothesisStatus::Open => "open",
                HypothesisStatus::Confirmed { .. } => "confirmed",
                HypothesisStatus::RuledOut { .. } => "ruled_out",
            }),
        ),
        NodeKind::RootCause { confirmed, .. } => (
            "root_cause",
            Some(if confirmed.is_some() {
                "confirmed"
            } else {
                "open"
            }),
        ),
        NodeKind::Recommendation { status, .. } => (
            "recommendation",
            Some(match status {
                FixStatus::Open => "open",
                FixStatus::Done => "done",
                FixStatus::Worked => "worked",
            }),
        ),
        NodeKind::Change { .. } => ("change", None),
        NodeKind::OpenQuestion { answer, .. } => (
            "open_question",
            Some(if answer.is_some() { "answered" } else { "open" }),
        ),
        NodeKind::Note => ("note", None),
    }
}

fn level<T>(visibility: &Visibility<T>) -> &'static str {
    match visibility {
        Visibility::Private { .. } => "private",
        Visibility::Internal => "internal",
        Visibility::Public { .. } => "public",
    }
}

fn short(node: &Node) -> Value {
    let (kind, state) = kind_and_state(&node.content.kind);
    json!({
        "id": node.id,
        "type": kind,
        "title": node.content.title,
        "state": state,
        "problem": node.home.map(|home| home.problem),
        "visibility": level(&node.visibility),
        "checked": node.verified.is_some(),
    })
}

fn suggestion(board: &Board, proposal: &Proposal) -> Value {
    let waits = proposal.status == ProposalStatus::Pending;
    json!({
        "id": proposal.id,
        "status": proposal.status,
        "by": proposal.actor,
        "at": proposal.at,
        "reason": proposal.reason,
        "changes": proposal.ops,
        "publish_case": proposal.publish_case,
        "how_sure": proposal.confidence,
        "rests_on": proposal.rests_on,
        "decided": proposal.decided,
        "why_not": proposal.why_not,
        "out_of_date": waits && is_stale(board, proposal),
    })
}

/// The whole board in a few lines, as this person sees it.
pub(crate) fn in_short(page: &BoardPage, campaign: &str) -> String {
    let runs = page.runs.iter().map(|run| {
        let name = run.name.clone().unwrap_or_else(|| match run.number {
            // A client isn't told how many there are.
            ..0 => "A run".to_owned(),
            number => format!("Run {number}"),
        });
        let kind = run.kind.map(|it| format!(" ({})", it.as_str()));
        (run.id, name + &kind.unwrap_or_default())
    });
    describe(&page.board, campaign, &runs.collect::<Vec<_>>())
}

pub(crate) async fn what_to_fetch(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let campaign: CampaignId = arguments.id("campaign")?;
    let found = service.to_fetch(context, campaign).await?;
    Ok(json!({ "rows": found.rows }))
}

pub(crate) async fn get_board(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let id: CampaignId = arguments.id("campaign")?;
    let full = arguments.full()?;
    let campaign = service.campaign(context, id).await?;
    let page = service.read_board(context, id).await?;
    let board = &page.board;
    let problems = board.problems().values().map(|problem| {
        json!({
            "id": problem.id,
            "name": problem.name.text,
            "visibility": level(&problem.visibility),
        })
    });
    let waiting = board.proposals().values();
    let waiting = waiting.filter(|it| it.status == ProposalStatus::Pending);
    let mut cards: Vec<&Node> = board.nodes().values().collect();
    if !full {
        // What is cut is at the end.
        cards.sort_by_key(|node| match &node.content.kind {
            NodeKind::Evidence { .. } => 1,
            NodeKind::Note => 2,
            _ => 0,
        });
    }
    let mut answer = json!({
        "campaign": { "id": id, "name": campaign.name },
        "in_short": in_short(&page, &campaign.name),
        "role": page.project.role,
        "position": board.seq(),
        "problems": problems.collect::<Vec<_>>(),
        "cards": cards.into_iter().map(short).collect::<Vec<_>>(),
        "waiting_suggestions": waiting.count(),
    });
    if !full {
        shorten(&mut answer, &["cards", "problems"]);
    }
    Ok(answer)
}

fn link(board: &Board, link: &Link, card: NodeId) -> Value {
    let (direction, other) = if link.from == card {
        ("from_this_card", link.to)
    } else {
        ("to_this_card", link.from)
    };
    json!({
        "id": link.id,
        "kind": link.content.kind,
        "rationale": link.content.rationale,
        "direction": direction,
        "visibility": level(&link.visibility),
        "checked": link.verified.is_some(),
        "card": board.nodes().get(&other).map(short),
    })
}

pub(crate) async fn get_node(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let campaign: CampaignId = arguments.id("campaign")?;
    let card: NodeId = arguments.id("card")?;
    let page = service.read_board(context, campaign).await?;
    let board = &page.board;
    let node = board.nodes().get(&card).ok_or(ServiceError::NotFound)?;
    let links: BTreeMap<LinkId, &Link> = board
        .links()
        .iter()
        .filter(|(_, link)| link.from == card || link.to == card)
        .map(|(id, link)| (*id, link))
        .collect();
    let is_about = |proposal: &&Proposal| {
        let mut subjects = proposal.subjects().into_iter();
        subjects.any(|subject| match subject {
            Subject::Node(id) => id == card,
            Subject::Link(id) => links.contains_key(&id),
            Subject::Problem(_) | Subject::Paragraph(_) | Subject::Proposal(_) => false,
        })
    };
    let suggestions = board.proposals().values().filter(is_about);
    // A client isn't told that there is a discussion.
    let discussion = if page.project.role == Role::View {
        None
    } else {
        let said = service.messages(context, campaign, card).await?;
        let said = said
            .into_iter()
            .map(|it| json!({ "by": it.actor, "at": it.at, "text": it.body }));
        Some(said.collect::<Vec<_>>())
    };
    let runs: BTreeSet<_> = board.runs();
    let runs = page.runs.iter().filter(|run| runs.contains(&run.id));
    let mut answer = json!({
        "position": board.seq(),
        "card": short(node),
        "content": node.content,
        "added_by": node.added.by,
        "suggested_by": node.suggested_by,
        "links": links.values().map(|it| link(board, it, card)).collect::<Vec<_>>(),
        "suggestions": suggestions.map(|it| suggestion(board, it)).collect::<Vec<_>>(),
        "history": service.card_history(context, campaign, card).await?,
        "people": page.people,
        "runs": runs.map(|run| json!({ "id": run.id, "name": run.name, "kind": run.kind }))
            .collect::<Vec<_>>(),
    });
    if let Some(discussion) = discussion {
        answer["discussion"] = json!(discussion);
    }
    Ok(answer)
}

pub(crate) async fn list_proposals(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let campaign: CampaignId = arguments.id("campaign")?;
    let page = service.read_board(context, campaign).await?;
    let board = &page.board;
    let of = |status: ProposalStatus| {
        let all = board.proposals().values();
        let found = all.filter(|it| it.status == status);
        found.map(|it| suggestion(board, it)).collect::<Vec<_>>()
    };
    Ok(json!({
        "position": board.seq(),
        "waiting": of(ProposalStatus::Pending),
        "denied": of(ProposalStatus::Denied),
    }))
}
