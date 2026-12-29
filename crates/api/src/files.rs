//! Files of a run: uploading them in parts, and downloading them.

use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body as Stream, Bytes};
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use futures_util::StreamExt;
use futures_util::stream::try_unfold;
use redthread_core::{
    FileId, FileKind, PART_SIZE, ReadOutcome, ReadSettings, ReadingState, RunId, ScriptRefusal,
    TimeWindow, Timestamp,
};
use redthread_service::{AuthContext, Download, MOST_POINTS, ServiceError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::AppState;
use crate::campaigns::Run;
use crate::error::ApiError;
use crate::handlers::{Body, Result, id, read};

/// Parts held in memory at once, by one server. More wait for their turn.
pub(crate) const PARTS_AT_ONCE: usize = 8;
/// A sender that stays silent for this long is dropped.
const SILENCE: Duration = Duration::from_secs(60);

#[derive(Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunFileKind {
    Jtl,
    Jmx,
    Log,
    Metrics,
    Picture,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunFileState {
    /// Parts are still missing, or nobody asked to put them together.
    Uploading,
    /// For a worker.
    Waiting,
    Reading,
    Read,
    /// The file is the problem, and `outcome` says why.
    Refused,
    /// We are the problem. Saving the settings tries again.
    Failed,
}

impl From<ReadingState> for RunFileState {
    fn from(state: ReadingState) -> Self {
        match state {
            ReadingState::Waiting => Self::Waiting,
            ReadingState::Reading => Self::Reading,
            ReadingState::Read => Self::Read,
            ReadingState::Refused => Self::Refused,
            ReadingState::Failed => Self::Failed,
        }
    }
}

#[derive(Serialize, TS)]
pub(crate) struct RunFile {
    #[ts(type = "string")]
    id: FileId,
    #[ts(type = "string")]
    run: RunId,
    name: String,
    kind: RunFileKind,
    /// In bytes, as are the parts.
    #[ts(type = "number")]
    size: u64,
    /// The load generator it came from, when there are several.
    injector: Option<String>,
    state: RunFileState,
    /// Every part has this size, except the last.
    #[ts(type = "number")]
    part_size: u64,
    /// The numbers of the parts still to send. They start at 1.
    missing: Vec<u32>,
    /// How far reading it is.
    #[ts(type = "number")]
    bytes_read: u64,
    #[ts(type = "import(\"./reading/ReadSettings\").ReadSettings")]
    settings: ReadSettings,
    /// It stays stored, and counts for nothing.
    left_out: bool,
    /// Chosen by a person, when no script includes all the others.
    main_script: bool,
    /// Once it is read or refused.
    #[ts(type = "import(\"./reading/ReadOutcome\").ReadOutcome | null")]
    outcome: Option<ReadOutcome>,
}

impl From<FileKind> for RunFileKind {
    fn from(kind: FileKind) -> Self {
        match kind {
            FileKind::Jtl => Self::Jtl,
            FileKind::Jmx => Self::Jmx,
            FileKind::Log => Self::Log,
            FileKind::Metrics => Self::Metrics,
            FileKind::Picture => Self::Picture,
        }
    }
}

impl From<redthread_service::File> for RunFile {
    fn from(found: redthread_service::File) -> Self {
        Self {
            id: found.id,
            run: found.run,
            name: found.name,
            kind: found.kind.into(),
            size: found.size,
            injector: found.injector,
            state: found
                .reading
                .map_or(RunFileState::Uploading, RunFileState::from),
            part_size: PART_SIZE,
            missing: found.missing,
            bytes_read: found.bytes_read,
            settings: found.settings,
            left_out: found.left_out,
            main_script: found.main_script,
            outcome: found.outcome,
        }
    }
}

#[derive(Serialize, TS)]
pub(crate) struct RunWithFiles {
    run: Run,
    files: Vec<RunFile>,
    /// Null when no script counts.
    script: Option<RunScript>,
}

/// Whether `/api/runs/{id}/script` is up to date.
#[derive(Serialize, TS)]
pub(crate) struct RunScript {
    state: RunFileState,
    /// Why there is no answer.
    #[ts(type = "import(\"./script/ScriptRefusal\").ScriptRefusal | null")]
    refusal: Option<ScriptRefusal>,
}

/// What `/api/runs/{id}/analysis` says.
#[derive(Serialize, TS)]
pub(crate) struct RunAnalysis {
    /// Null when the run has no results.
    state: Option<RunFileState>,
    /// The last one, also while a newer one is worked out.
    #[ts(type = "import(\"./analysis/AnalysisResult\").AnalysisResult | null")]
    result: Option<Value>,
    /// Where a person moved the edges between the phases, for the files and settings there are now.
    /// While a newer result is worked out, the last one can still be without them.
    #[ts(type = "Array<import(\"./analysis/Timestamp\").Timestamp> | null")]
    edges: Option<Vec<Timestamp>>,
}

#[derive(Deserialize, TS)]
pub(crate) struct NewUpload {
    name: String,
    #[ts(type = "number")]
    size: u64,
    #[serde(deserialize_with = "Option::deserialize")]
    injector: Option<String>,
    #[ts(type = "import(\"./reading/ReadSettings\").ReadSettings")]
    settings: ReadSettings,
}

#[derive(Deserialize, TS)]
pub(crate) struct FileSettings {
    #[ts(type = "import(\"./reading/ReadSettings\").ReadSettings")]
    settings: ReadSettings,
    left_out: bool,
    /// Setting it takes it from the script that had it.
    main_script: bool,
}

pub(crate) async fn run(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
) -> Result<Json<RunWithFiles>> {
    let run = id(&run)?;
    let (run, files, script) = state.service.run(&context, run).await?;
    Ok(Json(RunWithFiles {
        run: run.into(),
        files: files.into_iter().map(RunFile::from).collect(),
        script: script.map(|script| RunScript {
            state: script.state.into(),
            refusal: script.refusal,
        }),
    }))
}

pub(crate) async fn start_upload(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
    body: Body<NewUpload>,
) -> Result<(StatusCode, Json<RunFile>)> {
    let run = id(&run)?;
    let body = read(body)?;
    let started = state
        .service
        .start_upload(
            &context,
            run,
            &body.name,
            body.size,
            body.injector.as_deref(),
            &body.settings,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(started.into())))
}

pub(crate) async fn send_part(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path((file, number)): Path<(String, String)>,
    body: Stream,
) -> Result<StatusCode> {
    let file = id(&file)?;
    let number = id(&number)?;
    let length = state.service.part_length(&context, file, number).await?;
    // Waiting costs nothing: nobody has read the part yet.
    let turn = Arc::clone(&state.parts)
        .acquire_owned()
        .await
        .map_err(|_| ApiError::TooSlow)?;
    let data = collect(body, length, SILENCE).await?;
    state
        .service
        .send_part(&context, file, number, data, turn)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Reads exactly `length` bytes, and stops as soon as there are more.
async fn collect(body: Stream, length: u64, silence: Duration) -> Result<Bytes> {
    let length = usize::try_from(length).map_err(|_| ApiError::BadRequest)?;
    let mut data = Vec::with_capacity(length);
    let mut body = body.into_data_stream();
    loop {
        let piece = tokio::time::timeout(silence, body.next())
            .await
            .map_err(|_| ApiError::TooSlow)?;
        let Some(piece) = piece else { break };
        let piece = piece.map_err(|_| ApiError::BadRequest)?;
        if data.len() + piece.len() > length {
            return Err(ServiceError::BadPart.into());
        }
        data.extend_from_slice(&piece);
    }
    if data.len() < length {
        return Err(ServiceError::BadPart.into());
    }
    Ok(data.into())
}

pub(crate) async fn finish_upload(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(file): Path<String>,
) -> Result<Json<RunFile>> {
    let file = id(&file)?;
    let finished = state.service.finish_upload(&context, file).await?;
    Ok(Json(finished.into()))
}

pub(crate) async fn set_read_settings(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(file): Path<String>,
    body: Body<FileSettings>,
) -> Result<Json<RunFile>> {
    let file = id(&file)?;
    let body = read(body)?;
    let changed = state
        .service
        .set_read_settings(
            &context,
            file,
            &body.settings,
            body.left_out,
            body.main_script,
        )
        .await?;
    Ok(Json(changed.into()))
}

/// Always a file to save, never a page, whatever its name or content.
pub(crate) async fn download(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(file): Path<String>,
) -> Result<Response> {
    let file = id(&file)?;
    let download = state.service.download(&context, file).await?;
    let disposition = HeaderValue::from_str(&attachment(&download.name))
        .map_err(|_| ServiceError::Internal("a file name can't be put in a header"))?;
    let headers = [
        (header::CONTENT_DISPOSITION, disposition),
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        ),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (header::CONTENT_LENGTH, HeaderValue::from(download.size)),
    ];
    Ok((headers, content(download)).into_response())
}

/// The time that a chart shows.
#[derive(Deserialize)]
pub(crate) struct ShownTime {
    start: i64,
    end: i64,
}

/// One curve of the metrics of a run.
#[derive(Serialize, TS)]
pub(crate) struct MetricCurve {
    #[ts(type = "string")]
    file: FileId,
    /// Its column in the file.
    name: String,
    /// When, and how much.
    #[ts(type = "Array<[import(\"./board/Timestamp\").Timestamp, number]>")]
    points: Vec<(Timestamp, f64)>,
}

pub(crate) async fn metrics(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
    time: std::result::Result<Query<ShownTime>, QueryRejection>,
) -> Result<Json<Vec<MetricCurve>>> {
    let run = id(&run)?;
    let window = time.ok().and_then(|Query(ShownTime { start, end })| {
        TimeWindow::new(Timestamp::from_millis(start), Timestamp::from_millis(end)).ok()
    });
    let Some(window) = window else {
        // A run that isn't there for them comes first.
        state.service.run(&context, run).await?;
        return Err(ApiError::BadRequest);
    };
    let curves = state
        .service
        .metrics(&context, run, None, window, MOST_POINTS)
        .await?;
    let curves = curves.into_iter().map(|curve| MetricCurve {
        file: curve.file,
        name: curve.name,
        points: curve.points,
    });
    Ok(Json(curves.collect()))
}

/// What the script of a run and its results say together. The type is `script/ScriptResults`.
pub(crate) async fn script(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
) -> Result<Response> {
    let run = id(&run)?;
    let results = state.service.script_results(&context, run).await?;
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (header::CONTENT_LENGTH, HeaderValue::from(results.size)),
    ];
    Ok((headers, content(results)).into_response())
}

pub(crate) async fn analysis(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
) -> Result<Json<RunAnalysis>> {
    let run = id(&run)?;
    let found = state.service.analysis(&context, run).await?;
    Ok(Json(RunAnalysis {
        state: found.state.map(RunFileState::from),
        result: found.result,
        edges: found.edges,
    }))
}

fn content(download: Download) -> Stream {
    let content = try_unfold(download, |mut download| async move {
        let piece = download.next().await?;
        Ok::<_, redthread_service::ObjectError>(piece.map(|piece| (piece, download)))
    });
    Stream::from_stream(content)
}

/// Every byte that isn't a plain letter or digit is written as its number, as RFC 5987 asks.
pub(crate) fn attachment(name: &str) -> String {
    let mut text = "attachment; filename*=UTF-8''".to_owned();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._".contains(&byte) {
            text.push(char::from(byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_leave_its_header() {
        assert_eq!(
            attachment("é \"a\";b.jtl"),
            "attachment; filename*=UTF-8''%C3%A9%20%22a%22%3Bb.jtl"
        );
    }

    #[tokio::test]
    async fn a_silent_or_wrong_sender_is_dropped() {
        let soon = Duration::from_millis(20);
        let silent = futures_util::stream::pending::<std::io::Result<Bytes>>();
        let result = collect(Stream::from_stream(silent), 4, soon).await;
        assert!(matches!(result, Err(ApiError::TooSlow)));
        assert_eq!(
            collect(Stream::from("four"), 4, soon).await.unwrap(),
            "four"
        );
        for wrong in ["", "abc", "12345"] {
            let result = collect(Stream::from(wrong), 4, soon).await;
            assert!(matches!(
                result,
                Err(ApiError::Service(ServiceError::BadPart))
            ));
        }
    }
}
