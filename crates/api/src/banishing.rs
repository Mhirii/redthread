//! Banishing a project, bringing it back, and obliterating it.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use redthread_core::ProjectId;
use redthread_service::AuthContext;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::campaigns::ProjectWorkspace;
use crate::handlers::{Body, Result, id, read};

#[derive(Serialize, TS)]
pub(crate) struct BanishedProject {
    #[ts(type = "string")]
    id: ProjectId,
    name: String,
    /// Null for someone with a role on the project only.
    workspace: Option<ProjectWorkspace>,
    /// Until it is obliterated. A day that has begun counts.
    #[ts(type = "number")]
    days_left: i64,
}

/// How much is lost when a project is obliterated.
#[derive(Serialize, TS)]
pub(crate) struct ProjectContents {
    #[ts(type = "number")]
    runs: i64,
    /// All of them, private ones too.
    cards: usize,
    /// Of the uploaded files.
    #[ts(type = "number")]
    bytes: i64,
}

#[derive(Deserialize, TS)]
pub(crate) struct Obliterate {
    /// Exactly the project's own.
    name: String,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ObliterationState {
    Running,
    Done,
    /// So far. It is tried again.
    Failed,
}

#[derive(Serialize, TS)]
pub(crate) struct Left {
    #[ts(type = "number")]
    files: i64,
    #[ts(type = "number")]
    rows: i64,
}

#[derive(Serialize, TS)]
pub(crate) struct Obliteration {
    state: ObliterationState,
    /// Only after a failure. Null when it couldn't be counted, such as while S3 is away.
    left: Option<Left>,
}

pub(crate) async fn banish(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
) -> Result<StatusCode> {
    let project = id(&project)?;
    state.service.banish_project(&context, project).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn bring_back(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
) -> Result<StatusCode> {
    let project = id(&project)?;
    state.service.bring_back_project(&context, project).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn banished(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
) -> Result<Json<Vec<BanishedProject>>> {
    let found = state.service.banished_projects(&context).await?;
    let list = found.into_iter().map(|project| BanishedProject {
        id: project.id,
        name: project.name,
        workspace: project
            .workspace
            .map(|(id, name)| ProjectWorkspace { id, name }),
        days_left: project.days_left,
    });
    Ok(Json(list.collect()))
}

pub(crate) async fn contents(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
) -> Result<Json<ProjectContents>> {
    let project = id(&project)?;
    let found = state.service.project_contents(&context, project).await?;
    Ok(Json(ProjectContents {
        runs: found.runs,
        cards: found.cards,
        bytes: found.bytes,
    }))
}

pub(crate) async fn obliterate(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
    body: Body<Obliterate>,
) -> Result<StatusCode> {
    let project = id(&project)?;
    let name = read(body)?.name;
    let asked = state.service.obliterate_project(&context, project, &name);
    asked.await?;
    Ok(StatusCode::ACCEPTED)
}

/// The only route that still knows an obliterated project.
pub(crate) async fn obliteration(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
) -> Result<Json<Obliteration>> {
    use redthread_service::ObliterationState as Now;
    let project = id(&project)?;
    let found = state.service.obliteration(&context, project).await?;
    Ok(Json(Obliteration {
        state: match found.state {
            Now::Running => ObliterationState::Running,
            Now::Done => ObliterationState::Done,
            Now::Failed => ObliterationState::Failed,
        },
        left: found.left.map(|left| Left {
            files: left.files,
            rows: left.rows,
        }),
    }))
}
