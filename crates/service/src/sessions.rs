use jiff::Timestamp;
use redthread_core::SessionId;

use crate::password::check_strength;
use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Debug)]
pub struct Session {
    pub id: SessionId,
    pub label: String,
    pub created_at: Timestamp,
    pub last_used_at: Timestamp,
    pub expires_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub expired: bool,
    /// The one asking.
    pub current: bool,
}

impl Service {
    pub async fn email(&self, context: &AuthContext) -> Result<String> {
        let account = self.store.account(context.user()).await?;
        Ok(account.ok_or(ServiceError::NotLoggedIn)?.0)
    }

    /// Everything logged in as this user, ended sessions included until they are cleaned up.
    pub async fn sessions(&self, context: &AuthContext) -> Result<Vec<Session>> {
        let rows = self.store.sessions(context.user()).await?;
        Ok(rows
            .into_iter()
            .map(|row| Session {
                current: row.id == context.session(),
                id: row.id,
                label: row.label,
                created_at: row.created_at,
                last_used_at: row.last_used_at,
                expires_at: row.expires_at,
                revoked_at: row.revoked_at,
                expired: row.expired,
            })
            .collect())
    }

    pub async fn revoke_session(&self, context: &AuthContext, session: SessionId) -> Result<()> {
        if !self.store.revoke_session(context.user(), session).await? {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(user = %context.user(), %session, "session revoked");
        Ok(())
    }

    pub async fn revoke_other_sessions(&self, context: &AuthContext) -> Result<()> {
        self.store
            .revoke_other_sessions(context.user(), context.session())
            .await?;
        tracing::info!(user = %context.user(), "other sessions revoked");
        Ok(())
    }

    pub async fn log_out(&self, context: &AuthContext) -> Result<()> {
        self.store
            .revoke_session(context.user(), context.session())
            .await?;
        tracing::info!(user = %context.user(), session = %context.session(), "logged out");
        Ok(())
    }

    /// Also revokes every other session.
    pub async fn change_password(
        &self,
        context: &AuthContext,
        current: &str,
        new: &str,
    ) -> Result<()> {
        check_strength(new)?;
        let (_, stored) = self
            .store
            .account(context.user())
            .await?
            .ok_or(ServiceError::NotLoggedIn)?;
        if !self.hasher.matches(current, Some(stored.clone())).await? {
            return Err(ServiceError::WrongPassword);
        }
        let hash = self.hasher.hash(new).await?;
        let replaced = self
            .store
            .replace_password(
                context.user(),
                &hash,
                Some(&stored),
                Some(context.session()),
            )
            .await?;
        if !replaced {
            // Someone else changed it in the meantime.
            return Err(ServiceError::WrongPassword);
        }
        tracing::info!(user = %context.user(), "password changed");
        Ok(())
    }
}
