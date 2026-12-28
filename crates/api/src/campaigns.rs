//! Projects, campaigns and runs.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use jiff::Timestamp;
use redthread_core::{CampaignId, ProjectId, Role, RunId, RunKind, Slas, WorkspaceId};
use redthread_service::{AuthContext, SlaError};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::handlers::{Body, Result, id, read};

#[derive(Serialize, TS)]
pub(crate) struct ProjectWorkspace {
    #[ts(type = "string")]
    pub id: WorkspaceId,
    pub name: String,
}

#[derive(Serialize, TS)]
pub(crate) struct Project {
    #[ts(type = "string")]
    id: ProjectId,
    name: String,
    /// The higher of the role on the project and the one on its workspace.
    #[ts(type = r#""view" | "edit" | "admin""#)]
    role: Role,
    /// Null for someone with a role on the project only.
    workspace: Option<ProjectWorkspace>,
    #[ts(type = "number")]
    campaigns: i64,
    /// When the last run was made. Null for a viewer, and without a run.
    #[ts(type = "string | null")]
    last_run: Option<Timestamp>,
}

impl From<redthread_service::Project> for Project {
    fn from(found: redthread_service::Project) -> Self {
        Self {
            id: found.id,
            name: found.name,
            role: found.role,
            workspace: found
                .workspace
                .map(|(id, name)| ProjectWorkspace { id, name }),
            campaigns: found.campaigns,
            last_run: found.last_run,
        }
    }
}

#[derive(Serialize, TS)]
pub(crate) struct Campaign {
    #[ts(type = "string")]
    id: CampaignId,
    #[ts(type = "string")]
    project: ProjectId,
    name: String,
    /// Null without limits, and for a viewer.
    sla: Option<CampaignSla>,
}

#[derive(Serialize, TS)]
pub(crate) struct CampaignSla {
    #[ts(type = "import(\"./analysis/Slas\").Slas")]
    rules: Slas,
    /// Whether a person said that they fit. Until then they count as not set.
    confirmed: bool,
    /// The campaign they were copied from, until a person confirms them.
    from: Option<String>,
}

impl From<redthread_service::Campaign> for Campaign {
    fn from(found: redthread_service::Campaign) -> Self {
        Self {
            id: found.id,
            project: found.project,
            name: found.name,
            sla: found.sla.map(|sla| CampaignSla {
                rules: sla.rules,
                confirmed: sla.confirmed,
                from: sla.from,
            }),
        }
    }
}

#[derive(Serialize, TS)]
pub(crate) struct Run {
    #[ts(type = "string")]
    id: RunId,
    #[ts(type = "string")]
    campaign: CampaignId,
    /// Its place in the campaign, starting at 1. Below zero for a client when it has a name.
    number: i32,
    name: Option<String>,
    #[ts(type = r#""baseline" | "load" | "stress" | "scalability" | "other" | null"#)]
    kind: Option<RunKind>,
    #[ts(type = "string")]
    created_at: Timestamp,
}

impl From<redthread_service::Run> for Run {
    fn from(found: redthread_service::Run) -> Self {
        Self {
            id: found.id,
            campaign: found.campaign,
            number: found.number,
            name: found.name,
            kind: found.kind,
            created_at: found.created_at,
        }
    }
}

/// How many files of a run are in which state. Those that are left out don't count.
#[derive(Serialize, TS)]
pub(crate) struct RunFileCounts {
    /// Still on their way, waiting or being read.
    #[ts(type = "number")]
    working: i64,
    #[ts(type = "number")]
    read: i64,
    /// Refused or failed, so a person has to look.
    #[ts(type = "number")]
    stopped: i64,
}

#[derive(Serialize, TS)]
pub(crate) struct ListedRun {
    run: Run,
    files: RunFileCounts,
}

/// For a new project or campaign, and to rename one.
#[derive(Deserialize, TS)]
pub(crate) struct NewName {
    name: String,
}

/// Both fields must be there, even when null, so that a change can't erase one by leaving it out.
#[derive(Deserialize, TS)]
pub(crate) struct DescribeRun {
    #[serde(deserialize_with = "Option::deserialize")]
    name: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    #[ts(type = r#""baseline" | "load" | "stress" | "scalability" | "other" | null"#)]
    kind: Option<RunKind>,
}

#[derive(Deserialize, TS)]
pub(crate) struct SlaFile {
    text: String,
}

/// What is in a YAML file with limits, or why it can't be used.
#[derive(Serialize, TS)]
#[serde(tag = "code", rename_all = "snake_case")]
pub(crate) enum ReadSla {
    Read {
        #[ts(type = "import(\"./analysis/Slas\").Slas")]
        rules: Slas,
    },
    // It isn't YAML, or has other parts than `default` and `overrides`.
    NotUnderstood {
        #[ts(type = "number")]
        line: u64,
    },
    UnknownLimit {
        #[ts(type = "number")]
        line: u64,
        name: String,
    },
    NotATime {
        #[ts(type = "number")]
        line: u64,
        name: String,
    },
    NotAShare {
        #[ts(type = "number")]
        line: u64,
    },
    NoLimit,
}

impl From<std::result::Result<Slas, SlaError>> for ReadSla {
    fn from(found: std::result::Result<Slas, SlaError>) -> Self {
        match found {
            Ok(rules) => Self::Read { rules },
            Err(SlaError::Yaml { line, .. }) => Self::NotUnderstood { line },
            Err(SlaError::UnknownMetric { line, name }) => Self::UnknownLimit { line, name },
            Err(SlaError::NoTime { line, name }) => Self::NotATime { line, name },
            Err(SlaError::NoShare { line }) => Self::NotAShare { line },
            Err(SlaError::Empty) => Self::NoLimit,
        }
    }
}

pub(crate) async fn projects(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
) -> Result<Json<Vec<Project>>> {
    let found = state.service.projects(&context).await?;
    Ok(Json(found.into_iter().map(Project::from).collect()))
}

pub(crate) async fn create_project(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(workspace): Path<String>,
    body: Body<NewName>,
) -> Result<(StatusCode, Json<Project>)> {
    let workspace = id(&workspace)?;
    let body = read(body)?;
    let created = state
        .service
        .create_project(&context, workspace, &body.name)
        .await?;
    Ok((StatusCode::CREATED, Json(created.into())))
}

pub(crate) async fn project(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
) -> Result<Json<Project>> {
    let project = id(&project)?;
    let found = state.service.project(&context, project).await?;
    Ok(Json(found.into()))
}

pub(crate) async fn rename_project(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
    body: Body<NewName>,
) -> Result<Json<Project>> {
    let project = id(&project)?;
    let body = read(body)?;
    let renamed = state
        .service
        .rename_project(&context, project, &body.name)
        .await?;
    Ok(Json(renamed.into()))
}

pub(crate) async fn campaigns(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
) -> Result<Json<Vec<Campaign>>> {
    let project = id(&project)?;
    let found = state.service.campaigns(&context, project).await?;
    Ok(Json(found.into_iter().map(Campaign::from).collect()))
}

pub(crate) async fn create_campaign(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
    body: Body<NewName>,
) -> Result<(StatusCode, Json<Campaign>)> {
    let project = id(&project)?;
    let body = read(body)?;
    let created = state
        .service
        .create_campaign(&context, project, &body.name)
        .await?;
    Ok((StatusCode::CREATED, Json(created.into())))
}

pub(crate) async fn campaign(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
) -> Result<Json<Campaign>> {
    let campaign = id(&campaign)?;
    let found = state.service.campaign(&context, campaign).await?;
    Ok(Json(found.into()))
}

pub(crate) async fn rename_campaign(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<NewName>,
) -> Result<Json<Campaign>> {
    let campaign = id(&campaign)?;
    let body = read(body)?;
    let renamed = state
        .service
        .rename_campaign(&context, campaign, &body.name)
        .await?;
    Ok(Json(renamed.into()))
}

pub(crate) async fn set_sla(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<Slas>,
) -> Result<Json<Campaign>> {
    let campaign = id(&campaign)?;
    let body = read(body)?;
    let changed = state.service.set_sla(&context, campaign, &body).await?;
    Ok(Json(changed.into()))
}

pub(crate) async fn read_sla(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<SlaFile>,
) -> Result<Json<ReadSla>> {
    let campaign = id(&campaign)?;
    let body = read(body)?;
    let found = state.service.read_sla(&context, campaign, &body.text);
    Ok(Json(found.await?.into()))
}

pub(crate) async fn runs(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
) -> Result<Json<Vec<ListedRun>>> {
    let campaign = id(&campaign)?;
    let found = state.service.runs(&context, campaign).await?;
    let list = found.into_iter().map(|(run, files)| ListedRun {
        run: run.into(),
        files: RunFileCounts {
            working: files.working,
            read: files.read,
            stopped: files.stopped,
        },
    });
    Ok(Json(list.collect()))
}

pub(crate) async fn create_run(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<DescribeRun>,
) -> Result<(StatusCode, Json<Run>)> {
    let campaign = id(&campaign)?;
    let body = read(body)?;
    let created = state
        .service
        .create_run(&context, campaign, body.name.as_deref(), body.kind)
        .await?;
    Ok((StatusCode::CREATED, Json(created.into())))
}

pub(crate) async fn describe_run(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
    body: Body<DescribeRun>,
) -> Result<Json<Run>> {
    let run = id(&run)?;
    let body = read(body)?;
    let changed = state
        .service
        .describe_run(&context, run, body.name.as_deref(), body.kind)
        .await?;
    Ok(Json(changed.into()))
}
