//! Edges between the phases of a run that a person moves.

use axum::Extension;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use redthread_core::{MovedEdges, RunId};
use redthread_service::AuthContext;

use crate::AppState;
use crate::handlers::{Body, Result, id, read};

pub(crate) async fn move_phases(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
    body: Body<MovedEdges>,
) -> Result<StatusCode> {
    let run: RunId = id(&run)?;
    let body = read(body)?;
    state.service.move_phases(&context, run, &body).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn reset_phases(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
) -> Result<StatusCode> {
    let run: RunId = id(&run)?;
    state.service.reset_phases(&context, run).await?;
    Ok(StatusCode::NO_CONTENT)
}
