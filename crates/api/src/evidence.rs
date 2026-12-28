//! What a piece of evidence shows.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use redthread_core::{CampaignId, NodeId};
use redthread_service::{AuthContext, Evidence};

use crate::AppState;
use crate::handlers::{Result, id};

/// The front end's `Reading`, in `web/src/api/evidence.ts`.
pub(crate) async fn reading(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path((campaign, card)): Path<(String, String)>,
) -> Result<Json<Evidence>> {
    let (campaign, card): (CampaignId, NodeId) = (id(&campaign)?, id(&card)?);
    let read = state.service.read_evidence(&context, campaign, card);
    Ok(Json(read.await?))
}
