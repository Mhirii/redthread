//! The front end's own files, served from inside the binary. See "Front end delivery" in
//! docs/architecture.md. They hold no data, so anyone may have them.

use std::borrow::Cow;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderName, Method, Uri, header};
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;
use crate::{AppState, WebSettings};

/// Finds a file of the built front end by its path, such as `index.html`.
pub type FrontEnd = fn(&str) -> Option<Cow<'static, [u8]>>;

/// Empty when the front end wasn't built, so that Rust builds and tests work without it. A debug
/// build reads the files when asked, a release build holds them.
#[derive(rust_embed::Embed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Built;

pub fn built_front_end(path: &str) -> Option<Cow<'static, [u8]>> {
    Built::get(path).map(|file| file.data)
}

/// Nothing inline, nothing from elsewhere, and no page may frame ours. Forms are sent by script,
/// so the browser never has to send one itself. The board's physics is WASM, which has a permission
/// of its own. It doesn't allow `eval`. A pasted screenshot is a `blob:` until it is uploaded.
const POLICY: &str = "default-src 'self'; img-src 'self' blob:; \
                      script-src 'self' 'wasm-unsafe-eval'; \
                      base-uri 'none'; form-action 'none'; \
                      frame-ancestors 'none'; object-src 'none'";
/// An asset's name holds a hash of its content, so it never changes.
const FOREVER: &str = "public, max-age=31536000, immutable";
/// `index.html` names the assets of one version, and a missing file may exist after an update.
const NEVER: &str = "no-store";
/// Made at build time, by web/scripts/compress.mjs. Best first.
const ENCODINGS: [(&str, &str); 2] = [("br", "br"), ("gzip", "gz")];

pub(crate) async fn index(State(state): State<AppState>, headers: HeaderMap) -> Response {
    page(&state.web, &headers)
}

pub(crate) async fn asset(
    State(state): State<AppState>,
    Path(path): Path<String>,
    headers: HeaderMap,
) -> Response {
    // A compressed copy is only an encoding of its file, and `..` could leave the folder.
    let hidden = ENCODINGS
        .iter()
        .any(|(_, extension)| path.ends_with(&format!(".{extension}")))
        || path.split('/').any(|part| part == "..");
    let name = format!("assets/{path}");
    match file(state.web.front_end, &name, FOREVER, &headers) {
        Some(found) if !hidden => found,
        _ => missing(),
    }
}

/// Every other path is a page of the front end, which knows its own routes. The API, MCP and
/// assets paths answer a real 404 instead.
pub(crate) async fn other_path(
    State(state): State<AppState>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let reserved = ["/api", "/mcp", "/assets"].iter().any(|prefix| {
        uri.path()
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    });
    if reserved || (method != Method::GET && method != Method::HEAD) {
        return missing();
    }
    page(&state.web, &headers)
}

fn page(web: &WebSettings, headers: &HeaderMap) -> Response {
    let name = "index.html";
    let replaced = (web.front_end)(name).and_then(|page| web.text.put_into(&page));
    match replaced {
        // The compressed copies don't have the operator's lines.
        Some(page) => {
            let kind = [(header::CONTENT_TYPE, content_type(name))];
            (safe(NEVER), kind, page).into_response()
        }
        None => file(web.front_end, name, NEVER, headers).unwrap_or_else(missing),
    }
}

fn missing() -> Response {
    (safe(NEVER), ApiError::UnknownPath).into_response()
}

fn safe(cache: &'static str) -> [(HeaderName, &'static str); 3] {
    [
        (header::CACHE_CONTROL, cache),
        (header::CONTENT_SECURITY_POLICY, POLICY),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ]
}

fn file(
    front_end: FrontEnd,
    name: &str,
    cache: &'static str,
    headers: &HeaderMap,
) -> Option<Response> {
    let original = front_end(name)?;
    let compressed = ENCODINGS
        .iter()
        .filter(|(encoding, _)| accepts(headers, encoding))
        .find_map(|(encoding, extension)| {
            Some((*encoding, front_end(&format!("{name}.{extension}"))?))
        });
    let (encoding, body) = match compressed {
        Some((encoding, body)) => (Some(encoding), body),
        None => (None, original),
    };
    let mut response = (
        safe(cache),
        [
            (header::CONTENT_TYPE, content_type(name)),
            (header::VARY, "Accept-Encoding"),
        ],
        body,
    )
        .into_response();
    if let Some(encoding) = encoding {
        response.headers_mut().insert(
            header::CONTENT_ENCODING,
            header::HeaderValue::from_static(encoding),
        );
    }
    Some(response)
}

/// Whether `Accept-Encoding` lists this one, without refusing it with `q=0`.
fn accepts(headers: &HeaderMap, encoding: &str) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|entry| {
            let mut parts = entry.split(';').map(str::trim);
            let named = parts
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case(encoding));
            let refused = parts
                .filter_map(|part| part.split_once('='))
                .filter(|(name, _)| name.eq_ignore_ascii_case("q"))
                .any(|(_, quality)| quality.parse::<f32>().is_ok_and(|quality| quality <= 0.0));
            named && !refused
        })
}

/// With `nosniff`, a browser only runs or applies a file that is named as what it is.
fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}
