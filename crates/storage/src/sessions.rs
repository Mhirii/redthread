use jiff::{SignedDuration, Timestamp};
use jiff_sqlx::Timestamp as Stored;
use redthread_core::{SessionId, UserId};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{Result, Store};

#[derive(Debug)]
pub struct NewSession<'a> {
    pub id: SessionId,
    pub user: UserId,
    pub label: &'a str,
    pub token_hash: &'a [u8],
    pub lifetime: SignedDuration,
}

#[derive(Debug)]
pub struct SessionRow {
    pub id: SessionId,
    pub label: String,
    pub created_at: Timestamp,
    pub last_used_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub expired: bool,
}

/// What became of a refresh token.
#[derive(Debug, PartialEq, Eq)]
pub enum Rotation {
    /// The new hash replaced the old one.
    Replaced(UserId),
    /// Another tab replaced it a moment ago. Nothing changed.
    JustReplaced(UserId),
    /// The session is over or unknown, or this token was already used and the session is now revoked.
    Refused,
}

type Row = (Uuid, String, Stored, Stored, Option<Stored>, bool);

impl Store {
    /// Creates the session only if the password hash is still the one that was checked, so a login
    /// racing with a password change can't outlive it.
    pub async fn add_session(&self, new: NewSession<'_>, checked_hash: &str) -> Result<bool> {
        let done = sqlx::query(
            "INSERT INTO sessions (id, user_id, label, token_hash, expires_at)
             SELECT $1, id, $3, $4, now() + make_interval(secs => $5)
             FROM users WHERE id = $2 AND password_hash = $6 FOR SHARE",
        )
        .bind(Uuid::from_u128(new.id.0))
        .bind(Uuid::from_u128(new.user.0))
        .bind(new.label)
        .bind(new.token_hash)
        .bind(new.lifetime.as_secs_f64())
        .bind(checked_hash)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    pub async fn rotate_session(
        &self,
        session: SessionId,
        token_hash: &[u8],
        new_hash: &[u8],
        lifetime: SignedDuration,
        overlap: SignedDuration,
    ) -> Result<Rotation> {
        let mut transaction = self.pool.begin().await?;
        let found = sqlx::query_as::<_, (Uuid, bool, bool)>(
            "SELECT user_id, token_hash = $2,
                    coalesce(previous_token_hash = $2, false)
                        AND last_used_at > now() - make_interval(secs => $3)
             FROM sessions WHERE id = $1 AND revoked_at IS NULL AND expires_at > now()
             FOR UPDATE",
        )
        .bind(Uuid::from_u128(session.0))
        .bind(token_hash)
        .bind(overlap.as_secs_f64())
        .fetch_optional(&mut *transaction)
        .await?;
        let outcome = match found {
            None => Rotation::Refused,
            Some((user, true, _)) => {
                sqlx::query(
                    "UPDATE sessions SET previous_token_hash = token_hash, token_hash = $2,
                            last_used_at = now(), expires_at = now() + make_interval(secs => $3)
                     WHERE id = $1",
                )
                .bind(Uuid::from_u128(session.0))
                .bind(new_hash)
                .bind(lifetime.as_secs_f64())
                .execute(&mut *transaction)
                .await?;
                Rotation::Replaced(UserId(user.as_u128()))
            }
            Some((user, false, true)) => Rotation::JustReplaced(UserId(user.as_u128())),
            Some((_, false, false)) => {
                sqlx::query("UPDATE sessions SET revoked_at = now() WHERE id = $1")
                    .bind(Uuid::from_u128(session.0))
                    .execute(&mut *transaction)
                    .await?;
                Rotation::Refused
            }
        };
        transaction.commit().await?;
        Ok(outcome)
    }

    pub async fn sessions(&self, user: UserId) -> Result<Vec<SessionRow>> {
        let rows = sqlx::query_as::<_, Row>(
            "SELECT id, label, created_at, last_used_at, revoked_at,
                    expires_at <= now()
             FROM sessions WHERE user_id = $1 ORDER BY last_used_at DESC, id",
        )
        .bind(Uuid::from_u128(user.0))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, label, created, used, revoked, expired)| SessionRow {
                id: SessionId(id.as_u128()),
                label,
                created_at: created.to_jiff(),
                last_used_at: used.to_jiff(),
                revoked_at: revoked.map(Stored::to_jiff),
                expired,
            })
            .collect())
    }

    /// False when this user has no such session. Revoking twice keeps the first time.
    pub async fn revoke_session(&self, user: UserId, session: SessionId) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE sessions SET revoked_at = coalesce(revoked_at, now())
             WHERE id = $1 AND user_id = $2",
        )
        .bind(Uuid::from_u128(session.0))
        .bind(Uuid::from_u128(user.0))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Also revokes every token.
    pub async fn revoke_other_sessions(&self, user: UserId, keep: SessionId) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query(
            "UPDATE sessions SET revoked_at = now()
             WHERE user_id = $1 AND id <> $2 AND revoked_at IS NULL",
        )
        .bind(Uuid::from_u128(user.0))
        .bind(Uuid::from_u128(keep.0))
        .execute(&mut *transaction)
        .await?;
        revoke_tokens(&mut transaction, user).await?;
        transaction.commit().await?;
        Ok(())
    }

    /// Sets the password and revokes every token and every session but `keep`, together. When `expected_hash` is
    /// given, nothing happens unless it is still the stored one.
    pub async fn replace_password(
        &self,
        user: UserId,
        new_hash: &str,
        expected_hash: Option<&str>,
        keep: Option<SessionId>,
    ) -> Result<bool> {
        let mut transaction = self.pool.begin().await?;
        let done = sqlx::query(
            "UPDATE users SET password_hash = $2
             WHERE id = $1 AND ($3::text IS NULL OR password_hash = $3)",
        )
        .bind(Uuid::from_u128(user.0))
        .bind(new_hash)
        .bind(expected_hash)
        .execute(&mut *transaction)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        sqlx::query(
            "UPDATE sessions SET revoked_at = now()
             WHERE user_id = $1 AND id IS DISTINCT FROM $2 AND revoked_at IS NULL",
        )
        .bind(Uuid::from_u128(user.0))
        .bind(keep.map(|session| Uuid::from_u128(session.0)))
        .execute(&mut *transaction)
        .await?;
        revoke_tokens(&mut transaction, user).await?;
        transaction.commit().await?;
        Ok(true)
    }

    /// Deletes the sessions that expired or were revoked longer ago than this.
    pub async fn delete_sessions_ended_before(&self, retention: SignedDuration) -> Result<u64> {
        let done = sqlx::query(
            "DELETE FROM sessions WHERE revoked_at < now() - make_interval(secs => $1)
                OR expires_at < now() - make_interval(secs => $1)",
        )
        .bind(retention.as_secs_f64())
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }
}

/// After the sessions, which stops one of them from making another token meanwhile.
async fn revoke_tokens(transaction: &mut PgConnection, user: UserId) -> Result<()> {
    sqlx::query(
        "UPDATE mcp_tokens SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(Uuid::from_u128(user.0))
    .execute(transaction)
    .await?;
    Ok(())
}
