use redthread_core::UserId;
use uuid::Uuid;

use crate::{Result, StorageError, Store};

#[derive(Debug)]
pub struct Account {
    pub id: UserId,
    pub password_hash: String,
}

#[derive(Debug, thiserror::Error)]
pub enum NewAccountError {
    #[error("this email already has an account")]
    Taken,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

impl Store {
    pub async fn add_account(
        &self,
        email: &str,
        password_hash: &str,
    ) -> Result<UserId, NewAccountError> {
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO users (id, email, password_hash) VALUES ($1, $2, $3)
             ON CONFLICT (email) DO NOTHING RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(email)
        .bind(password_hash)
        .fetch_optional(&self.pool)
        .await
        .map_err(StorageError::from)?;
        id.map(|id| UserId(id.as_u128()))
            .ok_or(NewAccountError::Taken)
    }

    pub async fn account_by_email(&self, email: &str) -> Result<Option<Account>> {
        let row = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, password_hash FROM users WHERE email = $1",
        )
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, password_hash)| Account {
            id: UserId(id.as_u128()),
            password_hash,
        }))
    }

    /// The email and password hash of a user.
    pub async fn account(&self, user: UserId) -> Result<Option<(String, String)>> {
        Ok(
            sqlx::query_as("SELECT email, password_hash FROM users WHERE id = $1")
                .bind(Uuid::from_u128(user.0))
                .fetch_optional(&self.pool)
                .await?,
        )
    }
}
