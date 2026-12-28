use std::net::SocketAddr;

use axum::extract::rejection::JsonRejection;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::{Extension, Json};
use axum_extra::extract::CookieJar;
use jiff::Timestamp;
use redthread_core::{Role, Theme, UserId, WorkspaceId};
use redthread_service::{AuthContext, Health, Login, ServiceError};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ApiError;
use crate::origin::client_address;
use crate::{AppState, cookies};

pub(crate) type Result<T> = std::result::Result<T, ApiError>;
pub(crate) type Body<T> = std::result::Result<Json<T>, JsonRejection>;

pub(crate) fn read<T>(body: Body<T>) -> Result<T> {
    // The reason can quote the body, so it is dropped.
    body.map(|Json(body)| body)
        .map_err(|_| ApiError::BadRequest)
}

/// An ID that isn't one gets the same answer as an unknown one.
pub(crate) fn id<T: std::str::FromStr>(text: &str) -> Result<T> {
    text.parse()
        .map_err(|_| ApiError::Service(ServiceError::NotFound))
}

pub(crate) async fn alive() -> StatusCode {
    StatusCode::OK
}

pub(crate) async fn ready<S>(State(health): State<Health>) -> StatusCode
where
    Health: axum::extract::FromRef<S>,
{
    if health.is_ready().await {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

#[derive(Deserialize, TS)]
pub(crate) struct LoginRequest {
    email: String,
    password: String,
}

pub(crate) async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    jar: CookieJar,
    body: Body<LoginRequest>,
) -> Result<(StatusCode, CookieJar)> {
    let body = read(body)?;
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let tokens = state
        .service
        .login(Login {
            email: &body.email,
            password: &body.password,
            address: client_address(peer, &headers, &state.web.trusted_proxies),
            user_agent,
        })
        .await?;
    let jar = cookies::store(jar, tokens, &state.web.public_url);
    Ok((StatusCode::NO_CONTENT, jar))
}

pub(crate) async fn refresh(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(StatusCode, CookieJar)> {
    let token = cookies::refresh_token(&jar).ok_or(ServiceError::NotLoggedIn)?;
    let tokens = state.service.refresh(token).await?;
    let jar = cookies::store(jar, tokens, &state.web.public_url);
    Ok((StatusCode::NO_CONTENT, jar))
}

pub(crate) async fn log_out(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    jar: CookieJar,
) -> Result<(StatusCode, CookieJar)> {
    state.service.log_out(&context).await?;
    let jar = cookies::clear(jar, &state.web.public_url);
    Ok((StatusCode::NO_CONTENT, jar))
}

#[derive(Serialize, TS)]
pub(crate) struct Me {
    #[ts(type = "string")]
    id: UserId,
    email: String,
    #[ts(type = r#""casebook" | "clean" | "detective""#)]
    theme: Theme,
}

pub(crate) async fn me(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
) -> Result<Json<Me>> {
    let (email, theme) = state.service.me(&context).await?;
    Ok(Json(Me {
        id: context.user(),
        email,
        theme,
    }))
}

#[derive(Deserialize, TS)]
pub(crate) struct ChooseTheme {
    #[ts(type = r#""casebook" | "clean" | "detective""#)]
    theme: Theme,
}

pub(crate) async fn choose_theme(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    body: Body<ChooseTheme>,
) -> Result<StatusCode> {
    let body = read(body)?;
    state.service.choose_theme(&context, body.theme).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, TS)]
pub(crate) struct ChangePassword {
    current: String,
    new: String,
}

pub(crate) async fn change_password(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    body: Body<ChangePassword>,
) -> Result<StatusCode> {
    let body = read(body)?;
    state
        .service
        .change_password(&context, &body.current, &body.new)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// What a session belongs to.
#[derive(Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SessionKind {
    Browser,
    /// The token of an AI agent.
    Token,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SessionState {
    Active,
    Expired,
    Revoked,
}

#[derive(Serialize, TS)]
pub(crate) struct Session {
    id: String,
    /// The browser, or the name of the token.
    label: String,
    kind: SessionKind,
    state: SessionState,
    current: bool,
    #[ts(type = "string")]
    created_at: Timestamp,
    /// Null for a token that was never used.
    #[ts(type = "string | null")]
    last_used_at: Option<Timestamp>,
    /// Whether this token may accept suggestions. False for a browser.
    approve: bool,
    /// Whether this token sees only what a client sees. False for a browser.
    public_only: bool,
}

pub(crate) async fn sessions(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
) -> Result<Json<Vec<Session>>> {
    let sessions = state.service.sessions(&context).await?;
    let tokens = state.service.tokens(&context).await?;
    let sessions = sessions.into_iter().map(|session| Session {
        id: session.id.to_string(),
        label: session.label,
        kind: SessionKind::Browser,
        state: if session.revoked_at.is_some() {
            SessionState::Revoked
        } else if session.expired {
            SessionState::Expired
        } else {
            SessionState::Active
        },
        current: session.current,
        created_at: session.created_at,
        last_used_at: Some(session.last_used_at),
        approve: false,
        public_only: false,
    });
    let tokens = tokens.into_iter().map(|token| Session {
        id: token.id.to_string(),
        label: token.name,
        kind: SessionKind::Token,
        state: if token.revoked_at.is_some() {
            SessionState::Revoked
        } else {
            SessionState::Active
        },
        current: false,
        created_at: token.created_at,
        last_used_at: token.last_used_at,
        approve: token.approve,
        public_only: token.public_only,
    });
    Ok(Json(sessions.chain(tokens).collect()))
}

pub(crate) async fn revoke_session(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(session): Path<String>,
) -> Result<StatusCode> {
    let session = id(&session)?;
    state.service.revoke_session(&context, session).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn revoke_other_sessions(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
) -> Result<StatusCode> {
    state.service.revoke_other_sessions(&context).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, TS)]
pub(crate) struct Workspace {
    #[ts(type = "string")]
    id: WorkspaceId,
    name: String,
    // `core` can't depend on ts-rs, so its values are written out here.
    #[ts(type = r#""view" | "edit" | "admin""#)]
    role: Role,
}

impl From<redthread_service::Workspace> for Workspace {
    fn from(found: redthread_service::Workspace) -> Self {
        Self {
            id: found.id,
            name: found.name,
            role: found.role,
        }
    }
}

pub(crate) async fn workspaces(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
) -> Result<Json<Vec<Workspace>>> {
    let found = state.service.workspaces(&context).await?;
    Ok(Json(found.into_iter().map(Workspace::from).collect()))
}

pub(crate) async fn workspace(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(workspace): Path<String>,
) -> Result<Json<Workspace>> {
    let workspace = id(&workspace)?;
    let found = state.service.workspace(&context, workspace).await?;
    Ok(Json(found.into()))
}
