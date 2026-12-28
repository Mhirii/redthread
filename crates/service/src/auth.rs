//! Login, refresh, tokens of AI agents, and the only place that creates an [`AuthContext`].

use std::net::IpAddr;
use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};
use redthread_core::{Actor, ClaimNumber, Role, SessionId, TokenId, UserId};
use redthread_storage::{AttemptLimits, NewSession, Rotation};
use uuid::Uuid;

use crate::token::{ACCESS_LIFETIME, REFRESH_LIFETIME, RefreshToken, sha256};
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
#[derive(Clone, Debug)]
pub struct AuthContext {
    user: UserId,
    way: Way,
    ends: Timestamp,
}

/// How someone came in.
#[derive(Clone, Debug)]
enum Way {
    /// A person, in the app.
    Browser(SessionId),
    /// An AI agent, for the person who made its token.
    Token {
        id: TokenId,
        name: Arc<str>,
        /// Which AI it is, as the agent says with its call.
        model: Option<Arc<str>>,
        /// The request it works on, as it says with its call.
        claim: Option<ClaimNumber>,
        approve: bool,
        public_only: bool,
    },
}

impl AuthContext {
    pub fn user(&self) -> UserId {
        self.user
    }

    /// Refuses a token, so whatever only a person may do starts with this.
    pub fn session(&self) -> Result<SessionId> {
        match self.way {
            Way::Browser(session) => Ok(session),
            Way::Token { .. } => Err(ServiceError::Forbidden),
        }
    }

    /// The token someone came in with, if it was one.
    pub fn token(&self) -> Option<TokenId> {
        match self.way {
            Way::Browser(_) => None,
            Way::Token { id, .. } => Some(id),
        }
    }

    /// Whether this may decide about suggestions. A person always may.
    pub fn may_approve(&self) -> bool {
        match self.way {
            Way::Browser(_) => true,
            Way::Token { approve, .. } => approve,
        }
    }

    /// Who does what this person or their agent does. Nothing else builds a person or an agent.
    pub fn actor(&self) -> Actor {
        match &self.way {
            Way::Browser(_) => Actor::Person { user: self.user },
            Way::Token { name, model, .. } => Actor::Agent {
                name: name.to_string(),
                model: model.as_deref().map(str::to_owned),
                on_behalf_of: self.user,
            },
        }
    }

    /// The same, with the model that an agent says it is. It changes nothing for a person.
    #[must_use]
    pub fn with_model(mut self, says: Option<String>) -> Self {
        if let Way::Token { model, .. } = &mut self.way {
            *model = says.map(Into::into);
        }
        self
    }

    /// The same, for the request that an agent works on. It changes nothing for a person.
    #[must_use]
    pub fn with_claim(mut self, says: Option<ClaimNumber>) -> Self {
        if let Way::Token { claim, .. } = &mut self.way {
            *claim = says;
        }
        self
    }

    /// The claim that came with the call, and the token it came with.
    pub(crate) fn claim(&self) -> Option<(ClaimNumber, TokenId)> {
        match self.way {
            Way::Token { id, claim, .. } => claim.map(|claim| (claim, id)),
            Way::Browser(_) => None,
        }
    }

    /// What someone with this role may do here. A token for public things only makes everyone a
    /// viewer. Every role that is read from storage goes through this.
    pub(crate) fn limit(&self, role: Role) -> Role {
        match self.way {
            Way::Token {
                public_only: true, ..
            } => role.min(Role::View),
            Way::Browser(_) | Way::Token { .. } => role,
        }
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
            way: Way::Browser(session),
            ends,
        })
    }

    /// The same for the token of an AI agent. Asks Postgres each time, so that a revoked one is
    /// refused at once.
    pub async fn authenticate_token(&self, token: &str) -> Result<AuthContext> {
        let found = self.store.use_token(&sha256(token)).await?;
        let found = found.ok_or(ServiceError::NotLoggedIn)?;
        Ok(AuthContext {
            user: found.user,
            way: Way::Token {
                id: found.id,
                name: found.name.into(),
                model: None,
                claim: None,
                approve: found.approve,
                public_only: found.public_only,
            },
            ends: Timestamp::now() + ACCESS_LIFETIME,
        })
    }
}
