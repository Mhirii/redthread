use jiff::{SignedDuration, Timestamp};
use jiff_sqlx::Timestamp as Stored;
use redthread_core::{SessionId, TokenId, UserId};
use uuid::Uuid;

use crate::{Result, Store};

#[derive(Debug)]
pub struct NewToken<'a> {
    pub id: TokenId,
    pub user: UserId,
    pub name: &'a str,
    pub token_hash: &'a [u8],
    pub public_only: bool,
}

#[derive(Debug)]
pub struct TokenRow {
    pub id: TokenId,
    pub name: String,
    pub approve: bool,
    pub public_only: bool,
    pub created_at: Timestamp,
    /// Empty until the first call.
    pub last_used_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
}

/// Whose token it is, and what it may do.
#[derive(Debug)]
pub struct UsedToken {
    pub id: TokenId,
    pub user: UserId,
    pub name: String,
    pub approve: bool,
    pub public_only: bool,
}

type Row = (
    Uuid,
    String,
    bool,
    bool,
    Stored,
    Option<Stored>,
    Option<Stored>,
);

impl Store {
    /// Only while this session lasts. An access token outlives its session by some minutes, and
    /// what is made here doesn't expire. False when the session is over.
    pub async fn add_token(&self, new: NewToken<'_>, session: SessionId) -> Result<bool> {
        let done = sqlx::query(
            "INSERT INTO mcp_tokens (id, user_id, name, token_hash, public_only)
             SELECT $1, user_id, $3, $4, $5 FROM sessions
             WHERE id = $6 AND user_id = $2 AND revoked_at IS NULL AND expires_at > now()
             FOR SHARE",
        )
        .bind(Uuid::from_u128(new.id.0))
        .bind(Uuid::from_u128(new.user.0))
        .bind(new.name)
        .bind(new.token_hash)
        .bind(new.public_only)
        .bind(Uuid::from_u128(session.0))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Finds a token that still works, and notes that it was used.
    pub async fn use_token(&self, token_hash: &[u8]) -> Result<Option<UsedToken>> {
        let found = sqlx::query_as::<_, (Uuid, Uuid, String, bool, bool)>(
            "UPDATE mcp_tokens SET last_used_at = now()
             WHERE token_hash = $1 AND revoked_at IS NULL
             RETURNING id, user_id, name, approve, public_only",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?;
        Ok(
            found.map(|(id, user, name, approve, public_only)| UsedToken {
                id: TokenId(id.as_u128()),
                user: UserId(user.as_u128()),
                name,
                approve,
                public_only,
            }),
        )
    }

    pub async fn tokens(&self, user: UserId) -> Result<Vec<TokenRow>> {
        let rows = sqlx::query_as::<_, Row>(
            "SELECT id, name, approve, public_only, created_at, last_used_at, revoked_at
             FROM mcp_tokens WHERE user_id = $1 ORDER BY created_at DESC, id",
        )
        .bind(Uuid::from_u128(user.0))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, name, approve, public_only, created, used, revoked)| TokenRow {
                    id: TokenId(id.as_u128()),
                    name,
                    approve,
                    public_only,
                    created_at: created.to_jiff(),
                    last_used_at: used.map(Stored::to_jiff),
                    revoked_at: revoked.map(Stored::to_jiff),
                },
            )
            .collect())
    }

    /// False when this user has no such token, it is revoked, or their session is over.
    pub async fn let_token_approve(
        &self,
        user: UserId,
        session: SessionId,
        token: TokenId,
        approve: bool,
    ) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE mcp_tokens SET approve = $4
             WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL
                AND EXISTS (SELECT FROM sessions WHERE id = $3 AND user_id = $2
                    AND revoked_at IS NULL AND expires_at > now())",
        )
        .bind(Uuid::from_u128(token.0))
        .bind(Uuid::from_u128(user.0))
        .bind(Uuid::from_u128(session.0))
        .bind(approve)
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// False when this user has no such token. Revoking twice keeps the first time.
    pub async fn revoke_token(&self, user: UserId, token: TokenId) -> Result<bool> {
        let done = sqlx::query(
            "UPDATE mcp_tokens SET revoked_at = coalesce(revoked_at, now())
             WHERE id = $1 AND user_id = $2",
        )
        .bind(Uuid::from_u128(token.0))
        .bind(Uuid::from_u128(user.0))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Deletes the tokens that were revoked longer ago than this.
    pub async fn delete_tokens_revoked_before(&self, retention: SignedDuration) -> Result<u64> {
        let done = sqlx::query(
            "DELETE FROM mcp_tokens WHERE revoked_at < now() - make_interval(secs => $1)",
        )
        .bind(retention.as_secs_f64())
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }
}
