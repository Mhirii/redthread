//! The search in a project.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use redthread_core::{CampaignId, FileId, NodeId, Piece, ProjectId, RunId};
use redthread_service::{AuthContext, Found};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::files::RunFileKind;
use crate::handlers::{Body, Result, id, read};

#[derive(Deserialize, TS)]
pub(crate) struct SearchFor {
    words: String,
}

#[derive(Serialize, TS)]
pub(crate) struct FoundPiece {
    text: String,
    /// One of the words that were typed.
    is_word: bool,
}

#[derive(Serialize, TS)]
pub(crate) struct FoundCard {
    #[ts(type = "string")]
    id: NodeId,
    title: String,
    #[ts(
        type = r#""symptom" | "evidence" | "hypothesis" | "root_cause" | "recommendation" | "change" | "open_question" | "note""#
    )]
    kind: &'static str,
    #[ts(type = "string")]
    campaign: CampaignId,
    campaign_name: String,
    /// Where the words are. Empty when they are only in names.
    line: Vec<FoundPiece>,
}

#[derive(Serialize, TS)]
pub(crate) struct FoundFile {
    #[ts(type = "string")]
    id: FileId,
    name: String,
    kind: RunFileKind,
    #[ts(type = "string")]
    run: RunId,
    run_number: i32,
    run_name: Option<String>,
    campaign_name: String,
    /// Where the words are. Empty when they are only in names.
    line: Vec<FoundPiece>,
}

#[derive(Serialize, TS)]
pub(crate) struct SearchResult {
    cards: Vec<FoundCard>,
    /// Always empty for a viewer.
    files: Vec<FoundFile>,
    /// There are more of either.
    more: bool,
}

fn pieces(line: Vec<Piece>) -> Vec<FoundPiece> {
    let pieces = line.into_iter();
    pieces
        .map(|Piece { text, is_word }| FoundPiece { text, is_word })
        .collect()
}

impl From<Found> for SearchResult {
    fn from(found: Found) -> Self {
        let cards = found.cards.into_iter().map(|card| FoundCard {
            id: card.id,
            title: card.title,
            kind: card.kind,
            campaign: card.campaign,
            campaign_name: card.campaign_name,
            line: pieces(card.line),
        });
        let files = found.files.into_iter().map(|file| FoundFile {
            id: file.id,
            name: file.name,
            kind: file.kind.into(),
            run: file.run,
            run_number: file.run_number,
            run_name: file.run_name,
            campaign_name: file.campaign_name,
            line: pieces(file.line),
        });
        Self {
            cards: cards.collect(),
            files: files.collect(),
            more: found.more,
        }
    }
}

pub(crate) async fn search(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(project): Path<String>,
    body: Body<SearchFor>,
) -> Result<Json<SearchResult>> {
    let project: ProjectId = id(&project)?;
    let body = read(body)?;
    let found = state.service.search(&context, project, &body.words).await?;
    Ok(Json(found.into()))
}
