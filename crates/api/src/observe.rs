//! One span, one log line and one measurement per request. Never the URL, only the route.

use std::time::Instant;

use axum::extract::{MatchedPath, Request};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use opentelemetry::trace::TraceContextExt;
use opentelemetry::{KeyValue, global};
use tracing::Instrument;
use tracing::field::Empty;
use tracing_opentelemetry::OpenTelemetrySpanExt;

pub(crate) async fn request(request: Request, next: Next) -> Response {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unknown", MatchedPath::as_str)
        .to_owned();
    let method = known(request.method());
    let span = tracing::info_span!(
        "request",
        otel.name = format!("{method} {route}"),
        otel.kind = "server",
        otel.status_code = Empty,
        http.request.method = method,
        http.route = route,
        http.response.status_code = Empty,
        trace_id = Empty,
    );
    let trace = span.context().span().span_context().trace_id();
    span.record("trace_id", trace.to_string());

    let started = Instant::now();
    let inner = span.clone();
    async move {
        let response = next.run(request).await;
        let status = response.status();
        inner.record("http.response.status_code", status.as_u16());
        if status.is_server_error() {
            inner.record("otel.status_code", "ERROR");
        }
        let seconds = started.elapsed().as_secs_f64();
        global::meter("redthread")
            .f64_histogram("http.server.request.duration")
            .with_unit("s")
            .build()
            .record(
                seconds,
                &[
                    KeyValue::new("http.request.method", method),
                    KeyValue::new("http.route", route.clone()),
                    KeyValue::new("http.response.status_code", i64::from(status.as_u16())),
                ],
            );
        if route == "/healthz" || route == "/readyz" {
            tracing::debug!(seconds, "request done");
        } else {
            tracing::info!(seconds, "request done");
        }
        response
    }
    .instrument(span)
    .await
}

/// A client can send any word as a method, and each would become a new series.
fn known(method: &Method) -> &'static str {
    match method.as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "PATCH" => "PATCH",
        "DELETE" => "DELETE",
        "OPTIONS" => "OPTIONS",
        _ => "other",
    }
}
