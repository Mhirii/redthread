//! What AI agents sign in with. Only a person in the app makes, changes and revokes one.

use jiff::Timestamp;
use redthread_core::{TokenId, clean_name};
use redthread_storage::NewToken;
use uuid::Uuid;

use crate::token::new_agent_token;
use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Debug)]
pub struct Token {
    pub id: TokenId,
    pub name: String,
    /// Whether it may accept suggestions.
    pub approve: bool,
    /// Whether it sees only what a client sees.
    pub public_only: bool,
    pub created_at: Timestamp,
    /// Empty until the first call.
    pub last_used_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
}

/// The only time that a token can be read. Only its hash is stored.
pub struct CreatedToken {
    pub id: TokenId,
    pub secret: String,
}

impl Service {
    /// All tokens of this person, revoked ones included until they are cleaned up.
    pub async fn tokens(&self, context: &AuthContext) -> Result<Vec<Token>> {
        context.session()?;
        let rows = self.store.tokens(context.user()).await?;
        Ok(rows
            .into_iter()
            .map(|row| Token {
                id: row.id,
                name: row.name,
                approve: row.approve,
                public_only: row.public_only,
                created_at: row.created_at,
                last_used_at: row.last_used_at,
                revoked_at: row.revoked_at,
            })
            .collect())
    }

    /// It can't accept anything until [`Self::let_token_approve`].
    pub async fn create_token(
        &self,
        context: &AuthContext,
        name: &str,
        public_only: bool,
    ) -> Result<CreatedToken> {
        let session = context.session()?;
        let name = clean_name(name)?;
        let id = TokenId(Uuid::new_v4().as_u128());
        let (secret, hash) = new_agent_token();
        let new = NewToken {
            id,
            user: context.user(),
            name,
            token_hash: &hash,
            public_only,
        };
        if !self.store.add_token(new, session).await? {
            return Err(ServiceError::NotLoggedIn);
        }
        tracing::info!(user = %context.user(), token = %id, "token created");
        Ok(CreatedToken { id, secret })
    }

    pub async fn let_token_approve(
        &self,
        context: &AuthContext,
        token: TokenId,
        approve: bool,
    ) -> Result<()> {
        let session = context.session()?;
        let user = context.user();
        if !self
            .store
            .let_token_approve(user, session, token, approve)
            .await?
        {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(%user, %token, approve, "token changed");
        Ok(())
    }

    /// The next call with it is refused.
    pub async fn revoke_token(&self, context: &AuthContext, token: TokenId) -> Result<()> {
        context.session()?;
        if !self.store.revoke_token(context.user(), token).await? {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(user = %context.user(), %token, "token revoked");
        Ok(())
    }
}
