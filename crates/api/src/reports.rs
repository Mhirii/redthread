//! Writing the report, the report as a file, and what to know before it goes to a client.

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use redthread_core::{BatchId, CampaignId, ReportVersion};
use redthread_service::{AuthContext, ServiceError};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::board::Changed;
use crate::error::ApiError;
use crate::files::attachment;
use crate::handlers::{Body, Result, id, read};

#[derive(Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReportRuns {
    Every,
    WhatMatters,
}

#[derive(Deserialize, TS)]
pub(crate) struct ReportChoices {
    #[ts(type = "\"internal\" | \"client\"")]
    version: ReportVersion,
    runs: ReportRuns,
    /// Of whoever asks, for example `Europe/Zurich`.
    timezone: String,
}

pub(crate) async fn file(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    choices: std::result::Result<Query<ReportChoices>, QueryRejection>,
) -> Result<Response> {
    let campaign: CampaignId = id(&campaign)?;
    // The reason can quote what was sent, so it is dropped.
    let Query(choices) = choices.map_err(|_| ApiError::BadRequest)?;
    let runs = match choices.runs {
        ReportRuns::Every => redthread_service::ReportRuns::Every,
        ReportRuns::WhatMatters => redthread_service::ReportRuns::WhatMatters,
    };
    let words = state.web.text.report_words()?;
    let (version, timezone) = (choices.version, &choices.timezone);
    let file = state
        .service
        .report_file(&context, campaign, version, runs, timezone, &words)
        .await?;
    let disposition = HeaderValue::from_str(&attachment(&file.name))
        .map_err(|_| ServiceError::Internal("a file name can't be put in a header"))?;
    let headers = [
        (header::CONTENT_DISPOSITION, disposition),
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/markdown; charset=utf-8"),
        ),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
    ];
    Ok((headers, file.text).into_response())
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

/// What the file for the client leaves without a reason.
#[derive(Serialize, TS)]
pub(crate) struct Unexplained {
    causes: usize,
    limits: usize,
    /// Runs that are in no file, because they have no current results.
    waiting: usize,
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
    }))
}
