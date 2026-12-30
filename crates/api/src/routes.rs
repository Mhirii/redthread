//! The only list of routes. It builds the router, and the tests walk through it.

use axum::extract::{DefaultBodyLimit, FromRef, Request, State};
use axum::http::{HeaderMap, Method, header};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{MethodRouter, any, delete, get, post, put};
use axum_extra::extract::CookieJar;
use redthread_service::{Health, ServiceError};

use crate::error::ApiError;
use crate::{
    AppState, banishing, board, campaigns, cookies, corrections, evidence, files, frontend,
    handlers, mcp, phases, releases, reports, requests, search, to_fetch, tokens,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// Anyone. Adding one needs approval, see docs/plans/02-login.md.
    Public,
    LoggedIn,
    /// AI agents only, each with the token of a person.
    Token,
}

pub(crate) struct Route<S> {
    pub method: Method,
    pub path: &'static str,
    pub access: Access,
    /// Whether an AI agent may call it with its token. Everything else refuses one.
    pub takes_tokens: bool,
    pub handler: MethodRouter<S>,
}

fn public<S>(method: Method, path: &'static str, handler: MethodRouter<S>) -> Route<S> {
    Route {
        method,
        path,
        access: Access::Public,
        takes_tokens: false,
        handler,
    }
}

fn closed<S>(method: Method, path: &'static str, handler: MethodRouter<S>) -> Route<S> {
    Route {
        method,
        path,
        access: Access::LoggedIn,
        takes_tokens: false,
        handler,
    }
}

/// Like [`closed`], for people and for the tokens of their AI agents.
fn closed_or_token<S>(method: Method, path: &'static str, handler: MethodRouter<S>) -> Route<S> {
    Route {
        takes_tokens: true,
        ..closed(method, path, handler)
    }
}

pub(crate) fn routes() -> Vec<Route<AppState>> {
    let mut routes = health_routes();
    routes.extend([
        // Every method goes there, and all but POST are refused.
        Route {
            method: Method::POST,
            path: "/mcp",
            access: Access::Token,
            takes_tokens: true,
            handler: any(mcp::call),
        },
        // The front end's own files. Unknown paths get the page too, see `frontend::other_path`.
        public(Method::GET, "/", get(frontend::index)),
        public(Method::GET, "/assets/{*path}", get(frontend::asset)),
        public(Method::POST, "/api/auth/login", post(handlers::login)),
        public(Method::POST, "/api/auth/refresh", post(handlers::refresh)),
        closed(Method::POST, "/api/auth/logout", post(handlers::log_out)),
        closed(Method::GET, "/api/me", get(handlers::me)),
        closed(
            Method::PUT,
            "/api/me/password",
            put(handlers::change_password),
        ),
        closed(Method::PUT, "/api/me/theme", put(handlers::choose_theme)),
        closed(Method::GET, "/api/sessions", get(handlers::sessions)),
        closed(
            Method::POST,
            "/api/sessions/{id}/revoke",
            post(handlers::revoke_session),
        ),
        closed(
            Method::POST,
            "/api/sessions/revoke-others",
            post(handlers::revoke_other_sessions),
        ),
        closed(Method::POST, "/api/tokens", post(tokens::create)),
        closed(Method::PUT, "/api/tokens/{id}", put(tokens::let_approve)),
        closed(
            Method::POST,
            "/api/tokens/{id}/revoke",
            post(tokens::revoke),
        ),
        closed(Method::GET, "/api/workspaces", get(handlers::workspaces)),
        closed(
            Method::GET,
            "/api/workspaces/{id}",
            get(handlers::workspace),
        ),
        closed(
            Method::POST,
            "/api/workspaces/{id}/projects",
            post(campaigns::create_project),
        ),
        closed_or_token(Method::GET, "/api/projects", get(campaigns::projects)),
        closed(Method::GET, "/api/projects/{id}", get(campaigns::project)),
        closed(
            Method::PUT,
            "/api/projects/{id}",
            put(campaigns::rename_project),
        ),
        closed(
            Method::PUT,
            "/api/projects/{id}/banished",
            put(banishing::banish),
        ),
        closed(
            Method::DELETE,
            "/api/projects/{id}/banished",
            delete(banishing::bring_back),
        ),
        closed(Method::GET, "/api/banished", get(banishing::banished)),
        closed(
            Method::GET,
            "/api/projects/{id}/contents",
            get(banishing::contents),
        ),
        closed(
            Method::POST,
            "/api/projects/{id}/obliteration",
            post(banishing::obliterate),
        ),
        closed(
            Method::GET,
            "/api/projects/{id}/obliteration",
            get(banishing::obliteration),
        ),
        closed(
            Method::GET,
            "/api/projects/{id}/releases",
            get(releases::releases),
        ),
        closed(
            Method::GET,
            "/api/projects/{id}/campaigns",
            get(campaigns::campaigns),
        ),
        closed(
            Method::POST,
            "/api/projects/{id}/campaigns",
            post(campaigns::create_campaign),
        ),
        // The words are in the body, so that no log or history of a browser has them.
        closed(
            Method::POST,
            "/api/projects/{id}/search",
            post(search::search),
        ),
        closed(Method::GET, "/api/campaigns/{id}", get(campaigns::campaign)),
        closed(
            Method::PUT,
            "/api/campaigns/{id}",
            put(campaigns::rename_campaign),
        ),
        closed(
            Method::PUT,
            "/api/campaigns/{id}/sla",
            put(campaigns::set_sla),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/sla/read",
            post(campaigns::read_sla),
        ),
        closed(
            Method::GET,
            "/api/campaigns/{id}/runs",
            get(campaigns::runs),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/runs",
            post(campaigns::create_run),
        ),
        closed(
            Method::GET,
            "/api/campaigns/{id}/to-fetch",
            get(to_fetch::to_fetch),
        ),
        closed(Method::GET, "/api/campaigns/{id}/board", get(board::page)),
        closed(
            Method::POST,
            "/api/campaigns/{id}/board/changes",
            post(board::change).layer(DefaultBodyLimit::max(board::CHANGE_LIMIT)),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/board/undo",
            post(board::undo),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/board/redo",
            post(board::redo),
        ),
        closed(
            Method::GET,
            "/api/campaigns/{id}/board/cards/{card}/messages",
            get(board::messages),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/board/cards/{card}/messages",
            post(board::say).layer(DefaultBodyLimit::max(board::CHANGE_LIMIT)),
        ),
        closed(
            Method::GET,
            "/api/campaigns/{id}/board/cards/{card}/history",
            get(board::history),
        ),
        closed(
            Method::GET,
            "/api/campaigns/{id}/board/requests",
            get(requests::work),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/board/requests",
            post(requests::ask).layer(DefaultBodyLimit::max(board::CHANGE_LIMIT)),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/board/requests/{request}/stop",
            post(requests::stop),
        ),
        closed(
            Method::GET,
            "/api/campaigns/{id}/board/cards/{card}/reading",
            get(evidence::reading),
        ),
        closed_or_token(
            Method::GET,
            "/api/campaigns/{id}/report.md",
            get(reports::markdown),
        ),
        closed_or_token(
            Method::GET,
            "/api/campaigns/{id}/report.pptx",
            get(reports::slides),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/report",
            post(reports::write),
        ),
        closed(
            Method::GET,
            "/api/campaigns/{id}/report",
            get(reports::page),
        ),
        closed(
            Method::PUT,
            "/api/campaigns/{id}/report/sentences/{sentence}",
            put(reports::word),
        ),
        closed(
            Method::GET,
            "/api/campaigns/{id}/report/unexplained",
            get(reports::unexplained),
        ),
        closed(
            Method::POST,
            "/api/campaigns/{id}/board/reconcile",
            post(board::reconcile),
        ),
        closed(Method::PUT, "/api/runs/{id}", put(campaigns::describe_run)),
        closed(Method::GET, "/api/runs/{id}", get(files::run)),
        closed(
            Method::POST,
            "/api/runs/{id}/board",
            post(board::add_incidents),
        ),
        closed(
            Method::POST,
            "/api/runs/{id}/files",
            post(files::start_upload),
        ),
        closed_or_token(
            Method::PUT,
            "/api/files/{id}/parts/{number}",
            put(files::send_part),
        ),
        closed_or_token(
            Method::POST,
            "/api/files/{id}/complete",
            post(files::finish_upload),
        ),
        closed(
            Method::GET,
            "/api/files/{id}/download",
            get(files::download),
        ),
        closed(
            Method::PUT,
            "/api/files/{id}/settings",
            put(files::set_read_settings),
        ),
        closed(Method::GET, "/api/runs/{id}/script", get(files::script)),
        closed(Method::GET, "/api/runs/{id}/analysis", get(files::analysis)),
        closed(Method::GET, "/api/runs/{id}/metrics", get(files::metrics)),
        closed(
            Method::PUT,
            "/api/runs/{id}/phases",
            put(phases::move_phases),
        ),
        closed(
            Method::DELETE,
            "/api/runs/{id}/phases",
            delete(phases::reset_phases),
        ),
        closed(
            Method::PUT,
            "/api/runs/{id}/script/labels",
            put(corrections::choose_label),
        ),
        closed(
            Method::PUT,
            "/api/runs/{id}/script/dependencies",
            put(corrections::answer_dependency),
        ),
    ]);
    routes
}

/// All that a worker answers.
pub(crate) fn health_routes<S>() -> Vec<Route<S>>
where
    S: Clone + Send + Sync + 'static,
    Health: FromRef<S>,
{
    vec![
        public(Method::GET, "/healthz", get(handlers::alive)),
        public(Method::GET, "/readyz", get(handlers::ready::<S>)),
    ]
}

/// Method, path and access of every route, for the tests.
pub fn route_list() -> Vec<(Method, &'static str, Access)> {
    routes()
        .into_iter()
        .map(|route| (route.method, route.path, route.access))
        .collect()
}

/// Method and path of every route that takes the token of an AI agent, for the tests.
pub fn token_routes() -> Vec<(Method, &'static str)> {
    let marked = routes().into_iter().filter(|route| route.takes_tokens);
    marked.map(|route| (route.method, route.path)).collect()
}

impl FromRef<AppState> for Health {
    fn from_ref(state: &AppState) -> Self {
        state.health.clone()
    }
}

/// Stands in front of the closed routes and hands the `AuthContext` to its handler.
pub(crate) async fn require_login(
    State(state): State<AppState>,
    jar: CookieJar,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = cookies::access_token(&jar).unwrap_or_default();
    let context = state.service.authenticate(token)?;
    request.extensions_mut().insert(context);
    Ok(next.run(request).await)
}

/// The same for a route that takes tokens. With an `Authorization` header the cookie never counts,
/// also when the token is wrong.
pub(crate) async fn require_login_or_token(
    state: State<AppState>,
    jar: CookieJar,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if !request.headers().contains_key(header::AUTHORIZATION) {
        return require_login(state, jar, request, next).await;
    }
    require_token(state, request, next).await
}

/// Stands in front of what only takes tokens. The cookie never counts. Whoever just looks for a
/// page there finds none.
pub(crate) async fn require_token(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let has_token = request.headers().contains_key(header::AUTHORIZATION);
    if !has_token && request.method() == Method::GET {
        return Err(ApiError::UnknownPath);
    }
    let token = bearer(request.headers()).ok_or(ServiceError::NotLoggedIn)?;
    let context = state.service.authenticate_token(token).await?;
    request.extensions_mut().insert(context);
    Ok(next.run(request).await)
}

/// Stands in front of the routes that are for people only.
pub(crate) async fn refuse_tokens(request: Request, next: Next) -> Result<Response, ApiError> {
    if request.headers().contains_key(header::AUTHORIZATION) {
        return Err(ServiceError::Forbidden.into());
    }
    Ok(next.run(request).await)
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then_some(token.trim())
}
