//! The tokens of AI agents. The list is that of the sessions.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use redthread_core::TokenId;
use redthread_service::AuthContext;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::handlers::{Body, Result, id, read};

#[derive(Deserialize, TS)]
pub(crate) struct NewToken {
    name: String,
    /// Whether it sees only what a client sees.
    public_only: bool,
}

#[derive(Serialize, TS)]
pub(crate) struct CreatedToken {
    #[ts(type = "string")]
    id: TokenId,
    /// Never sent again.
    token: String,
}

pub(crate) async fn create(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    body: Body<NewToken>,
) -> Result<(StatusCode, Json<CreatedToken>)> {
    let body = read(body)?;
    let created = state
        .service
        .create_token(&context, &body.name, body.public_only)
        .await?;
    let created = CreatedToken {
        id: created.id,
        token: created.secret,
    };
    Ok((StatusCode::CREATED, Json(created)))
}

#[derive(Deserialize, TS)]
pub(crate) struct TokenSettings {
    /// Whether it may accept suggestions.
    approve: bool,
}

pub(crate) async fn let_approve(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(token): Path<String>,
    body: Body<TokenSettings>,
) -> Result<StatusCode> {
    let token = id(&token)?;
    let body = read(body)?;
    state
        .service
        .let_token_approve(&context, token, body.approve)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn revoke(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(token): Path<String>,
) -> Result<StatusCode> {
    let token = id(&token)?;
    state.service.revoke_token(&context, token).await?;
    Ok(StatusCode::NO_CONTENT)
}
