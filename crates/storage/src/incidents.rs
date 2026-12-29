//! Which incidents have a card. Read and written with the board, so that two servers never give
//! one incident two cards.

use jiff_sqlx::{Timestamp as Stored, ToSqlx};
use redthread_core::{
    IncidentCard, LoadCard, LoadProblemKind, NodeId, RunId, Signal, TimeWindow, Timestamp,
};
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

fn load_word(kind: LoadProblemKind) -> &'static str {
    match kind {
        LoadProblemKind::OutOfMemory => "out_of_memory",
        LoadProblemKind::OutOfPorts => "out_of_ports",
        LoadProblemKind::LostRemote => "lost_remote",
    }
}

fn window(row: &Row) -> Result<TimeWindow> {
    let at = |stored: Stored| Timestamp::from_millis(stored.to_jiff().as_millisecond());
    TimeWindow::new(at(row.starts_at), at(row.ends_at)).map_err(|_| damaged())
}

fn read_load(row: &Row) -> Result<LoadCard> {
    let kinds = [
        LoadProblemKind::OutOfMemory,
        LoadProblemKind::OutOfPorts,
        LoadProblemKind::LostRemote,
    ];
    let kind = kinds.into_iter().find(|it| load_word(*it) == row.signal);
    Ok(LoadCard {
        card: NodeId(row.node_id.as_u128()),
        run: RunId(row.run_id.as_u128()),
        kind: kind.ok_or_else(damaged)?,
        window: window(row)?,
    })
}

fn read(row: Row) -> Result<IncidentCard> {
    let window = window(&row)?;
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
        window,
    })
}

impl OpenBoard {
    /// Every card that was made for an incident of this campaign, also those that are gone.
    pub async fn incident_cards(&mut self) -> Result<Vec<IncidentCard>> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT node_id, run_id, path, signal, starts_at, ends_at FROM incident_cards
             WHERE campaign_id = $1 AND signal IN ('errors', 'sla', 'latency', 'throughput')
             ORDER BY node_id",
        )
        .bind(self.campaign)
        .fetch_all(&mut *self.transaction)
        .await?;
        rows.into_iter().map(read).collect()
    }

    /// Those that were made for problems of the load generator in this run, also when they are gone.
    pub async fn load_cards(&mut self, run: RunId) -> Result<Vec<LoadCard>> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT node_id, run_id, path, signal, starts_at, ends_at FROM incident_cards
             WHERE campaign_id = $1 AND run_id = $2
                 AND signal IN ('out_of_memory', 'out_of_ports', 'lost_remote')
             ORDER BY node_id",
        )
        .bind(self.campaign)
        .bind(Uuid::from_u128(run.0))
        .fetch_all(&mut *self.transaction)
        .await?;
        rows.iter().map(read_load).collect()
    }

    /// Stored once the board is. A card that comes back keeps its ID.
    pub async fn add_incident_cards(&mut self, cards: &[IncidentCard]) -> Result<()> {
        for it in cards {
            let signal = word(it.signal);
            self.add_card((it.card, it.run), &it.path, signal, it.window)
                .await?;
        }
        Ok(())
    }

    /// As `add_incident_cards`.
    pub async fn add_load_cards(&mut self, cards: &[LoadCard]) -> Result<()> {
        for it in cards {
            let signal = load_word(it.kind);
            self.add_card((it.card, it.run), &[], signal, it.window)
                .await?;
        }
        Ok(())
    }

    async fn add_card(
        &mut self,
        (card, run): (NodeId, RunId),
        path: &[String],
        signal: &str,
        window: TimeWindow,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO incident_cards
                 (campaign_id, workspace_id, node_id, run_id, path, signal, starts_at, ends_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (campaign_id, node_id) DO UPDATE SET starts_at = $7, ends_at = $8",
        )
        .bind(self.campaign)
        .bind(self.workspace)
        .bind(Uuid::from_u128(card.0))
        .bind(Uuid::from_u128(run.0))
        .bind(path)
        .bind(signal)
        .bind(stored(window.start())?)
        .bind(stored(window.end())?)
        .execute(&mut *self.transaction)
        .await?;
        Ok(())
    }
}
