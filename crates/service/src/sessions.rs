use jiff::Timestamp;
use redthread_core::{SessionId, Theme};

use crate::password::check_strength;
use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Debug)]
pub struct Session {
    pub id: SessionId,
    pub label: String,
    pub created_at: Timestamp,
    pub last_used_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub expired: bool,
    /// The one asking.
    pub current: bool,
}

impl Service {
    /// The email of whoever is asking, and how Redthread looks for them.
    pub async fn me(&self, context: &AuthContext) -> Result<(String, Theme)> {
        let person = self.store.person(context.user()).await?;
        person.ok_or(ServiceError::NotLoggedIn)
    }

    pub async fn choose_theme(&self, context: &AuthContext, theme: Theme) -> Result<()> {
        // It is how a person sees Redthread, so an agent has no say in it.
        context.session()?;
        if self.store.set_theme(context.user(), theme).await? {
            Ok(())
        } else {
            Err(ServiceError::NotLoggedIn)
        }
    }

    /// Everything logged in as this user, ended sessions included until they are cleaned up.
    pub async fn sessions(&self, context: &AuthContext) -> Result<Vec<Session>> {
        let session = context.session()?;
        let rows = self.store.sessions(context.user()).await?;
        Ok(rows
            .into_iter()
            .map(|row| Session {
                current: row.id == session,
                id: row.id,
                label: row.label,
                created_at: row.created_at,
                last_used_at: row.last_used_at,
                revoked_at: row.revoked_at,
                expired: row.expired,
            })
            .collect())
    }

    pub async fn revoke_session(&self, context: &AuthContext, session: SessionId) -> Result<()> {
        context.session()?;
        if !self.store.revoke_session(context.user(), session).await? {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(user = %context.user(), %session, "session revoked");
        Ok(())
    }

    /// Also revokes every token.
    pub async fn revoke_other_sessions(&self, context: &AuthContext) -> Result<()> {
        self.store
            .revoke_other_sessions(context.user(), context.session()?)
            .await?;
        tracing::info!(user = %context.user(), "other sessions revoked");
        Ok(())
    }

    pub async fn log_out(&self, context: &AuthContext) -> Result<()> {
        let session = context.session()?;
        self.store.revoke_session(context.user(), session).await?;
        tracing::info!(user = %context.user(), %session, "logged out");
        Ok(())
    }

    /// Also revokes every token and every other session.
    pub async fn change_password(
        &self,
        context: &AuthContext,
        current: &str,
        new: &str,
    ) -> Result<()> {
        let session = context.session()?;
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
            .replace_password(context.user(), &hash, Some(&stored), Some(session))
            .await?;
        if !replaced {
            // Someone else changed it in the meantime.
            return Err(ServiceError::WrongPassword);
        }
        tracing::info!(user = %context.user(), "password changed");
        Ok(())
    }
}
