//! Writing the report, the report as a file, and what to know before it goes to a client.

use std::collections::BTreeSet;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use redthread_core::{
    BatchId, CampaignId, NodeId, ParagraphId, ReportVersion, RunId, ScenarioPoint, Section,
    TimeWindow,
};
use redthread_service::{AuthContext, ReportFormat, ServiceError, Wording};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::board::Changed;
use crate::error::ApiError;
use crate::files::attachment;
use crate::handlers::{Body, Result, id, read};

#[derive(Deserialize, TS)]
pub(crate) struct ReportChoices {
    #[ts(type = "\"internal\" | \"client\"")]
    version: ReportVersion,
    /// Their IDs with commas between them. Without it, every run.
    #[ts(optional)]
    runs: Option<String>,
    /// Of whoever asks, for example `Europe/Zurich`.
    timezone: String,
}

type Choices = std::result::Result<Query<ReportChoices>, QueryRejection>;

pub(crate) async fn markdown(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    choices: Choices,
) -> Result<Response> {
    file(&state, &context, &campaign, choices, ReportFormat::Markdown).await
}

pub(crate) async fn slides(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    choices: Choices,
) -> Result<Response> {
    file(
        &state,
        &context,
        &campaign,
        choices,
        ReportFormat::PowerPoint,
    )
    .await
}

async fn file(
    state: &AppState,
    context: &AuthContext,
    campaign: &str,
    choices: Choices,
    format: ReportFormat,
) -> Result<Response> {
    let kind = match format {
        ReportFormat::Markdown => "text/markdown; charset=utf-8",
        ReportFormat::PowerPoint => {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        }
    };
    let campaign: CampaignId = id(campaign)?;
    // The reason can quote what was sent, so it is dropped.
    let Query(choices) = choices.map_err(|_| ApiError::BadRequest)?;
    let runs = choices.runs.as_deref().map(|runs| {
        let ids = runs.split(',').filter(|it| !it.is_empty());
        ids.map(id).collect::<Result<BTreeSet<RunId>>>()
    });
    let runs = runs.transpose().map_err(|_| ApiError::BadRequest)?;
    let words = state.web.text.report_words()?;
    let (what, timezone) = ((choices.version, format), &choices.timezone);
    let file = state
        .service
        .report_file(context, campaign, what, runs.as_ref(), timezone, &words)
        .await?;
    let disposition = HeaderValue::from_str(&attachment(&file.name))
        .map_err(|_| ServiceError::Internal("a file name can't be put in a header"))?;
    let headers = [
        (header::CONTENT_DISPOSITION, disposition),
        (header::CONTENT_TYPE, HeaderValue::from_static(kind)),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
    ];
    Ok((headers, file.bytes).into_response())
}

#[derive(Deserialize, TS)]
pub(crate) struct WriteReport {
    /// Made by the browser. Sent again after a lost answer, it is done once.
    #[ts(type = "string")]
    batch: BatchId,
    #[ts(type = "\"internal\" | \"client\"")]
    version: ReportVersion,
    /// Of whoever asks. It counts the first time, and the campaign keeps it.
    timezone: String,
}

/// Both "Write report" and "Update".
pub(crate) async fn write(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<WriteReport>,
) -> Result<Json<Changed>> {
    let campaign: CampaignId = id(&campaign)?;
    let WriteReport {
        batch,
        version,
        timezone,
    } = read(body)?;
    let words = state.web.text.report_words()?;
    let seq = state
        .service
        .write_report(&context, campaign, batch, version, &timezone, &words)
        .await?;
    Ok(Json(Changed { seq }))
}

#[derive(Deserialize, TS)]
pub(crate) struct WhichReport {
    #[ts(type = "\"internal\" | \"client\"")]
    version: ReportVersion,
}

/// One version of the report as it is stored. Without sections, it isn't written yet.
#[derive(Serialize, TS)]
pub(crate) struct ReportPage {
    title: String,
    /// The few numbers that say the most.
    stats: Vec<ReportStat>,
    sections: Vec<ReportSection>,
    /// Those that it covers.
    runs: Vec<ReportedRun>,
    /// The names of those that came since.
    new_runs: Vec<String>,
    /// How many sentences an update would write.
    updates: usize,
    /// Limits that are broken and that no finding is about.
    without_cause: Vec<LimitWithoutCause>,
    /// What our version has and the client's doesn't. Empty in ours.
    hidden: Vec<HiddenPart>,
}

/// A finding or a recommendation.
#[derive(Serialize, TS)]
pub(crate) struct HiddenPart {
    #[ts(type = "import(\"./board/Section\").Section")]
    place: Section,
    name: String,
}

#[derive(Serialize, TS)]
pub(crate) struct ReportedRun {
    #[ts(type = "string")]
    id: RunId,
    name: String,
    /// `None` when nothing ran.
    #[ts(type = "import(\"./analysis/TimeWindow\").TimeWindow | null")]
    window: Option<TimeWindow>,
    /// The most at one time. 0 when the results don't say.
    #[ts(type = "number")]
    users: u64,
    /// How many requests and user actions broke a limit. `None` without limits, and when it can't
    /// be judged.
    over: Option<usize>,
    /// There are limits, but nobody can say whether they were met.
    cannot_be_judged: bool,
    /// Not in any number, because a confirmed card says so.
    #[ts(type = "Array<import(\"./analysis/TimeWindow\").TimeWindow>")]
    left_out: Vec<TimeWindow>,
    lines: Vec<ReportLines>,
}

/// What a chart draws.
#[derive(Serialize, TS)]
pub(crate) struct ReportLines {
    /// `None` for the whole run.
    scenario: Option<String>,
    #[ts(type = "Array<import(\"./analysis/ScenarioPoint\").ScenarioPoint>")]
    points: Vec<ScenarioPoint>,
}

#[derive(Serialize, TS)]
pub(crate) struct ReportStat {
    value: String,
    name: String,
}

/// The same words and numbers as in the file.
#[derive(Serialize, TS)]
pub(crate) struct ReportTable {
    /// The first one names the rows.
    columns: Vec<String>,
    rows: Vec<Vec<ReportCell>>,
    note: Option<String>,
}

#[derive(Serialize, TS)]
pub(crate) struct ReportCell {
    text: String,
    /// It breaks a limit.
    over: bool,
}

impl From<redthread_service::Table> for ReportTable {
    fn from(table: redthread_service::Table) -> Self {
        let rows = table.rows.into_iter().map(|row| {
            let cells = row.into_iter().map(|it| ReportCell {
                text: it.text,
                over: it.is_over,
            });
            cells.collect()
        });
        Self {
            columns: table.columns.into_iter().map(|it| it.name).collect(),
            rows: rows.collect(),
            note: table.note,
        }
    }
}

#[derive(Serialize, TS)]
pub(crate) struct LimitWithoutCause {
    /// Of the request or user action.
    name: String,
    /// The symptom that shows it.
    #[ts(type = "string | null")]
    card: Option<NodeId>,
}

#[derive(Serialize, TS)]
pub(crate) struct ReportSection {
    #[ts(type = "import(\"./board/Section\").Section")]
    place: Section,
    heading: String,
    sentences: Vec<ReportSentence>,
    tables: Vec<ReportTable>,
}

#[derive(Serialize, TS)]
pub(crate) struct ReportSentence {
    #[ts(type = "string")]
    id: ParagraphId,
    /// Empty for what only a person can say.
    text: String,
    #[ts(type = "Array<string>")]
    rests_on: BTreeSet<NodeId>,
    /// By a person, so an update leaves it alone.
    edited: bool,
    /// What the writer would say now, when that is something else than back then.
    instead: Option<String>,
}

impl From<redthread_service::StoredReport> for ReportPage {
    fn from(report: redthread_service::StoredReport) -> Self {
        let sections = report.sections.into_iter().map(|it| ReportSection {
            place: it.place,
            heading: it.heading,
            tables: it.tables.into_iter().map(ReportTable::from).collect(),
            sentences: it
                .sentences
                .into_iter()
                .map(|it| ReportSentence {
                    id: it.id,
                    text: it.text,
                    rests_on: it.rests_on,
                    edited: it.is_edited,
                    instead: it.instead,
                })
                .collect(),
        });
        let runs = report.runs.into_iter().map(|it| ReportedRun {
            id: it.id,
            name: it.name,
            window: it.window,
            users: it.users,
            over: it.over,
            cannot_be_judged: it.cannot_be_judged,
            left_out: it.left_out,
            lines: it
                .lines
                .into_iter()
                .map(|it| ReportLines {
                    scenario: it.scenario,
                    points: it.points,
                })
                .collect(),
        });
        let without_cause = report.without_cause.into_iter();
        let without_cause = without_cause.map(|it| LimitWithoutCause {
            name: it.name,
            card: it.card,
        });
        let hidden = report.hidden.into_iter().map(|it| HiddenPart {
            place: it.place,
            name: it.name,
        });
        let stats = report.stats.into_iter().map(|it| ReportStat {
            value: it.value,
            name: it.name,
        });
        Self {
            title: report.title,
            stats: stats.collect(),
            sections: sections.collect(),
            runs: runs.collect(),
            new_runs: report.new_runs,
            updates: report.updates,
            without_cause: without_cause.collect(),
            hidden: hidden.collect(),
        }
    }
}

pub(crate) async fn page(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    which: std::result::Result<Query<WhichReport>, QueryRejection>,
) -> Result<Json<ReportPage>> {
    let campaign: CampaignId = id(&campaign)?;
    let Query(WhichReport { version }) = which.map_err(|_| ApiError::BadRequest)?;
    let words = state.web.text.report_words()?;
    let report = state
        .service
        .report(&context, campaign, version, &words)
        .await?;
    Ok(Json(report.into()))
}

/// What a person does with a sentence.
#[derive(Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum SentenceWording {
    Own {
        text: String,
    },
    /// Back to what the writer says.
    Written,
    /// As it is, although the writer would say something else now.
    StillTrue,
}

#[derive(Deserialize, TS)]
pub(crate) struct WordSentence {
    /// Made by the browser. Sent again after a lost answer, it is done once.
    #[ts(type = "string")]
    batch: BatchId,
    #[ts(type = "\"internal\" | \"client\"")]
    version: ReportVersion,
    wording: SentenceWording,
}

pub(crate) async fn word(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path((campaign, sentence)): Path<(String, String)>,
    body: Body<WordSentence>,
) -> Result<Json<Changed>> {
    let (campaign, sentence): (CampaignId, ParagraphId) = (id(&campaign)?, id(&sentence)?);
    let WordSentence {
        batch,
        version,
        wording,
    } = read(body)?;
    let wording = match wording {
        SentenceWording::Own { text } => Wording::Own(text),
        SentenceWording::Written => Wording::Written,
        SentenceWording::StillTrue => Wording::StillTrue,
    };
    let words = state.web.text.report_words()?;
    let seq = state
        .service
        .word_paragraphs(
            &context,
            campaign,
            batch,
            version,
            vec![(sentence, wording)],
            &words,
        )
        .await?;
    Ok(Json(Changed { seq }))
}

/// What the file for the client leaves without a reason.
#[derive(Serialize, TS)]
pub(crate) struct Unexplained {
    causes: usize,
    limits: usize,
    /// Runs that are in no file, because they have no current results.
    waiting: usize,
    /// Those that a file can have.
    runs: Vec<FileRun>,
}

#[derive(Serialize, TS)]
pub(crate) struct FileRun {
    #[ts(type = "string")]
    id: RunId,
    name: Option<String>,
    /// Its place in the campaign, for one without a name.
    number: i32,
    /// The versions in which it is over a limit, has a finding or is the baseline.
    #[ts(type = "(\"internal\" | \"client\")[]")]
    matters_to: BTreeSet<ReportVersion>,
}

pub(crate) async fn unexplained(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
) -> Result<Json<Unexplained>> {
    let campaign: CampaignId = id(&campaign)?;
    let found = state.service.unexplained(&context, campaign).await?;
    Ok(Json(Unexplained {
        causes: found.causes,
        limits: found.limits,
        waiting: found.waiting,
        runs: found
            .runs
            .into_iter()
            .map(|it| FileRun {
                id: it.id,
                name: it.name,
                number: it.number,
                matters_to: it.matters_to,
            })
            .collect(),
    }))
}
