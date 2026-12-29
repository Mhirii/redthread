//! What a person asks of their AI, from the board. Every answer holds only their own requests.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use redthread_core::{AgentRequest, CampaignId, NodeId, RequestId, RequestKind, RunId, Timestamp};
use redthread_service::{AuthContext, Work};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::board::Reconciled;
use crate::handlers::{Body, Result, id, read};

#[derive(Serialize, TS)]
pub(crate) struct AgentJob {
    #[ts(type = "import(\"./board/AgentRequest\").AgentRequest")]
    request: AgentRequest,
    /// In milliseconds. Null while it waits in line.
    #[ts(type = "number | null")]
    started: Option<Timestamp>,
    /// What the AI did, and last what it does now. Empty until it says so.
    steps: Vec<String>,
    /// What it found, or why it failed.
    result: Option<String>,
}

#[derive(Serialize, TS)]
pub(crate) struct AgentWork {
    /// Whether an AI of this person called in the last minutes.
    connected: bool,
    /// Whether one called so recently that it takes what is asked now.
    listening: bool,
    /// When one last called, in milliseconds.
    #[ts(type = "number | null")]
    last_call: Option<Timestamp>,
    /// The newest first, without those that were stopped.
    jobs: Vec<AgentJob>,
    /// The runs with a result that the board doesn't have yet.
    #[ts(type = "Array<string>")]
    news: Vec<RunId>,
    /// What the last Reconcile brought.
    reconciled: Option<Reconciled>,
    /// The server's time, in milliseconds.
    #[ts(type = "number")]
    at: Timestamp,
}

impl From<Work> for AgentWork {
    fn from(work: Work) -> Self {
        let jobs = work.requests.into_iter().map(|row| AgentJob {
            request: row.request,
            started: row.started,
            steps: row.steps,
            result: row.result,
        });
        Self {
            connected: work.connected,
            listening: work.listening,
            last_call: work.last_call,
            jobs: jobs.collect(),
            news: work.news,
            reconciled: work.reconciled.map(Into::into),
            at: work.at,
        }
    }
}

pub(crate) async fn work(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
) -> Result<Json<AgentWork>> {
    let campaign: CampaignId = id(&campaign)?;
    let work = state.service.work(&context, campaign).await?;
    Ok(Json(work.into()))
}

#[derive(Deserialize, TS)]
pub(crate) struct AskAgent {
    /// Made by the browser. Sent again after a lost answer, it is asked once.
    #[ts(type = "string")]
    id: RequestId,
    /// Reconcile isn't asked for here.
    #[ts(type = "\"ask\" | \"reverify\"")]
    kind: RequestKind,
    #[ts(type = "string")]
    card: NodeId,
    /// Empty for a recheck.
    prompt: String,
}

pub(crate) async fn ask(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<AskAgent>,
) -> Result<Json<AgentWork>> {
    let campaign: CampaignId = id(&campaign)?;
    let body = read(body)?;
    let what = (body.id, body.kind, body.card);
    let work = state.service.ask(&context, campaign, what, &body.prompt);
    Ok(Json(work.await?.into()))
}

pub(crate) async fn stop(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path((campaign, request)): Path<(String, String)>,
) -> Result<Json<AgentWork>> {
    let (campaign, request): (CampaignId, RequestId) = (id(&campaign)?, id(&request)?);
    let work = state.service.stop_request(&context, campaign, request);
    Ok(Json(work.await?.into()))
}
