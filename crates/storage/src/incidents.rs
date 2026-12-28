//! Which incidents have a card. Read and written with the board, so that two servers never give
//! one incident two cards.

use jiff_sqlx::{Timestamp as Stored, ToSqlx};
use redthread_core::{IncidentCard, NodeId, RunId, Signal, TimeWindow, Timestamp};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{OpenBoard, Result, StorageError};

#[derive(FromRow)]
struct Row {
    node_id: Uuid,
    run_id: Uuid,
    path: Vec<String>,
    signal: String,
    starts_at: Stored,
    ends_at: Stored,
}

fn damaged() -> StorageError {
    // Never with the reason, which can quote a name.
    StorageError::Unavailable("a stored incident can't be read".to_owned())
}

fn stored(at: Timestamp) -> Result<Stored> {
    let at = jiff::Timestamp::from_millisecond(at.as_millis());
    Ok(at.map_err(|_| damaged())?.to_sqlx())
}

fn word(signal: Signal) -> &'static str {
    match signal {
        Signal::Errors => "errors",
        Signal::Sla => "sla",
        Signal::Latency => "latency",
        Signal::Throughput => "throughput",
    }
}

fn read(row: Row) -> Result<IncidentCard> {
    let at = |stored: Stored| Timestamp::from_millis(stored.to_jiff().as_millisecond());
    let window = TimeWindow::new(at(row.starts_at), at(row.ends_at));
    let signals = [
        Signal::Errors,
        Signal::Sla,
        Signal::Latency,
        Signal::Throughput,
    ];
    let signal = signals.into_iter().find(|it| word(*it) == row.signal);
    Ok(IncidentCard {
        card: NodeId(row.node_id.as_u128()),
        run: RunId(row.run_id.as_u128()),
        path: row.path,
        signal: signal.ok_or_else(damaged)?,
        window: window.map_err(|_| damaged())?,
    })
}

impl OpenBoard {
    /// Every card that was made for an incident of this campaign, also those that are gone.
    pub async fn incident_cards(&mut self) -> Result<Vec<IncidentCard>> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT node_id, run_id, path, signal, starts_at, ends_at FROM incident_cards
             WHERE campaign_id = $1 ORDER BY node_id",
        )
        .bind(self.campaign)
        .fetch_all(&mut *self.transaction)
        .await?;
        rows.into_iter().map(read).collect()
    }

    /// Stored once the board is. A card that comes back keeps its ID.
    pub async fn add_incident_cards(&mut self, cards: &[IncidentCard]) -> Result<()> {
        for card in cards {
            sqlx::query(
                "INSERT INTO incident_cards
                     (campaign_id, workspace_id, node_id, run_id, path, signal, starts_at, ends_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (campaign_id, node_id) DO UPDATE SET starts_at = $7, ends_at = $8",
            )
            .bind(self.campaign)
            .bind(self.workspace)
            .bind(Uuid::from_u128(card.card.0))
            .bind(Uuid::from_u128(card.run.0))
            .bind(&card.path)
            .bind(word(card.signal))
            .bind(stored(card.window.start())?)
            .bind(stored(card.window.end())?)
            .execute(&mut *self.transaction)
            .await?;
        }
        Ok(())
    }
}
