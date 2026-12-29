//! HTTP and live updates. Calls `service`, never `storage`.

mod banishing;
mod board;
mod campaigns;
mod cookies;
mod corrections;
mod error;
mod evidence;
mod files;
mod frontend;
#[cfg(test)]
mod generated;
mod handlers;
mod mcp;
mod observe;
mod origin;
mod phases;
mod releases;
mod reports;
mod requests;
mod routes;
mod search;
mod text;
mod to_fetch;
mod tokens;

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::http::Method;
use axum::middleware::{from_fn, from_fn_with_state};
use redthread_mcp::Mcp;
use redthread_service::{Health, Service};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};

pub use frontend::{FrontEnd, built_front_end};
pub use origin::{BadPublicUrl, PublicUrl};
pub use routes::{Access, route_list, token_routes};
pub use text::{BadTextFile, ReplacedText};

/// No request to the API is bigger than this. A part of a file and a change of a board have their
/// own limits.
const BODY_LIMIT: usize = 16 * 1024;

#[derive(Clone)]
pub struct WebSettings {
    pub public_url: PublicUrl,
    /// The proxies whose `X-Forwarded-For` header is believed.
    pub trusted_proxies: Arc<[IpAddr]>,
    /// [`built_front_end`], or sample files in tests.
    pub front_end: FrontEnd,
    /// The lines of the front end that the operator replaces.
    pub text: ReplacedText,
}

#[derive(Clone)]
struct AppState {
    service: Service,
    health: Health,
    mcp: Mcp,
    web: WebSettings,
    /// One permit per part of a file in memory. Each server has its own memory.
    parts: Arc<Semaphore>,
    stop: watch::Receiver<bool>,
}

/// Pages that stay open end when `stop` turns true, or the server would wait for them.
pub fn server(
    service: Service,
    health: Health,
    web: WebSettings,
    stop: watch::Receiver<bool>,
) -> Router {
    let state = AppState {
        mcp: Mcp::new(
            service.clone(),
            web.public_url.origin(),
            web.text.incident_words(),
            web.text.report_words().ok(),
        ),
        service,
        health,
        web,
        parts: Arc::new(Semaphore::new(files::PARTS_AT_ONCE)),
        stop,
    };
    let mut router = Router::new();
    for route in routes::routes() {
        let handler = match (route.access, route.takes_tokens) {
            (Access::LoggedIn, true) => route.handler.route_layer(from_fn_with_state(
                state.clone(),
                routes::require_login_or_token,
            )),
            (Access::LoggedIn, false) => route
                .handler
                .route_layer(from_fn_with_state(state.clone(), routes::require_login))
                .route_layer(from_fn(routes::refuse_tokens)),
            // `any` has no method of its own, so a `route_layer` would find nothing to stand before.
            (Access::Token, _) => route
                .handler
                .layer(from_fn_with_state(state.clone(), routes::require_token)),
            // Nothing here depends on who asks, and a proxy in front may have its own login.
            (Access::Public, _) if route.method == Method::GET => route.handler,
            (Access::Public, _) => route.handler.route_layer(from_fn(routes::refuse_tokens)),
        };
        router = router.route(route.path, handler);
    }
    router
        .fallback(frontend::other_path)
        .layer(from_fn_with_state(state.clone(), origin::check))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(from_fn(observe::request))
        .with_state(state)
}

/// A worker serves its health and nothing else.
pub fn worker(health: Health) -> Router {
    let mut router = Router::new();
    for route in routes::health_routes() {
        router = router.route(route.path, route.handler);
    }
    router
        .fallback(error::unknown_path)
        .layer(from_fn(observe::request))
        .with_state(health)
}

/// Serves until `stop` completes, then finishes the requests already received.
pub async fn serve(
    listener: TcpListener,
    router: Router,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service)
        .with_graceful_shutdown(stop)
        .await
}
