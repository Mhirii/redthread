//! Files of a run: uploading them in parts, and downloading them.

use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body as Stream, Bytes};
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use futures_util::StreamExt;
use futures_util::stream::try_unfold;
use redthread_core::{FileId, FileKind, FileState, PART_SIZE, RunId};
use redthread_service::{AuthContext, ServiceError};
use serde::{Deserialize, Serialize};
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
}

#[derive(Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunFileState {
    Uploading,
    Uploaded,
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
}

impl From<redthread_service::File> for RunFile {
    fn from(found: redthread_service::File) -> Self {
        Self {
            id: found.id,
            run: found.run,
            name: found.name,
            kind: match found.kind {
                FileKind::Jtl => RunFileKind::Jtl,
                FileKind::Jmx => RunFileKind::Jmx,
            },
            size: found.size,
            injector: found.injector,
            state: match found.state {
                FileState::Uploading => RunFileState::Uploading,
                FileState::Uploaded => RunFileState::Uploaded,
            },
            part_size: PART_SIZE,
            missing: found.missing,
        }
    }
}

#[derive(Serialize, TS)]
pub(crate) struct RunWithFiles {
    run: Run,
    files: Vec<RunFile>,
}

#[derive(Deserialize, TS)]
pub(crate) struct NewUpload {
    name: String,
    #[ts(type = "number")]
    size: u64,
    #[serde(deserialize_with = "Option::deserialize")]
    injector: Option<String>,
}

pub(crate) async fn run(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
) -> Result<Json<RunWithFiles>> {
    let run = id(&run)?;
    let (run, files) = state.service.run(&context, run).await?;
    Ok(Json(RunWithFiles {
        run: run.into(),
        files: files.into_iter().map(RunFile::from).collect(),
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
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        ),
        (
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (header::CONTENT_DISPOSITION, disposition),
        (header::CONTENT_LENGTH, HeaderValue::from(download.size)),
    ];
    let content = try_unfold(download, |mut download| async move {
        let piece = download.next().await?;
        Ok::<_, redthread_service::ObjectError>(piece.map(|piece| (piece, download)))
    });
    Ok((headers, Stream::from_stream(content)).into_response())
}

/// Every byte that isn't a plain letter or digit is written as its number, as RFC 5987 asks.
fn attachment(name: &str) -> String {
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
