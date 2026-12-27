use std::net::IpAddr;

use crate::{Result, Store};

#[derive(Clone, Copy, Debug)]
pub struct AttemptId(i64);

#[derive(Clone, Copy, Debug)]
pub struct AttemptLimits {
    pub window: jiff::SignedDuration,
    pub per_email_and_address: i64,
    pub per_address: i64,
}

impl Store {
    /// Counts this login as failed until [`Store::forgive_attempt`] says otherwise, so attempts
    /// made at the same moment can't slip past the limit. `None` means the limit is reached.
    pub async fn reserve_attempt(
        &self,
        address: IpAddr,
        email_hash: &[u8],
        limits: AttemptLimits,
    ) -> Result<Option<AttemptId>> {
        let address = address.to_string();
        let mut transaction = self.pool.begin().await?;
        // Both limits count one address, so this lock covers them.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('login ' || $1, 0))")
            .bind(&address)
            .execute(&mut *transaction)
            .await?;
        let (same_email, all) = sqlx::query_as::<_, (i64, i64)>(
            "SELECT count(*) FILTER (WHERE email_hash = $2), count(*) FROM login_attempts
             WHERE address = $1 AND created_at > now() - make_interval(secs => $3)",
        )
        .bind(&address)
        .bind(email_hash)
        .bind(limits.window.as_secs_f64())
        .fetch_one(&mut *transaction)
        .await?;
        if same_email >= limits.per_email_and_address || all >= limits.per_address {
            return Ok(None);
        }
        let id = sqlx::query_scalar(
            "INSERT INTO login_attempts (address, email_hash) VALUES ($1, $2) RETURNING id",
        )
        .bind(&address)
        .bind(email_hash)
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(Some(AttemptId(id)))
    }

    pub async fn forgive_attempt(&self, attempt: AttemptId) -> Result<()> {
        sqlx::query("DELETE FROM login_attempts WHERE id = $1")
            .bind(attempt.0)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_attempts_older_than(&self, window: jiff::SignedDuration) -> Result<u64> {
        let done = sqlx::query(
            "DELETE FROM login_attempts WHERE created_at < now() - make_interval(secs => $1)",
        )
        .bind(window.as_secs_f64())
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }
}
