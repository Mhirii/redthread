//! The board of a campaign: its page stays open, and changes are sent to it.

use std::collections::BTreeMap;
use std::time::Duration;

use axum::extract::{Path, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::{Extension, Json};
use futures_util::{Stream, StreamExt, stream};
use redthread_core::{
    Action, BatchId, Board, CampaignId, CausePair, Changes, HistoryEntry, Message, MessageId,
    NodeId, Op, ProposalId, ReconcileFact, RequestId, RunId, UserId,
};
use redthread_service::{AuthContext, BoardEvent, Step};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::AppState;
use crate::campaigns::{Project, Run};
use crate::handlers::{Body, Result, id, read};

/// A card may hold 20,000 characters, and one action can add several.
pub(crate) const CHANGE_LIMIT: usize = 256 * 1024;

/// Keeps proxies from closing a page where nothing happens.
const KEEP_ALIVE: Duration = Duration::from_secs(20);

/// The first event, and again whenever some may have been missed.
#[derive(Serialize, TS)]
pub(crate) struct WholeBoard {
    project: Project,
    runs: Vec<Run>,
    /// What everyone is called.
    #[ts(type = "Record<string, string>")]
    people: BTreeMap<UserId, String>,
    can_undo: bool,
    can_redo: bool,
    #[ts(type = "import(\"./board/Board\").Board")]
    board: Board,
    /// What causes what, for a client. Null for the team, whose board has the links.
    #[ts(type = "Array<import(\"./board/CausePair\").CausePair> | null")]
    causes: Option<Vec<CausePair>>,
}

/// What is different since the event before. Null where nothing is.
#[derive(Serialize, TS)]
pub(crate) struct BoardNews {
    /// The board's position now.
    #[ts(type = "number")]
    seq: u64,
    #[ts(type = "import(\"./board/Changes\").Changes")]
    changes: Changes,
    /// All of them, for a client.
    #[ts(type = "Array<import(\"./board/CausePair\").CausePair> | null")]
    causes: Option<Vec<CausePair>>,
    project: Option<Project>,
    runs: Option<Vec<Run>>,
    #[ts(type = "Record<string, string> | null")]
    people: Option<BTreeMap<UserId, String>>,
    can_undo: Option<bool>,
    can_redo: Option<bool>,
    /// The cards about which something new was said.
    #[ts(type = "Array<string>")]
    talk: Vec<NodeId>,
    /// Whether something happened to what this person asked of their AI.
    work: bool,
}

type Sent = std::result::Result<Event, axum::Error>;

/// Two kinds of events: `board` with a [`WholeBoard`], and `changes` with [`BoardNews`].
fn as_event(event: BoardEvent) -> Sent {
    match event {
        BoardEvent::Whole(page) => Event::default().event("board").json_data(WholeBoard {
            project: page.project.into(),
            runs: page.runs.into_iter().map(Run::from).collect(),
            people: page.people,
            can_undo: page.can_undo,
            can_redo: page.can_redo,
            board: page.board,
            causes: page.causes,
        }),
        BoardEvent::Changed(change) => Event::default().event("changes").json_data(BoardNews {
            seq: change.seq,
            changes: change.changes,
            causes: change.causes,
            project: change.project.map(Project::from),
            runs: change
                .runs
                .map(|runs| runs.into_iter().map(Run::from).collect()),
            people: change.people,
            can_undo: change.can_undo,
            can_redo: change.can_redo,
            talk: change.talk,
            work: change.work,
        }),
    }
}

pub(crate) async fn page(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
) -> Result<Sse<impl Stream<Item = Sent>>> {
    let campaign: CampaignId = id(&campaign)?;
    let page = state.service.open_board_page(&context, campaign).await?;
    let events = stream::unfold(page, move |mut page| async move {
        match page.next().await {
            Ok(event) => event.map(|event| (as_event(event), page)),
            Err(error) => {
                tracing::error!(%campaign, %error, "an open board stopped");
                None
            }
        }
    });
    let mut stop = state.stop;
    let events = events.take_until(async move {
        let _ = stop.wait_for(|stop| *stop).await;
    });
    Ok(Sse::new(events).keep_alive(KeepAlive::new().interval(KEEP_ALIVE)))
}

#[derive(Deserialize, TS)]
pub(crate) struct ChangeBoard {
    /// Made by the browser. Sent again after a lost answer, it is done once.
    #[ts(type = "string")]
    batch: BatchId,
    #[serde(flatten)]
    what: BoardAction,
}

#[derive(Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BoardAction {
    #[ts(type = "Array<import(\"./board/Op\").Op>")]
    Ops(Vec<Op>),
    /// Suggestions.
    #[ts(type = "Array<string>")]
    Accept(Vec<ProposalId>),
}

/// The board's position after a change.
#[derive(Serialize, TS)]
pub(crate) struct Changed {
    #[ts(type = "number")]
    pub seq: u64,
}

pub(crate) async fn change(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<ChangeBoard>,
) -> Result<Json<Changed>> {
    let campaign: CampaignId = id(&campaign)?;
    let body = read(body)?;
    let action = match body.what {
        BoardAction::Ops(ops) => Action::Do(ops),
        BoardAction::Accept(ids) => Action::Accept(ids),
    };
    let changed = state
        .service
        .change_board(&context, campaign, body.batch, action);
    Ok(Json(Changed {
        seq: changed.await?,
    }))
}

#[derive(Deserialize, TS)]
pub(crate) struct StepOnBoard {
    /// Made by the browser. Sent again after a lost answer, it takes back one step, not two.
    #[ts(type = "string")]
    batch: BatchId,
}

/// The board's position after a step, and what this person sees that is different. A second answer
/// to the same batch has no differences.
#[derive(Serialize, TS)]
pub(crate) struct Stepped {
    #[ts(type = "number")]
    seq: u64,
    #[ts(type = "import(\"./board/Changes\").Changes")]
    changes: Changes,
}

pub(crate) async fn undo(
    state: State<AppState>,
    context: Extension<AuthContext>,
    campaign: Path<String>,
    body: Body<StepOnBoard>,
) -> Result<Json<Stepped>> {
    step(state, context, campaign, body, Step::Undo).await
}

pub(crate) async fn redo(
    state: State<AppState>,
    context: Extension<AuthContext>,
    campaign: Path<String>,
    body: Body<StepOnBoard>,
) -> Result<Json<Stepped>> {
    step(state, context, campaign, body, Step::Redo).await
}

async fn step(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<StepOnBoard>,
    step: Step,
) -> Result<Json<Stepped>> {
    let campaign: CampaignId = id(&campaign)?;
    let batch = read(body)?.batch;
    let done = state.service.step_on_board(&context, campaign, batch, step);
    let (seq, changes) = done.await?;
    Ok(Json(Stepped { seq, changes }))
}

#[derive(Deserialize, TS)]
pub(crate) struct AddIncidents {
    /// Made by the browser. Sent again after a lost answer, it adds nothing more.
    #[ts(type = "string")]
    batch: BatchId,
}

#[derive(Serialize, TS)]
pub(crate) struct AddedIncidents {
    /// How many cards are new. 0 when every incident had one.
    cards: usize,
}

/// Puts the incidents of a run on the board of its campaign.
pub(crate) async fn add_incidents(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(run): Path<String>,
    body: Body<AddIncidents>,
) -> Result<Json<AddedIncidents>> {
    let run: RunId = id(&run)?;
    let batch = read(body)?.batch;
    let words = state.web.text.incident_words();
    let added = state
        .service
        .put_incidents_on_board(&context, run, batch, &words);
    Ok(Json(AddedIncidents {
        cards: added.await?,
    }))
}

#[derive(Deserialize, TS)]
pub(crate) struct Reconcile {
    /// Made by the browser. Sent again after a lost answer, it does nothing more.
    #[ts(type = "string")]
    batch: BatchId,
}

#[derive(Serialize, TS)]
pub(crate) struct Reconciled {
    /// False when the board had every result already.
    is_new: bool,
    /// Part of it isn't on the board any more, and can be brought again.
    is_undone: bool,
    #[ts(type = "Array<import(\"./board/ReconcileFact\").ReconcileFact>")]
    facts: Vec<ReconcileFact>,
    /// What it suggests.
    #[ts(type = "Array<string>")]
    proposals: Vec<ProposalId>,
    /// What the person's AI was asked. It waits until one takes it.
    #[ts(type = "string | null")]
    request: Option<RequestId>,
}

impl From<redthread_service::Reconciled> for Reconciled {
    fn from(done: redthread_service::Reconciled) -> Self {
        Self {
            is_new: done.is_new,
            is_undone: done.is_undone,
            facts: done.facts,
            proposals: done.proposals,
            request: done.request,
        }
    }
}

/// Brings the new results of a campaign to its board.
pub(crate) async fn reconcile(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path(campaign): Path<String>,
    body: Body<Reconcile>,
) -> Result<Json<Reconciled>> {
    let campaign: CampaignId = id(&campaign)?;
    let batch = read(body)?.batch;
    let words = state.web.text.incident_words();
    let done = state.service.reconcile(&context, campaign, batch, &words);
    let done = done.await?;
    Ok(Json(done.into()))
}

#[derive(Deserialize, TS)]
pub(crate) struct Say {
    /// Made by the browser. Sent again after a lost answer, it is said once.
    #[ts(type = "string")]
    id: MessageId,
    body: String,
}

/// Everything that was said about a card, from the oldest.
pub(crate) async fn messages(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path((campaign, card)): Path<(String, String)>,
) -> Result<Json<Vec<Message>>> {
    let (campaign, card): (CampaignId, NodeId) = (id(&campaign)?, id(&card)?);
    let said = state.service.messages(&context, campaign, card).await?;
    Ok(Json(said))
}

pub(crate) async fn say(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path((campaign, card)): Path<(String, String)>,
    body: Body<Say>,
) -> Result<Json<Vec<Message>>> {
    let (campaign, card): (CampaignId, NodeId) = (id(&campaign)?, id(&card)?);
    let Say { id, body } = read(body)?;
    let said = state.service.say(&context, campaign, card, id, body);
    Ok(Json(said.await?))
}

/// What happened to a card, from the oldest.
pub(crate) async fn history(
    State(state): State<AppState>,
    Extension(context): Extension<AuthContext>,
    Path((campaign, card)): Path<(String, String)>,
) -> Result<Json<Vec<HistoryEntry>>> {
    let (campaign, card): (CampaignId, NodeId) = (id(&campaign)?, id(&card)?);
    let history = state.service.card_history(&context, campaign, card);
    Ok(Json(history.await?))
}
