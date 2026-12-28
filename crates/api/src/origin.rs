//! Our own address, and who may send requests that change something.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{Request, State};
use axum::http::uri::Scheme;
use axum::http::{HeaderMap, Method, Uri, header};
use axum::middleware::Next;
use axum::response::Response;

use crate::AppState;
use crate::error::ApiError;

/// Where people reach Redthread, such as `https://redthread.example.com`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicUrl {
    origin: String,
    https: bool,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum BadPublicUrl {
    #[error("it must look like https://redthread.example.com, with no path")]
    NotAnAddress,
    #[error("plain HTTP only works on localhost, unless ALLOW_HTTP is set to true")]
    PlainHttp,
}

impl PublicUrl {
    pub fn parse(text: &str, allow_http: bool) -> Result<Self, BadPublicUrl> {
        let uri: Uri = text.parse().map_err(|_| BadPublicUrl::NotAnAddress)?;
        let (Some(scheme), Some(authority)) = (uri.scheme(), uri.authority()) else {
            return Err(BadPublicUrl::NotAnAddress);
        };
        let https = *scheme == Scheme::HTTPS;
        if (!https && *scheme != Scheme::HTTP)
            || uri.path() != "/"
            || uri.query().is_some()
            || authority.as_str().contains('@')
        {
            return Err(BadPublicUrl::NotAnAddress);
        }
        let host = authority.host().to_lowercase();
        let local = host == "localhost" || host.ends_with(".localhost");
        if !https && !local && !allow_http {
            return Err(BadPublicUrl::PlainHttp);
        }
        // Browsers leave the default port out of the Origin header.
        let default_port = if https { 443 } else { 80 };
        let origin = match authority.port_u16() {
            Some(port) if port != default_port => format!("{scheme}://{host}:{port}"),
            _ => format!("{scheme}://{host}"),
        };
        Ok(Self { origin, https })
    }

    /// The host with its port, unless that is the usual one.
    pub(crate) fn host(&self) -> &str {
        let (_, host) = self.origin.split_once("://").unwrap_or_default();
        host
    }

    pub(crate) fn is_https(&self) -> bool {
        self.https
    }
}

/// Refuses a request that changes something unless it comes from our own pages. Browsers send
/// `Origin` with every such request, so one without it is refused too. A request with a token isn't
/// asked: no other site has it, and its cookies never count.
pub(crate) async fn check(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let reads = [Method::GET, Method::HEAD, Method::OPTIONS].contains(request.method());
    let has_token = request.headers().contains_key(header::AUTHORIZATION);
    let origin = request.headers().get(header::ORIGIN);
    if !reads
        && !has_token
        && origin.is_none_or(|origin| origin != state.web.public_url.origin.as_str())
    {
        return Err(ApiError::OtherSite);
    }
    Ok(next.run(request).await)
}

/// The address a request really comes from. `X-Forwarded-For` counts only when a trusted proxy
/// sent it, and is read from the end, since a client can write whatever it wants at the start.
pub(crate) fn client_address(peer: SocketAddr, headers: &HeaderMap, trusted: &[IpAddr]) -> IpAddr {
    let mut address = peer.ip().to_canonical();
    let forwarded: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .collect();
    for hop in forwarded.into_iter().rev() {
        if !trusted.contains(&address) {
            break;
        }
        let Ok(previous) = hop.trim().parse::<IpAddr>() else {
            break;
        };
        address = previous.to_canonical();
    }
    address
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(text: &str) -> Result<String, BadPublicUrl> {
        PublicUrl::parse(text, false).map(|url| url.origin)
    }

    #[test]
    fn a_public_address_becomes_an_origin() {
        for (text, expected) in [
            ("https://Red.example.com", "https://red.example.com"),
            ("https://red.example.com:443/", "https://red.example.com"),
            (
                "https://red.example.com:8443",
                "https://red.example.com:8443",
            ),
            ("http://login.localhost:8888", "http://login.localhost:8888"),
        ] {
            assert_eq!(origin(text).unwrap(), expected);
        }
        for text in ["red.example.com", "ftp://a.b", "https://a.b/path", "/", ""] {
            assert_eq!(origin(text), Err(BadPublicUrl::NotAnAddress), "{text}");
        }
    }

    #[test]
    fn plain_http_needs_localhost_or_the_setting() {
        assert_eq!(
            origin("http://red.example.com"),
            Err(BadPublicUrl::PlainHttp)
        );
        assert_eq!(
            origin("http://localhost.example.com"),
            Err(BadPublicUrl::PlainHttp)
        );
        assert!(PublicUrl::parse("http://red.example.com", true).is_ok());
    }

    #[test]
    fn only_a_trusted_proxy_names_the_client() {
        let proxy: IpAddr = [10, 0, 0, 1].into();
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "6.6.6.6, 1.2.3.4".parse().unwrap());
        let from = |peer: [u8; 4], trusted: &[IpAddr]| {
            client_address((peer, 99).into(), &headers, trusted).to_string()
        };
        assert_eq!(from([10, 0, 0, 1], &[proxy]), "1.2.3.4");
        assert_eq!(from([10, 0, 0, 1], &[]), "10.0.0.1");
        assert_eq!(from([9, 9, 9, 9], &[proxy]), "9.9.9.9");
    }
}
