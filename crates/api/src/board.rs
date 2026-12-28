//! Changing the board of a campaign.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use redthread_core::{Action, BatchId, CampaignId, Op, ProposalId};
use redthread_service::AuthContext;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::handlers::{Body, Result, id, read};

/// A card may hold 20,000 characters, and one action can add several.
pub(crate) const CHANGE_LIMIT: usize = 256 * 1024;

#[derive(Deserialize, TS)]
pub(crate) struct ChangeBoard {
    /// Made by the browser. Sent again after a lost answer, it is done once.
    #[ts(type = "string")]
    batch: BatchId,
    #[serde(flatten)]
    what: BoardAction,
}

#[derive(Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BoardAction {
    #[ts(type = "Array<import(\"./board/Op\").Op>")]
    Ops(Vec<Op>),
    /// Suggestions.
    #[ts(type = "Array<string>")]
    Accept(Vec<ProposalId>),
}

/// The board's position after a change.
#[derive(Serialize, TS)]
pub(crate) struct Changed {
    #[ts(type = "number")]
    seq: u64,
}

pub(crate) async fn change(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<ChangeBoard>,
) -> Result<Json<Changed>> {
    let campaign: CampaignId = id(&campaign)?;
    let body = read(body)?;
    let action = match body.what {
        BoardAction::Ops(ops) => Action::Do(ops),
        BoardAction::Accept(ids) => Action::Accept(ids),
    };
    let changed = state
        .service
        .change_board(&context, campaign, body.batch, action);
    Ok(Json(Changed {
        seq: changed.await?,
    }))
}
