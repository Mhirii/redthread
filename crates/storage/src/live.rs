//! News of a campaign's board and runs, from every server to every server.

use redthread_core::CampaignId;
use sqlx::PgConnection;
use sqlx::postgres::PgListener;
use uuid::Uuid;

use crate::{Result, Store};

const CHANNEL: &str = "campaigns";

/// Holds a connection of its own.
pub struct News(PgListener);

impl News {
    /// The campaign where something changed. `None` when the connection was lost: whatever came
    /// before this answer may be missed, and nothing after it is.
    pub async fn next(&mut self) -> Result<Option<CampaignId>> {
        loop {
            let Some(news) = self.0.try_recv().await? else {
                return Ok(None);
            };
            // "campaign position", and a newer version may add to it.
            let campaign = news.payload().split(' ').next().unwrap_or_default();
            if let Ok(campaign) = campaign.parse::<Uuid>() {
                return Ok(Some(CampaignId(campaign.as_u128())));
            }
        }
    }
}

/// Sent when the transaction commits. `seq` is the board's position, or empty for the runs.
pub(crate) async fn tell(
    connection: &mut PgConnection,
    campaign: Uuid,
    seq: Option<i64>,
) -> Result<()> {
    let seq = seq.map(|seq| format!(" {seq}")).unwrap_or_default();
    sqlx::query("SELECT pg_notify($1, $2)")
        .bind(CHANNEL)
        .bind(format!("{campaign}{seq}"))
        .execute(connection)
        .await?;
    Ok(())
}

impl Store {
    pub async fn news(&self) -> Result<News> {
        let mut listener = PgListener::connect_with(&self.pool).await?;
        listener.listen(CHANNEL).await?;
        Ok(News(listener))
    }
}
