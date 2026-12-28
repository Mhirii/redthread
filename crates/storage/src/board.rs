//! The board of a campaign and the log of its changes.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::{
    BatchId, Board, CampaignId, FORMAT, FileId, OpRecord, RunId, UserId, apply, read_record,
    write_record,
};
use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use crate::analyses::ask_from_rows;
use crate::live::tell;
use crate::{Result, StorageError, Store};

/// A board that only this change can work on. Dropping it leaves everything as it was.
pub struct OpenBoard {
    pub(crate) transaction: Transaction<'static, Postgres>,
    pub(crate) campaign: Uuid,
    pub(crate) workspace: Uuid,
    pub board: Board,
}

/// How far back a person can undo.
const UNDO_RECORDS: i64 = 500;

fn damaged(what: &str) -> StorageError {
    // Never with the reason, which can quote the board.
    StorageError::Unavailable(format!("a stored {what} can't be read"))
}

fn position(seq: u64) -> Result<i64> {
    i64::try_from(seq).map_err(|_| damaged("position"))
}

async fn replayed(connection: &mut PgConnection, campaign: Uuid) -> Result<Board> {
    let records: Vec<String> = sqlx::query_scalar(
        "SELECT record::text FROM board_records WHERE campaign_id = $1 ORDER BY seq",
    )
    .bind(campaign)
    .fetch_all(connection)
    .await?;
    records.iter().try_fold(Board::default(), |board, text| {
        let record = read_record(text).map_err(|_| damaged("change"))?;
        apply(&board, &record).map_err(|_| damaged("change"))
    })
}

fn read_records(records: &[String]) -> Result<Vec<OpRecord>> {
    let records = records.iter().map(|text| read_record(text));
    records
        .collect::<Result<_, _>>()
        .map_err(|_| damaged("change"))
}

async fn all_records(connection: &mut PgConnection, campaign: Uuid) -> Result<Vec<OpRecord>> {
    let records: Vec<String> = sqlx::query_scalar(
        "SELECT record::text FROM board_records WHERE campaign_id = $1 ORDER BY seq",
    )
    .bind(campaign)
    .fetch_all(connection)
    .await?;
    read_records(&records)
}

async fn records_of(
    connection: &mut PgConnection,
    campaign: Uuid,
    user: UserId,
) -> Result<Vec<OpRecord>> {
    let mut records: Vec<String> = sqlx::query_scalar(
        "SELECT record::text FROM board_records WHERE campaign_id = $1 AND user_id = $2
         ORDER BY seq DESC LIMIT $3",
    )
    .bind(campaign)
    .bind(Uuid::from_u128(user.0))
    .bind(UNDO_RECORDS)
    .fetch_all(connection)
    .await?;
    records.reverse();
    read_records(&records)
}

/// As it is now. Empty for a campaign that nobody put anything on.
pub(crate) async fn stored(connection: &mut PgConnection, campaign: Uuid) -> Result<Board> {
    let row: Option<(i32, String)> =
        sqlx::query_as("SELECT format, board::text FROM boards WHERE campaign_id = $1")
            .bind(campaign)
            .fetch_optional(&mut *connection)
            .await?;
    match row {
        None => Ok(Board::default()),
        Some((format, board)) if u32::try_from(format) == Ok(FORMAT) => {
            serde_json::from_str(&board).map_err(|_| damaged("board"))
        }
        Some(_) => replayed(connection, campaign).await,
    }
}

// None of these checks who is asking. `service` does.
impl Store {
    /// Waits for whoever is changing the board of this campaign. `None` when the campaign is gone.
    pub async fn open_board(&self, campaign: CampaignId) -> Result<Option<OpenBoard>> {
        let campaign = Uuid::from_u128(campaign.0);
        let mut transaction = self.pool.begin().await?;
        let workspace: Option<Uuid> = sqlx::query_scalar(
            "SELECT workspace_id FROM campaigns WHERE id = $1 FOR NO KEY UPDATE",
        )
        .bind(campaign)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(workspace) = workspace else {
            return Ok(None);
        };
        let board = stored(&mut transaction, campaign).await?;
        Ok(Some(OpenBoard {
            transaction,
            campaign,
            workspace,
            board,
        }))
    }

    /// As it is now, without waiting for anyone. Empty for a campaign that is gone.
    pub async fn board(&self, campaign: CampaignId) -> Result<Board> {
        let mut connection = self.pool.acquire().await?;
        stored(&mut connection, Uuid::from_u128(campaign.0)).await
    }

    /// The newest changes of one person, and of an AI for them, oldest first.
    pub async fn records_of(&self, campaign: CampaignId, user: UserId) -> Result<Vec<OpRecord>> {
        let mut connection = self.pool.acquire().await?;
        records_of(&mut connection, Uuid::from_u128(campaign.0), user).await
    }

    /// Every change of a board, oldest first.
    pub async fn records(&self, campaign: CampaignId) -> Result<Vec<OpRecord>> {
        let mut connection = self.pool.acquire().await?;
        all_records(&mut connection, Uuid::from_u128(campaign.0)).await
    }

    /// The emails of everyone who can edit in this campaign's project, and of those who once
    /// changed its board or said something about it.
    pub async fn people_of(&self, campaign: CampaignId) -> Result<BTreeMap<UserId, String>> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, email FROM users WHERE id IN (
                 SELECT r.user_id FROM campaigns c
                 JOIN workspace_roles r ON r.workspace_id = c.workspace_id
                 WHERE c.id = $1 AND r.role <> 'view'
                 UNION
                 SELECT r.user_id FROM campaigns c
                 JOIN project_roles r ON r.project_id = c.project_id
                 WHERE c.id = $1 AND r.role <> 'view'
                 UNION
                 SELECT user_id FROM board_records WHERE campaign_id = $1
                 UNION
                 SELECT user_id FROM messages WHERE campaign_id = $1
             )",
        )
        .bind(Uuid::from_u128(campaign.0))
        .fetch_all(&self.pool)
        .await?;
        let people = rows.into_iter();
        Ok(people
            .map(|(id, email)| (UserId(id.as_u128()), email))
            .collect())
    }

    /// Whether all of these are in this campaign.
    pub async fn are_in_campaign(
        &self,
        campaign: CampaignId,
        runs: impl IntoIterator<Item = RunId>,
        files: impl IntoIterator<Item = FileId>,
    ) -> Result<bool> {
        let runs: Vec<Uuid> = runs.into_iter().map(|id| Uuid::from_u128(id.0)).collect();
        let files: Vec<Uuid> = files.into_iter().map(|id| Uuid::from_u128(id.0)).collect();
        let all = sqlx::query_scalar(
            "SELECT NOT EXISTS (
                 SELECT FROM unnest($2::uuid[]) AS named(id)
                 WHERE id NOT IN (SELECT id FROM runs WHERE campaign_id = $1)
             ) AND NOT EXISTS (
                 SELECT FROM unnest($3::uuid[]) AS named(id)
                 WHERE id NOT IN (
                     SELECT f.id FROM files f JOIN runs r ON r.id = f.run_id
                     WHERE r.campaign_id = $1
                 )
             )",
        )
        .bind(Uuid::from_u128(campaign.0))
        .bind(runs)
        .bind(files)
        .fetch_one(&self.pool)
        .await?;
        Ok(all)
    }
}

impl OpenBoard {
    /// The last position of a batch that was already stored, and the person behind it.
    pub async fn batch(&mut self, batch: BatchId) -> Result<Option<(u64, Option<UserId>)>> {
        let row: Option<(i64, Option<Uuid>)> = sqlx::query_as(
            "SELECT seq, user_id FROM board_records
             WHERE campaign_id = $1 AND batch_id = $2 ORDER BY seq DESC LIMIT 1",
        )
        .bind(self.campaign)
        .bind(Uuid::from_u128(batch.0))
        .fetch_optional(&mut *self.transaction)
        .await?;
        row.map(|(seq, user)| {
            let seq = u64::try_from(seq).map_err(|_| damaged("position"))?;
            Ok((seq, user.map(|user| UserId(user.as_u128()))))
        })
        .transpose()
    }

    /// The newest changes of one person, and of an AI for them, oldest first.
    pub async fn records_of(&mut self, user: UserId) -> Result<Vec<OpRecord>> {
        records_of(&mut self.transaction, self.campaign, user).await
    }

    /// Every change of the board, oldest first.
    pub async fn records(&mut self) -> Result<Vec<OpRecord>> {
        all_records(&mut self.transaction, self.campaign).await
    }

    /// The records of a batch and every one after it.
    pub async fn records_from(&mut self, batch: BatchId) -> Result<Vec<OpRecord>> {
        let records: Vec<String> = sqlx::query_scalar(
            "SELECT record::text FROM board_records WHERE campaign_id = $1 AND seq >= (
                 SELECT min(seq) FROM board_records WHERE campaign_id = $1 AND batch_id = $2
             ) ORDER BY seq",
        )
        .bind(self.campaign)
        .bind(Uuid::from_u128(batch.0))
        .fetch_all(&mut *self.transaction)
        .await?;
        read_records(&records)
    }

    /// Stores the board and the records that led to it, and lets the next change in. It asks for
    /// the analysis of each run in which other time is left out now.
    pub async fn save(mut self, board: &Board, records: &[OpRecord]) -> Result<()> {
        let mut positions = Vec::new();
        let mut batches = Vec::new();
        let mut users = Vec::new();
        let mut texts = Vec::new();
        for record in records {
            positions.push(position(record.seq.0)?);
            batches.push(Uuid::from_u128(record.batch.0));
            users.push(record.actor.user().map(|user| Uuid::from_u128(user.0)));
            texts.push(write_record(record).map_err(|_| damaged("change"))?);
        }
        sqlx::query(
            "INSERT INTO board_records (campaign_id, workspace_id, seq, batch_id, user_id, record)
             SELECT $1, $2, seq, batch, person, record::json
             FROM unnest($3::bigint[], $4::uuid[], $5::uuid[], $6::text[])
                 AS new(seq, batch, person, record)",
        )
        .bind(self.campaign)
        .bind(self.workspace)
        .bind(positions)
        .bind(batches)
        .bind(users)
        .bind(texts)
        .execute(&mut *self.transaction)
        .await?;
        sqlx::query(
            "INSERT INTO boards (campaign_id, workspace_id, seq, format, board)
             VALUES ($1, $2, $3, $4, $5::json)
             ON CONFLICT (campaign_id) DO UPDATE SET seq = $3, format = $4, board = $5::json",
        )
        .bind(self.campaign)
        .bind(self.workspace)
        .bind(position(board.seq().0)?)
        .bind(i32::try_from(FORMAT).map_err(|_| damaged("format"))?)
        .bind(serde_json::to_string(board).map_err(|_| damaged("board"))?)
        .execute(&mut *self.transaction)
        .await?;
        let (before, now) = (self.board.left_out(), board.left_out());
        let runs: BTreeSet<RunId> = before.keys().chain(now.keys()).copied().collect();
        let runs = runs.into_iter();
        let changed = runs.filter(|run| before.get(run) != now.get(run));
        let changed: Vec<Uuid> = changed.map(|run| Uuid::from_u128(run.0)).collect();
        if !changed.is_empty() {
            ask_from_rows(&mut self.transaction, &changed).await?;
        }
        let seq = position(board.seq().0)?;
        tell(&mut self.transaction, self.campaign, Some(seq)).await?;
        self.transaction.commit().await?;
        Ok(())
    }
}
