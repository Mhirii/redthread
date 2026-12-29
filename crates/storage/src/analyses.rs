//! The analysis of a run: whether it is up to date, and where its rows and its result are.

use jiff::SignedDuration;
use redthread_core::{
    CampaignId, MovedEdges, Phase, ProjectId, ReadingState, RunId, Slas, TimeWindow, Timestamp,
};
use sqlx::PgConnection;
use sqlx::types::{Json, JsonValue};
use uuid::Uuid;

use crate::board;
use crate::corrections::{Corrections, corrections};
use crate::files::broken;
use crate::live::tell;
use crate::phases::{StoredEdges, edges_of, files_of_run};
use crate::scripts::{MatchingFile, project_of, usable_files};
use crate::{Result, Store, queue};

/// One attempt at the analysis of a run. The version says for which files, corrections
/// and limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnalysisId {
    pub run: RunId,
    pub version: i32,
}

#[derive(Debug)]
pub struct Analysis {
    pub id: AnalysisId,
    pub keys: AnalysisKeys,
    /// This one included. More than allowed when it was given up.
    pub starts: i32,
    /// The ones that were read and count, in the order of their upload.
    pub files: Vec<MatchingFile>,
    pub corrections: Corrections,
    /// Whether the scripts among the files can be used.
    pub has_script: bool,
    /// The last upload that an earlier start began, by key and ID. When its worker died, its parts
    /// are still in S3.
    pub last_upload: Option<(String, String)>,
    /// Those of an earlier version, when nothing they depend on changed since.
    pub stored: Option<StoredRows>,
    /// The limits of the campaign, once a person confirmed them.
    pub slas: Option<Slas>,
    /// `None` when this run is the baseline, or there is none with figures.
    pub baseline: Option<Baseline>,
    /// `None` when nobody moved any.
    pub edges: Option<StoredEdges>,
    /// The time that the board of this version leaves out, as the cards say it. A change of it is a
    /// new version, so a result that was made with another one comes too late.
    pub left_out: Vec<TimeWindow>,
}

/// The run that the others of its campaign are compared with.
#[derive(Debug)]
pub struct Baseline {
    pub run: RunId,
    /// As its last analysis gave it.
    pub summary: JsonValue,
}

/// What an attempt found.
#[derive(Clone, Copy, Debug)]
pub struct FinishedAnalysis<'a> {
    pub keys: &'a AnalysisKeys,
    /// The version of our calculation.
    pub calculation: i32,
    /// What other runs are compared with. Only `service` knows what is in it.
    pub summary: &'a JsonValue,
    /// The phases without what a person moved.
    pub guess: &'a [Phase],
}

#[derive(Debug)]
pub struct StoredRows {
    /// Where they are, and where the result of the new version goes.
    pub keys: AnalysisKeys,
    /// The version of our calculation that wrote them.
    pub calculation: i32,
}

/// Where one version is in S3. A second start of it writes to the same places. The result can be
/// newer than the rows it was made from.
#[derive(Clone, Debug)]
pub struct AnalysisKeys {
    folder: String,
    pub rows: String,
    pub needs: String,
    pub counts: String,
    /// The [`Cascades`](redthread_core::Cascades). Working them out takes the results themselves.
    pub cascades: String,
    pub result: String,
}

impl AnalysisKeys {
    fn new(project: ProjectId, id: AnalysisId) -> Self {
        let AnalysisId { run, version } = id;
        Self::in_folder(
            format!("{project}/rows/{run}/{version}"),
            format!("{project}/analyses/{run}/{version}"),
        )
    }

    fn in_folder(folder: String, result: String) -> Self {
        Self {
            rows: format!("{folder}/rows"),
            needs: format!("{folder}/needs"),
            counts: format!("{folder}/counts"),
            cascades: format!("{folder}/cascades"),
            result,
            folder,
        }
    }

    fn all(&self) -> Vec<String> {
        let Self {
            folder: _,
            rows,
            needs,
            counts,
            cascades,
            result,
        } = self;
        [rows, needs, counts, cascades, result]
            .map(String::clone)
            .into()
    }
}

#[derive(Debug)]
pub struct AnalysisState {
    pub state: ReadingState,
    pub object_key: Option<String>,
    /// The edges that a person moved for the files and settings there are now.
    pub edges: Option<Vec<Timestamp>>,
}

/// Whether nothing is being read or matched for a run, and no person has to choose between two
/// scripts. It takes the column with the run.
macro_rules! nothing_before {
    ($run:literal) => {
        concat!(
            "NOT EXISTS (SELECT FROM files WHERE files.run_id = ",
            $run,
            " AND files.state = 'uploaded' AND NOT files.left_out
                 AND files.kind IN ('jtl', 'jmx') AND files.reading IN ('waiting', 'reading'))
             AND NOT EXISTS (SELECT FROM script_results WHERE script_results.run_id = ",
            $run,
            " AND (script_results.state IN ('waiting', 'reading')
                     OR script_results.state = 'refused'
                         AND script_results.refusal->>'code' = 'choose_main'))"
        )
    };
}

/// Asks for the analysis of a run again, once the transaction is committed. The rows are written
/// again too. Without results there is nothing to ask. Those that aren't read yet count too, so
/// that of two files that finish at the same moment, the second one finds the row of the first.
pub(crate) async fn ask_analysis(connection: &mut PgConnection, run: Uuid) -> Result<()> {
    let version: Option<i32> = sqlx::query_scalar(
        "INSERT INTO analyses (run_id, workspace_id)
         SELECT id, workspace_id FROM runs WHERE id = $1 AND (
             EXISTS (SELECT FROM files
                 WHERE run_id = $1 AND kind = 'jtl' AND state = 'uploaded')
             OR EXISTS (SELECT FROM analyses WHERE run_id = $1))
         ON CONFLICT (run_id) DO UPDATE
             SET version = analyses.version + 1, state = 'waiting', starts = 0
         RETURNING version",
    )
    .bind(run)
    .fetch_optional(&mut *connection)
    .await?;
    if let Some(version) = version {
        let run = RunId(run.as_u128());
        let id = AnalysisId { run, version };
        queue::add_analysis(connection, id, SignedDuration::ZERO).await?;
    }
    Ok(())
}

/// Asks for every analysis of a campaign again, after its limits or its baseline changed. The rows
/// stay as they are. Runs without results that can be read have nothing to compare. The caller
/// holds the campaign's row, or two at once could wait for each other.
pub(crate) async fn ask_campaign(
    connection: &mut PgConnection,
    campaign: Uuid,
    but: Option<Uuid>,
) -> Result<()> {
    let runs: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM runs WHERE campaign_id = $1 AND id IS DISTINCT FROM $2")
            .bind(campaign)
            .bind(but)
            .fetch_all(&mut *connection)
            .await?;
    ask_from_rows(connection, &runs).await
}

/// Asks for the analysis of these runs again, after something changed that their rows don't depend
/// on. Runs without results that can be read are left out.
pub(crate) async fn ask_from_rows(connection: &mut PgConnection, runs: &[Uuid]) -> Result<()> {
    // All of them before the first job: who holds one of these rows may wait for the queue.
    let asked: Vec<(Uuid, i32)> = sqlx::query_as(
        "UPDATE analyses SET version = version + 1, state = 'waiting', starts = 0,
             rows_version = CASE WHEN rows_version = version THEN version + 1 END
         WHERE state <> 'refused' AND run_id = ANY($1)
         RETURNING run_id, version",
    )
    .bind(runs)
    .fetch_all(&mut *connection)
    .await?;
    for (run, version) in asked {
        let run = RunId(run.as_u128());
        let id = AnalysisId { run, version };
        queue::add_analysis(connection, id, SignedDuration::ZERO).await?;
    }
    Ok(())
}

/// Takes the row of a run's campaign until the end of the transaction, so that neither its limits
/// nor its baseline change meanwhile. `None` when the run is gone.
pub(crate) async fn lock_campaign(
    connection: &mut PgConnection,
    run: Uuid,
) -> Result<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM campaigns
         WHERE id = (SELECT campaign_id FROM runs WHERE id = $1) FOR NO KEY UPDATE",
    )
    .bind(run)
    .fetch_optional(connection)
    .await?)
}

/// The run that the others of a campaign are compared with, also before it has figures.
pub(crate) async fn baseline_of(
    connection: &mut PgConnection,
    campaign: Uuid,
) -> Result<Option<Uuid>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM runs WHERE campaign_id = $1 AND kind = 'baseline'
         ORDER BY number LIMIT 1",
    )
    .bind(campaign)
    .fetch_optional(connection)
    .await?)
}

impl Store {
    /// Asks again for each result of an older version of our calculation, and for the runs with
    /// results that were read and never analyzed, because an older worker didn't ask. One that
    /// failed is left alone. Baselines come first, because their new figures ask for the other runs
    /// again. Returns how many there were.
    pub async fn ask_missing_analyses(&self, calculation: i32) -> Result<usize> {
        let found: Vec<(Uuid, bool)> = sqlx::query_as(concat!(
            "SELECT runs.id, analyses.state IS NOT DISTINCT FROM 'waiting'
             FROM runs LEFT JOIN analyses ON analyses.run_id = runs.id
             WHERE analyses.state = 'read' AND analyses.calculation < $1
                 OR (analyses.run_id IS NULL OR analyses.state = 'waiting')
                     AND EXISTS (SELECT FROM files WHERE files.run_id = runs.id
                         AND files.kind = 'jtl' AND files.state = 'uploaded'
                         AND files.reading = 'read' AND NOT files.left_out)
                     AND ",
            nothing_before!("runs.id"),
            " ORDER BY runs.kind IS NOT DISTINCT FROM 'baseline' DESC"
        ))
        .bind(calculation)
        .fetch_all(&self.pool)
        .await?;
        let mut asked = 0;
        for (run, waits) in found {
            let mut transaction = self.pool.begin().await?;
            // Its turn comes by itself.
            if waits && queue::has_analysis(&mut transaction, RunId(run.as_u128())).await? {
                continue;
            }
            ask_analysis(&mut transaction, run).await?;
            transaction.commit().await?;
            asked += 1;
        }
        Ok(asked)
    }

    /// Counts the start and returns what to analyze. `None` when there is nothing to do: something
    /// changed since, or a file is still being read or matched, and that asks again when it is
    /// done. It also waits until a person chose between two scripts. After `most` starts, it is
    /// marked as failed instead, and has one start too many.
    pub async fn begin_analysis(&self, id: AnalysisId, most: i32) -> Result<Option<Analysis>> {
        let run = Uuid::from_u128(id.run.0);
        let mut transaction = self.pool.begin().await?;
        // Before the version, and locked until the end, so that these are the limits, the baseline
        // and the board of that version. Whoever changes them also takes the campaign first.
        let campaign: Option<(Uuid, Option<Json<Slas>>)> = sqlx::query_as(
            "SELECT id, CASE WHEN slas_confirmed THEN slas END FROM campaigns
             WHERE id = (SELECT campaign_id FROM runs WHERE id = $1) FOR SHARE",
        )
        .bind(run)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((campaign, slas)) = campaign else {
            return Ok(None);
        };
        let starts: Option<i32> = sqlx::query_scalar(concat!(
            "UPDATE analyses SET
                 state = CASE WHEN starts >= $3 THEN 'failed' ELSE 'reading' END,
                 starts = starts + 1
             WHERE run_id = $1 AND version = $2 AND state IN ('waiting', 'reading') AND ",
            nothing_before!("analyses.run_id"),
            " RETURNING starts"
        ))
        .bind(run)
        .bind(id.version)
        .bind(most)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(starts) = starts else {
            return Ok(None);
        };
        let keys = AnalysisKeys::new(project_of(&mut transaction, run).await?, id);
        // Noted before anything is there, so that nothing is left when this worker dies.
        sqlx::query(
            "UPDATE analyses SET written = ARRAY(SELECT DISTINCT unnest(written || $2))
             WHERE run_id = $1",
        )
        .bind(run)
        .bind(keys.all())
        .execute(&mut *transaction)
        .await?;
        let last_upload = sqlx::query_as(
            "SELECT upload_key, upload_id FROM analyses
             WHERE run_id = $1 AND upload_id IS NOT NULL",
        )
        .bind(run)
        .fetch_optional(&mut *transaction)
        .await?;
        let stored: Option<(String, i32)> = sqlx::query_as(
            "SELECT rows_key, calculation FROM analyses
             WHERE run_id = $1 AND rows_version = version
                 AND rows_key IS NOT NULL AND calculation IS NOT NULL",
        )
        .bind(run)
        .fetch_optional(&mut *transaction)
        .await?;
        let stored = stored.map(|(folder, calculation)| StoredRows {
            keys: AnalysisKeys::in_folder(folder, keys.result.clone()),
            calculation,
        });
        let files = usable_files(&mut transaction, run).await?;
        let corrections = corrections(&mut transaction, run).await?;
        let edges = edges_of(&mut transaction, run).await?;
        let has_script = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM script_results WHERE run_id = $1 AND state = 'read')",
        )
        .bind(run)
        .fetch_one(&mut *transaction)
        .await?;
        let baseline: Option<(Uuid, Json<JsonValue>)> =
            match baseline_of(&mut transaction, campaign).await? {
                Some(baseline) if baseline != run => {
                    sqlx::query_as(
                        "SELECT run_id, summary FROM analyses
                         WHERE run_id = $1 AND summary IS NOT NULL",
                    )
                    .bind(baseline)
                    .fetch_optional(&mut *transaction)
                    .await?
                }
                _ => None,
            };
        let board = board::stored(&mut transaction, campaign).await?;
        let left_out = board.left_out().remove(&id.run).unwrap_or_default();
        transaction.commit().await?;
        Ok(Some(Analysis {
            id,
            keys,
            starts,
            files,
            corrections,
            has_script,
            last_upload,
            stored,
            slas: slas.map(|slas| slas.0),
            baseline: baseline.map(|(run, summary)| Baseline {
                run: RunId(run.as_u128()),
                summary: summary.0,
            }),
            edges,
            left_out: left_out.into_iter().collect(),
        }))
    }

    /// Notes an upload before its first part is sent.
    pub async fn note_analysis_upload(
        &self,
        id: AnalysisId,
        key: &str,
        upload: &str,
    ) -> Result<()> {
        sqlx::query(
            "UPDATE analyses SET upload_key = $3, upload_id = $4
             WHERE run_id = $1 AND version = $2",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .bind(key)
        .bind(upload)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// False when it was asked for again since.
    pub async fn analysis_is_wanted(&self, id: AnalysisId) -> Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM analyses
             WHERE run_id = $1 AND version = $2 AND state = 'reading')",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Hands it back because this worker stops. The start doesn't count.
    pub async fn hand_back_analysis(&self, id: AnalysisId) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        let done = sqlx::query(
            "UPDATE analyses SET state = 'waiting', starts = starts - 1
             WHERE run_id = $1 AND version = $2 AND state = 'reading'",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .execute(&mut *transaction)
        .await?;
        if done.rows_affected() == 1 {
            queue::add_analysis(&mut transaction, id, SignedDuration::ZERO).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Notes that it failed on our side. It is tried again after `wait`, or never.
    pub async fn fail_analysis(&self, id: AnalysisId, wait: Option<SignedDuration>) -> Result<()> {
        let mut transaction = self.pool.begin().await?;
        let state = if wait.is_some() {
            ReadingState::Waiting
        } else {
            ReadingState::Failed
        };
        let done = sqlx::query(
            "UPDATE analyses SET state = $3
             WHERE run_id = $1 AND version = $2 AND state = 'reading'",
        )
        .bind(Uuid::from_u128(id.run.0))
        .bind(id.version)
        .bind(state.as_str())
        .execute(&mut *transaction)
        .await?;
        if let Some(wait) = wait
            && done.rows_affected() == 1
        {
            queue::add_analysis(&mut transaction, id, wait).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    /// Notes that the rows and the result are stored. `None` when the run has no results that can
    /// be read. When it is the baseline and what the others are compared with changed, it asks for
    /// them again. Returns the objects that nothing needs any more: those of older versions, or its
    /// own when it came too late.
    pub async fn finish_analysis(
        &self,
        id: AnalysisId,
        done: Option<FinishedAnalysis<'_>>,
    ) -> Result<Vec<String>> {
        let run = Uuid::from_u128(id.run.0);
        let mut transaction = self.pool.begin().await?;
        let campaign = lock_campaign(&mut transaction, run).await?;
        let summary = done.map(|done| Json(done.summary));
        let before: Option<(Vec<String>, bool)> = sqlx::query_as(
            "SELECT written, summary IS DISTINCT FROM $3 FROM analyses
             WHERE run_id = $1 AND version = $2 AND state = 'reading' FOR UPDATE",
        )
        .bind(run)
        .bind(id.version)
        .bind(summary)
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((mut written, has_new_summary)) = before else {
            drop(transaction);
            return match done {
                Some(done) => self.unused_analysis(id, done.keys).await,
                None => Ok(Vec::new()),
            };
        };
        let (state, kept) = match done {
            Some(done) => (ReadingState::Read, done.keys.all()),
            None => (ReadingState::Refused, Vec::new()),
        };
        written.retain(|key| !kept.contains(key));
        sqlx::query(
            "UPDATE analyses SET state = $2, calculation = $3, rows_key = $4, object_key = $5,
                 written = $6, summary = $7, guess = $8, rows_version = version
             WHERE run_id = $1",
        )
        .bind(run)
        .bind(state.as_str())
        .bind(done.map(|done| done.calculation))
        .bind(done.map(|done| &done.keys.folder))
        .bind(done.map(|done| &done.keys.result))
        .bind(kept)
        .bind(summary)
        .bind(done.map(|done| Json(done.guess)))
        .execute(&mut *transaction)
        .await?;
        if has_new_summary
            && let Some(campaign) = campaign
            && baseline_of(&mut transaction, campaign).await? == Some(run)
        {
            ask_campaign(&mut transaction, campaign, Some(run)).await?;
        }
        if let Some(campaign) = campaign {
            // Its board can have something new to bring.
            tell(&mut transaction, campaign, None).await?;
        }
        transaction.commit().await?;
        Ok(written)
    }

    /// What an attempt that isn't wanted any more may have written for nothing. Another worker can
    /// have the same version, or have finished it, and then its objects are needed.
    pub async fn unused_analysis(
        &self,
        id: AnalysisId,
        keys: &AnalysisKeys,
    ) -> Result<Vec<String>> {
        let row: Option<(i32, Option<String>, Option<String>)> =
            sqlx::query_as("SELECT version, object_key, rows_key FROM analyses WHERE run_id = $1")
                .bind(Uuid::from_u128(id.run.0))
                .fetch_optional(&self.pool)
                .await?;
        Ok(match row {
            Some((version, result, _))
                if version == id.version || result.as_ref() == Some(&keys.result) =>
            {
                Vec::new()
            }
            // A newer result was made from the same rows.
            Some((_, _, Some(folder))) if folder == keys.folder => vec![keys.result.clone()],
            _ => keys.all(),
        })
    }

    /// `None` when the run has no results.
    pub async fn analysis_state(&self, run: RunId) -> Result<Option<AnalysisState>> {
        let row: Option<(String, Option<String>, Option<Json<MovedEdges>>)> =
            sqlx::query_as(concat!(
                "SELECT state, object_key,
                     (SELECT moved FROM phase_edges WHERE run_id = $1 AND made_for = ",
                files_of_run!(),
                ") FROM analyses WHERE run_id = $1"
            ))
            .bind(Uuid::from_u128(run.0))
            .fetch_optional(&self.pool)
            .await?;
        row.map(|(state, object_key, moved)| {
            Ok(AnalysisState {
                state: state.parse().map_err(|_| broken())?,
                object_key,
                edges: moved.map(|moved| moved.0.edges),
            })
        })
        .transpose()
    }
}

/// A run with results, for the history of its project.
pub struct PastRunRow {
    pub id: RunId,
    pub campaign: CampaignId,
    pub campaign_name: String,
    pub number: i32,
    pub name: Option<String>,
    /// `None` while it is analyzed, and when it couldn't be.
    pub summary: Option<JsonValue>,
}

impl Store {
    /// The newest runs of a project that have results, with what they are compared by.
    pub async fn past_runs(&self, project: ProjectId, most: i64) -> Result<Vec<PastRunRow>> {
        type Row = (Uuid, Uuid, String, i32, Option<String>, Option<JsonValue>);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT runs.id, campaigns.id, campaigns.name, runs.number, runs.name,
                 CASE WHEN analyses.state = 'read' THEN analyses.summary END
             FROM runs
             JOIN campaigns ON campaigns.id = runs.campaign_id
             JOIN analyses ON analyses.run_id = runs.id
             WHERE campaigns.project_id = $1 AND analyses.state <> 'refused'
             ORDER BY runs.created_at DESC LIMIT $2",
        )
        .bind(Uuid::from_u128(project.0))
        .bind(most)
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        let rows = rows.map(
            |(id, campaign, campaign_name, number, name, summary)| PastRunRow {
                id: RunId(id.as_u128()),
                campaign: CampaignId(campaign.as_u128()),
                campaign_name,
                number,
                name,
                summary,
            },
        );
        Ok(rows.collect())
    }

    /// Where the rows of the last result are. `None` when the run has none.
    pub async fn stored_rows(&self, run: RunId) -> Result<Option<AnalysisKeys>> {
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT rows_key, object_key FROM analyses
             WHERE run_id = $1 AND rows_key IS NOT NULL AND object_key IS NOT NULL",
        )
        .bind(Uuid::from_u128(run.0))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(folder, result)| AnalysisKeys::in_folder(folder, result)))
    }
}

/// Where the last result of a run is, and what it was worked out with.
#[derive(Debug, PartialEq, Eq)]
pub struct StoredResult {
    pub run: RunId,
    /// Of the newest analysis, also while it isn't finished.
    pub version: i32,
    /// False while the run is analyzed again.
    pub is_newest: bool,
    pub result: String,
    pub cascades: Option<String>,
    /// `None` without a script that can be used.
    pub script: Option<String>,
}

type ResultRow = (Uuid, i32, bool, String, Option<String>, Option<String>);

/// Those of a campaign, in the order of its runs.
pub(crate) async fn stored_results(
    connection: &mut PgConnection,
    campaign: CampaignId,
) -> Result<Vec<StoredResult>> {
    let rows: Vec<ResultRow> = sqlx::query_as(
        "SELECT runs.id, analyses.version, analyses.state = 'read', analyses.object_key,
             analyses.rows_key,
             CASE WHEN script_results.state = 'read' THEN script_results.object_key END
         FROM runs JOIN analyses ON analyses.run_id = runs.id
         LEFT JOIN script_results ON script_results.run_id = runs.id
         WHERE runs.campaign_id = $1 AND analyses.object_key IS NOT NULL
         ORDER BY runs.number",
    )
    .bind(Uuid::from_u128(campaign.0))
    .fetch_all(connection)
    .await?;
    let read = |(run, version, is_newest, result, folder, script): ResultRow| StoredResult {
        run: RunId(run.as_u128()),
        version,
        is_newest,
        cascades: folder.map(|folder| AnalysisKeys::in_folder(folder, String::new()).cascades),
        result,
        script,
    };
    Ok(rows.into_iter().map(read).collect())
}

impl Store {
    /// Those of a campaign, in the order of its runs.
    pub async fn stored_results(&self, campaign: CampaignId) -> Result<Vec<StoredResult>> {
        let mut connection = self.pool.acquire().await?;
        stored_results(&mut connection, campaign).await
    }
}
