//! What is said about the cards of a board.

use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff_sqlx::ToSqlx;
use redthread_core::{Actor, CampaignId, Message, MessageId, NodeId, Target, UserId};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::live::tell;
use crate::{Result, StorageError, Store};

#[derive(FromRow)]
struct Row {
    id: Uuid,
    actor: String,
    body: String,
    at: jiff_sqlx::Timestamp,
}

/// False when the ID is in use. It tells nobody.
pub(crate) async fn insert(
    connection: &mut PgConnection,
    campaign: CampaignId,
    card: NodeId,
    user: UserId,
    message: &Message,
) -> Result<bool> {
    let at = Timestamp::from_millisecond(message.at.as_millis());
    let at = at.map_err(|_| StorageError::Unavailable("a time is out of range".to_owned()))?;
    let added = sqlx::query(
        "INSERT INTO messages (id, campaign_id, workspace_id, node_id, user_id, actor, body, at)
         SELECT $1, id, workspace_id, $3, $4, $5::json, $6, $7 FROM campaigns WHERE id = $2
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(Uuid::from_u128(message.id.0))
    .bind(Uuid::from_u128(campaign.0))
    .bind(Uuid::from_u128(card.0))
    .bind(Uuid::from_u128(user.0))
    .bind(serde_json::to_string(&message.actor).map_err(|_| damaged())?)
    .bind(&message.body)
    .bind(at.to_sqlx())
    .execute(connection)
    .await?;
    Ok(added.rows_affected() == 1)
}

// None of these checks who is asking. `service` does.
impl Store {
    /// Keeps what was said, once. False when the ID belongs to something else that was said.
    pub async fn add_message(
        &self,
        campaign: CampaignId,
        card: NodeId,
        user: UserId,
        message: &Message,
    ) -> Result<bool> {
        let mut transaction = self.pool.begin().await?;
        if insert(&mut transaction, campaign, card, user, message).await? {
            tell(&mut transaction, Uuid::from_u128(campaign.0), None).await?;
            transaction.commit().await?;
            return Ok(true);
        }
        let same = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM messages WHERE id = $1 AND campaign_id = $2
                 AND node_id = $3 AND user_id = $4 AND body = $5)",
        )
        .bind(Uuid::from_u128(message.id.0))
        .bind(Uuid::from_u128(campaign.0))
        .bind(Uuid::from_u128(card.0))
        .bind(Uuid::from_u128(user.0))
        .bind(&message.body)
        .fetch_one(&mut *transaction)
        .await?;
        Ok(same)
    }

    /// From the oldest.
    pub async fn messages(&self, campaign: CampaignId, card: NodeId) -> Result<Vec<Message>> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT id, actor::text AS actor, body, at FROM messages
             WHERE campaign_id = $1 AND node_id = $2 ORDER BY number",
        )
        .bind(Uuid::from_u128(campaign.0))
        .bind(Uuid::from_u128(card.0))
        .fetch_all(&self.pool)
        .await?;
        let messages = rows.into_iter().map(|row| {
            let actor: Actor = serde_json::from_str(&row.actor).map_err(|_| damaged())?;
            Ok(Message {
                id: MessageId(row.id.as_u128()),
                target: Target::Node(card),
                actor,
                at: redthread_core::Timestamp::from_millis(row.at.to_jiff().as_millisecond()),
                body: row.body,
            })
        });
        messages.collect()
    }

    /// How much was said about each card.
    pub async fn message_counts(&self, campaign: CampaignId) -> Result<BTreeMap<NodeId, i64>> {
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT node_id, count(*) FROM messages WHERE campaign_id = $1 GROUP BY node_id",
        )
        .bind(Uuid::from_u128(campaign.0))
        .fetch_all(&self.pool)
        .await?;
        let counts = rows.into_iter();
        Ok(counts
            .map(|(card, count)| (NodeId(card.as_u128()), count))
            .collect())
    }
}

fn damaged() -> StorageError {
    // Never with the reason, which can quote it.
    StorageError::Unavailable("a stored message can't be read".to_owned())
}
