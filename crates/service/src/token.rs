use std::fmt;

use jiff::{SignedDuration, Timestamp};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use redthread_core::{SessionId, UserId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Result, ServiceError};

pub const ACCESS_LIFETIME: SignedDuration = SignedDuration::from_mins(10);
pub const REFRESH_LIFETIME: SignedDuration = SignedDuration::from_hours(30 * 24);

const ISSUER: &str = "redthread";

#[derive(Debug, thiserror::Error)]
#[error("the JWT key needs at least 32 characters")]
pub struct ShortKey;

/// Signs the access tokens. The same on every replica.
#[derive(Clone)]
pub struct JwtKey {
    encoding: EncodingKey,
    decoding: DecodingKey,
}

impl JwtKey {
    pub fn new(secret: &str) -> Result<Self, ShortKey> {
        if secret.len() < 32 {
            return Err(ShortKey);
        }
        Ok(Self {
            encoding: EncodingKey::from_secret(secret.as_bytes()).map_err(|_| ShortKey)?,
            decoding: DecodingKey::from_secret(secret.as_bytes()).map_err(|_| ShortKey)?,
        })
    }
}

impl fmt::Debug for JwtKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JwtKey")
    }
}

#[derive(Serialize, Deserialize)]
struct Claims {
    iss: String,
    sub: UserId,
    sid: SessionId,
    exp: i64,
}

impl JwtKey {
    pub(crate) fn sign(&self, user: UserId, session: SessionId, now: Timestamp) -> Result<String> {
        let claims = Claims {
            iss: ISSUER.to_owned(),
            sub: user,
            sid: session,
            exp: now.as_second() + ACCESS_LIFETIME.as_secs(),
        };
        jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &self.encoding)
            .map_err(|_| ServiceError::Internal("signing a token failed"))
    }

    pub(crate) fn read(&self, token: &str) -> Option<(UserId, SessionId, Timestamp)> {
        let mut rules = Validation::new(Algorithm::HS256);
        rules.leeway = 0;
        rules.set_issuer(&[ISSUER]);
        rules.set_required_spec_claims(&["exp", "iss", "sub"]);
        let claims = jsonwebtoken::decode::<Claims>(token, &self.decoding, &rules)
            .ok()?
            .claims;
        let ends = Timestamp::from_second(claims.exp).ok()?;
        Some((claims.sub, claims.sid, ends))
    }
}

/// A session ID and a random secret. Only the hash of the secret is stored.
pub(crate) struct RefreshToken {
    pub session: SessionId,
    secret: String,
}

impl RefreshToken {
    pub fn new(session: SessionId) -> Self {
        Self {
            session,
            secret: secret(),
        }
    }

    pub fn read(text: &str) -> Option<Self> {
        let (session, secret) = text.split_once('.')?;
        Some(Self {
            session: session.parse().ok()?,
            secret: secret.to_owned(),
        })
    }

    pub fn hash(&self) -> Vec<u8> {
        sha256(&self.secret)
    }

    pub fn into_text(self) -> String {
        format!("{}.{}", self.session, self.secret)
    }
}

fn secret() -> String {
    rand::random::<[u8; 32]>()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A new token for an AI agent, and its hash. The beginning says what it is to whoever finds one.
pub(crate) fn new_agent_token() -> (String, Vec<u8>) {
    let token = format!("redthread_{}", secret());
    let hash = sha256(&token);
    (token, hash)
}

pub(crate) fn sha256(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(letter: &str) -> JwtKey {
        JwtKey::new(&letter.repeat(32)).unwrap()
    }

    #[test]
    fn an_access_token_ends_after_ten_minutes() {
        let (user, session) = (UserId(1), SessionId(2));
        let issued = |age: SignedDuration| key("a").sign(user, session, Timestamp::now() - age);
        let fresh = issued(SignedDuration::from_secs(590)).unwrap();
        let read = key("a").read(&fresh).unwrap();
        assert_eq!((read.0, read.1), (user, session));
        let left = read.2.duration_since(Timestamp::now());
        assert!(left <= SignedDuration::from_secs(10), "{left}");
        let old = issued(SignedDuration::from_secs(601)).unwrap();
        assert_eq!(key("a").read(&old), None);
    }

    #[test]
    fn an_access_token_from_another_key_is_refused() {
        let token = key("a")
            .sign(UserId(0), SessionId(0), Timestamp::now())
            .unwrap();
        assert_eq!(key("b").read(&token), None);
        assert!(JwtKey::new("short").is_err());
    }

    #[test]
    fn a_refresh_token_reads_back() {
        let token = RefreshToken::new(SessionId(7));
        let hash = token.hash();
        let read = RefreshToken::read(&token.into_text()).unwrap();
        assert_eq!(read.session, SessionId(7));
        assert_eq!(read.hash(), hash);
        assert!(RefreshToken::read("nonsense").is_none());
    }
}
