//! Where AI agents call the tools of the `mcp` crate.

use axum::Extension;
use axum::extract::{Request, State};
use axum::response::Response;
use redthread_service::AuthContext;

use crate::AppState;

pub(crate) async fn call(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    request: Request,
) -> Response {
    state.mcp.answer(request, context).await
}
