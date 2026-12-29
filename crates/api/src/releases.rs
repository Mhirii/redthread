//! How the same test of a project went from one run to the next.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use redthread_core::{ProjectId, Releases};
use redthread_service::AuthContext;

use crate::AppState;
use crate::handlers::{Result, id};

pub(crate) async fn releases(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
) -> Result<Json<Releases>> {
    let project: ProjectId = id(&project)?;
    Ok(Json(state.service.releases(&context, project).await?))
}
