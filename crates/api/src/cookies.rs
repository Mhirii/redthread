use axum_extra::extract::CookieJar;
use axum_extra::extract::cookie::{Cookie, SameSite};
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
    seconds: i64,
    url: &PublicUrl,
) -> Cookie<'static> {
    let mut cookie = Cookie::new(name, value);
    cookie.set_path(path);
    cookie.set_http_only(true);
    cookie.set_same_site(SameSite::Strict);
    // WebKit drops `Secure` cookies on plain HTTP, even on localhost.
    cookie.set_secure(url.is_https());
    // Starts from zero, only to avoid naming the `time` crate that `cookie` uses.
    let mut lifetime = cookie.max_age().unwrap_or_default();
    lifetime += std::time::Duration::from_secs(seconds.unsigned_abs());
    cookie.set_max_age(lifetime);
    cookie
}

pub(crate) fn store(jar: CookieJar, tokens: Tokens, url: &PublicUrl) -> CookieJar {
    let jar = jar.add(cookie(
        ACCESS,
        ACCESS_PATH,
        tokens.access,
        ACCESS_LIFETIME.as_secs(),
        url,
    ));
    match tokens.refresh {
        Some(token) => jar.add(cookie(
            REFRESH,
            REFRESH_PATH,
            token,
            REFRESH_LIFETIME.as_secs(),
            url,
        )),
        None => jar,
    }
}

/// Tells the browser to forget both cookies.
pub(crate) fn clear(jar: CookieJar, url: &PublicUrl) -> CookieJar {
    jar.add(cookie(ACCESS, ACCESS_PATH, String::new(), 0, url))
        .add(cookie(REFRESH, REFRESH_PATH, String::new(), 0, url))
}

pub(crate) fn access_token(jar: &CookieJar) -> Option<&str> {
    jar.get(ACCESS).map(Cookie::value)
}

pub(crate) fn refresh_token(jar: &CookieJar) -> Option<&str> {
    jar.get(REFRESH).map(Cookie::value)
}
