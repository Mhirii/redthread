//! Which data is worth getting, on the page of a campaign.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use redthread_core::{CampaignId, FileId, RunId, TimeWindow, Timestamp, ToFetch, Wanted, Why};
use redthread_service::AuthContext;
use serde::Serialize;
use std::collections::BTreeMap;
use ts_rs::TS;

use crate::AppState;
use crate::handlers::{Result, id};

/// In milliseconds.
#[derive(Serialize, TS)]
pub(crate) struct FromTo {
    #[ts(type = "number")]
    from: Timestamp,
    #[ts(type = "number")]
    to: Timestamp,
}

#[derive(Serialize, TS)]
pub(crate) struct ComparedTime {
    #[ts(type = "string")]
    run: RunId,
    time: FromTo,
}

#[derive(Serialize, TS)]
pub(crate) struct FetchReason {
    #[ts(type = r#""hypothesis" | "suggested" | "question" | "no_cause_yet" | "load_generator""#)]
    kind: &'static str,
    /// Of the card. Empty for the load generator.
    title: String,
}

#[derive(Serialize, TS)]
pub(crate) struct RowToFetch {
    #[ts(type = r#""text" | "server_metrics" | "load_generator_log""#)]
    kind: &'static str,
    /// As a card says it. Empty for the other kinds.
    text: String,
    #[ts(type = "string | null")]
    run: Option<RunId>,
    time: Option<FromTo>,
    /// When it may have been right.
    compare: Option<ComparedTime>,
    why: Vec<FetchReason>,
    /// The names of the files that are there already and cover all of the time.
    already_here: Vec<String>,
}

#[derive(Serialize, TS)]
pub(crate) struct DataToFetch {
    rows: Vec<RowToFetch>,
    /// What the list says to others: nothing in it is from a private card.
    for_others: Vec<RowToFetch>,
}

fn from_to(window: TimeWindow) -> FromTo {
    FromTo {
        from: window.start(),
        to: window.end(),
    }
}

fn reason(why: Why) -> FetchReason {
    let (kind, title) = match why {
        Why::Hypothesis { title, .. } => ("hypothesis", title),
        Why::Suggested { title, .. } => ("suggested", title),
        Why::Question { title, .. } => ("question", title),
        Why::NoCauseYet { title, .. } => ("no_cause_yet", title),
        Why::LoadGenerator => ("load_generator", String::new()),
    };
    FetchReason { kind, title }
}

fn answer(rows: Vec<ToFetch>, files: &BTreeMap<FileId, String>) -> Vec<RowToFetch> {
    let name = |file: FileId| files.get(&file).cloned();
    let rows = rows.into_iter().map(|row| {
        let (kind, text) = match row.fetch {
            Wanted::Text { text } => ("text", text),
            Wanted::ServerMetrics => ("server_metrics", String::new()),
            Wanted::LoadGeneratorLog => ("load_generator_log", String::new()),
        };
        RowToFetch {
            kind,
            text,
            run: row.run,
            time: row.window.map(from_to),
            compare: row.compare.map(|it| ComparedTime {
                run: it.run,
                time: from_to(it.window),
            }),
            why: row.why.into_iter().map(reason).collect(),
            already_here: row.already_here.into_iter().filter_map(name).collect(),
        }
    });
    rows.collect()
}

pub(crate) async fn to_fetch(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
) -> Result<Json<DataToFetch>> {
    let campaign: CampaignId = id(&campaign)?;
    let found = state.service.to_fetch(&context, campaign).await?;
    Ok(Json(DataToFetch {
        rows: answer(found.rows, &found.files),
        for_others: answer(found.for_others, &found.files),
    }))
}
