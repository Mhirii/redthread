//! What a person says about the script of a run, where the app only guessed or found nothing.

use axum::Extension;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use redthread_core::{DependencyId, ElementId, RunId};
use redthread_service::AuthContext;
use serde::Deserialize;
use ts_rs::TS;

use crate::AppState;
use crate::handlers::{Body, Result, id, read};

/// Which element the rows with a label come from.
#[derive(Deserialize, TS)]
pub(crate) struct ChooseLabel {
    /// As it is listed in the script results.
    label: String,
    /// Null takes it back.
    #[ts(type = "string | null")]
    #[serde(deserialize_with = "Option::deserialize")]
    element: Option<ElementId>,
}

#[derive(Deserialize, TS)]
pub(crate) struct AnswerDependency {
    #[ts(type = "string")]
    dependency: DependencyId,
    /// Whether it is real. Null takes the answer back.
    #[serde(deserialize_with = "Option::deserialize")]
    holds: Option<bool>,
}

pub(crate) async fn choose_label(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
    body: Body<ChooseLabel>,
) -> Result<StatusCode> {
    let run: RunId = id(&run)?;
    let body = read(body)?;
    state
        .service
        .choose_label(&context, run, &body.label, body.element)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn answer_dependency(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
    body: Body<AnswerDependency>,
) -> Result<StatusCode> {
    let run: RunId = id(&run)?;
    let body = read(body)?;
    state
        .service
        .answer_dependency(&context, run, body.dependency, body.holds)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
