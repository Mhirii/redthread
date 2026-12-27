use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
use jiff::SignedDuration;
use redthread_service::{ACCESS_LIFETIME, REFRESH_LIFETIME, Tokens};

use crate::PublicUrl;

const ACCESS: &str = "redthread_access";
const REFRESH: &str = "redthread_refresh";
/// Each cookie is only sent where it is needed.
const ACCESS_PATH: &str = "/api";
const REFRESH_PATH: &str = "/api/auth/refresh";

fn cookie(
    name: &'static str,
    path: &'static str,
    value: String,
    lifetime: SignedDuration,
    url: &PublicUrl,
) -> Cookie<'static> {
    let mut cookie = Cookie::new(name, value);
    cookie.set_path(path);
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Strict);
    // WebKit drops `Secure` cookies on plain HTTP, even on localhost.
    cookie.set_secure(url.is_https());
    // Starts from zero, only to avoid naming the `time` crate that `cookie` uses.
    let mut max_age = cookie.max_age().unwrap_or_default();
    max_age += lifetime.unsigned_abs();
    cookie.set_max_age(max_age);
    cookie
}

pub(crate) fn store(jar: CookieJar, tokens: Tokens, url: &PublicUrl) -> CookieJar {
    let jar = jar.add(cookie(
        ACCESS,
        ACCESS_PATH,
        tokens.access,
        ACCESS_LIFETIME,
        url,
    ));
    match tokens.refresh {
        Some(token) => jar.add(cookie(REFRESH, REFRESH_PATH, token, REFRESH_LIFETIME, url)),
        None => jar,
    }
}

/// Tells the browser to forget both cookies.
pub(crate) fn clear(jar: CookieJar, url: &PublicUrl) -> CookieJar {
    jar.add(cookie(
        ACCESS,
        ACCESS_PATH,
        String::new(),
        SignedDuration::ZERO,
        url,
    ))
    .add(cookie(
        REFRESH,
        REFRESH_PATH,
        String::new(),
        SignedDuration::ZERO,
        url,
    ))
}

pub(crate) fn access_token(jar: &CookieJar) -> Option<&str> {
    jar.get(ACCESS).map(Cookie::value)
}

pub(crate) fn refresh_token(jar: &CookieJar) -> Option<&str> {
    jar.get(REFRESH).map(Cookie::value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_are_secure_when_the_public_address_is_https() {
        for (address, secure) in [
            ("https://red.example.com", true),
            ("http://red.localhost", false),
        ] {
            let url = PublicUrl::parse(address, false).unwrap();
            let tokens = Tokens {
                access: "a".to_owned(),
                refresh: Some("r".to_owned()),
            };
            let jar = store(CookieJar::new(), tokens, &url);
            for name in [ACCESS, REFRESH] {
                assert_eq!(jar.get(name).unwrap().secure(), Some(secure));
            }
        }
    }
}
