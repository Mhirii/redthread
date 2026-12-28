//! The tool that brings new results to the board, and what an AI gets to know about them.

use redthread_core::{BatchId, CampaignId, IncidentWords, RequestId, RequestKind};
use redthread_service::{AuthContext, Request, Service, ServiceError, UnfinishedRun};
use rmcp::model::JsonObject;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::setup::schema;
use crate::tools::{Arguments, Expects, Failure, Named, Result, What};

pub(crate) const TOOLS: &[Named] = &[Named {
    name: "reconcile",
    what: What::Reconcile,
    description: "Brings new results to the board of a campaign, once files were added or analyzed \
                  again. New incidents get a card, and cards get their new numbers. It suggests \
                  which cards show the same problem as in an earlier run, and which can go because \
                  their incident is gone. facts says what changed: run is a new result, gone a \
                  card that is inside its limit in a newer run, again a problem that came back, \
                  and new a problem that no earlier run had. The rest is for you: claim the \
                  request in the answer. Without new results, nothing happens.",
    arguments: Expects::Schema(reconcile_schema),
}];

fn reconcile_schema() -> JsonObject {
    let campaign = json!({
        "type": "string", "format": "uuid",
        "description": "The ID of a campaign, from list_projects.",
    });
    schema(json!({ "campaign": campaign }), &["campaign"])
}

pub(crate) async fn reconcile(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
    words: &IncidentWords,
) -> Result<Value> {
    let campaign: CampaignId = arguments.id("campaign")?;
    let batch = BatchId(Uuid::new_v4().as_u128());
    let done = service.reconcile(context, campaign, batch, words).await;
    let done = done.map_err(|error| match error {
        ServiceError::StillWorking(runs) => Failure::Refused(still_working(&runs)),
        error => error.into(),
    })?;
    let hint = if done.is_new {
        "Take the request with claim_request, and suggest what follows from the facts."
    } else {
        "The board has every result already. Nothing was changed."
    };
    Ok(json!({
        "new": done.is_new,
        "facts": done.facts,
        "suggestions": done.proposals,
        "request": done.request,
        "hint": hint,
    }))
}

fn still_working(runs: &[UnfinishedRun]) -> String {
    let named = runs.iter().map(|it| {
        if it.files.is_empty() {
            format!("run {}", it.run)
        } else {
            format!("run {} ({})", it.run, it.files.join(", "))
        }
    });
    let named: Vec<_> = named.collect();
    let of = if named.is_empty() {
        String::new()
    } else {
        format!(": {}", named.join("; "))
    };
    format!(
        "Files of this campaign are still being read or analyzed{of}. Try again once they are done."
    )
}

/// Adds what the results behind a request showed. Only for one that is about the whole board.
pub(crate) async fn explain(
    service: &Service,
    context: &AuthContext,
    found: &Request,
    answer: &mut Value,
) -> Result<()> {
    if found.request.kind != RequestKind::Reconcile {
        return Ok(());
    }
    let request: RequestId = found.request.id;
    let changed = service.what_changed(context, request).await?;
    answer["facts"] = json!(changed.facts);
    answer["out_of_date"] = json!(changed.out_of_date);
    answer["hint"] = json!(
        "Go through the board with get_board, and through the runs in facts. out_of_date are \
         suggestions of yours that don't fit the board any more: suggest them again if they still \
         hold. Suggest what the new results mean: what worked, which ideas are stronger or weaker, \
         what is connected, which cards are one problem, and which times are missing. Merging is \
         one suggestion that edits a card, brings the links along and removes the other card. Send \
         claim with every call that takes it."
    );
    Ok(())
}
