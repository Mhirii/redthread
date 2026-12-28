//! Login, refresh, and the only place that creates an [`AuthContext`].

use std::net::IpAddr;

use jiff::{SignedDuration, Timestamp};
use redthread_core::{SessionId, UserId};
use redthread_storage::{AttemptLimits, NewSession, Rotation};
use uuid::Uuid;

use crate::token::{REFRESH_LIFETIME, RefreshToken, sha256};
use crate::{Result, Service, ServiceError, label};

/// Failed logins count for this long.
pub const LOGIN_WINDOW: SignedDuration = SignedDuration::from_mins(15);

pub(crate) const ATTEMPT_LIMITS: AttemptLimits = AttemptLimits {
    window: LOGIN_WINDOW,
    per_email_and_address: 5,
    per_address: 30,
};

/// How long a replaced refresh token still works, for two tabs refreshing at once.
const OVERLAP: SignedDuration = SignedDuration::from_secs(10);

/// Who is asking. Its fields are private and nothing outside this file builds one, so a function
/// that takes it can't be called without a login.
#[derive(Clone, Copy, Debug)]
pub struct AuthContext {
    user: UserId,
    session: SessionId,
    ends: Timestamp,
}

impl AuthContext {
    pub fn user(&self) -> UserId {
        self.user
    }

    pub fn session(&self) -> SessionId {
        self.session
    }

    /// When the access token runs out. What stays open longer than one answer ends with it.
    pub fn ends(&self) -> Timestamp {
        self.ends
    }
}

pub struct Login<'a> {
    pub email: &'a str,
    pub password: &'a str,
    pub address: IpAddr,
    pub user_agent: &'a str,
}

/// The two tokens of a session, as sent to the browser.
pub struct Tokens {
    pub access: String,
    /// Empty when another tab has just received the new one.
    pub refresh: Option<String>,
}

pub(crate) fn normalise(email: &str) -> String {
    // Postgres can't store a NUL.
    email.trim().replace('\0', "").to_lowercase()
}

impl Service {
    /// Does the slow part of the first login ahead of time.
    pub async fn warm_up(&self) -> Result<()> {
        self.hasher.warm_up().await
    }

    pub async fn login(&self, login: Login<'_>) -> Result<Tokens> {
        let email = normalise(login.email);
        let attempt = self
            .store
            .reserve_attempt(login.address, &sha256(&email), ATTEMPT_LIMITS)
            .await?
            .ok_or(ServiceError::TooManyAttempts)?;

        let account = self.store.account_by_email(&email).await?;
        let stored = account.as_ref().map(|found| found.password_hash.clone());
        let matches = self.hasher.matches(login.password, stored).await?;
        let Some(account) = account.filter(|_| matches) else {
            return Err(ServiceError::WrongCredentials);
        };

        let session = SessionId(Uuid::new_v4().as_u128());
        let refresh = RefreshToken::new(session);
        let new = NewSession {
            id: session,
            user: account.id,
            label: &label::browser(login.user_agent),
            token_hash: &refresh.hash(),
            lifetime: REFRESH_LIFETIME,
        };
        if !self.store.add_session(new, &account.password_hash).await? {
            // The password changed while it was being checked.
            return Err(ServiceError::WrongCredentials);
        }
        self.store.forgive_attempt(attempt).await?;
        tracing::info!(user = %account.id, %session, "logged in");
        Ok(Tokens {
            access: self.key.sign(account.id, session, Timestamp::now())?,
            refresh: Some(refresh.into_text()),
        })
    }

    pub async fn refresh(&self, token: &str) -> Result<Tokens> {
        let old = RefreshToken::read(token).ok_or(ServiceError::NotLoggedIn)?;
        let session = old.session;
        let new = RefreshToken::new(session);
        let rotation = self
            .store
            .rotate_session(session, &old.hash(), &new.hash(), REFRESH_LIFETIME, OVERLAP)
            .await?;
        let (user, refresh) = match rotation {
            Rotation::Replaced(user) => (user, Some(new.into_text())),
            Rotation::JustReplaced(user) => (user, None),
            Rotation::Refused => {
                tracing::warn!(%session, "refresh refused");
                return Err(ServiceError::NotLoggedIn);
            }
        };
        Ok(Tokens {
            access: self.key.sign(user, session, Timestamp::now())?,
            refresh,
        })
    }

    /// Turns an access token into the context that every other function asks for.
    pub fn authenticate(&self, access_token: &str) -> Result<AuthContext> {
        let (user, session, ends) = self
            .key
            .read(access_token)
            .ok_or(ServiceError::NotLoggedIn)?;
        Ok(AuthContext {
            user,
            session,
            ends,
        })
    }
}
