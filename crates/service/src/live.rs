//! Pages that show a board and hear of every change to it.

use std::collections::BTreeMap;
use std::time::Duration;

use jiff::Timestamp;
use opentelemetry::{global, metrics::UpDownCounter};
use redthread_core::{
    Board, CampaignId, CausePair, Changes, NodeId, Role, UserId, Viewer, causes_for_client,
    changes, has_card, next_redo, next_undo, visible_to,
};
use redthread_storage::StorageError;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::Instant;

use crate::{AuthContext, Project, Result, Run, Service, ServiceError};

/// Between two tries to hear from Postgres.
const RETRY: Duration = Duration::from_secs(1);
/// A page that falls further behind gets the whole board again.
const BEHIND: usize = 256;

#[derive(Clone, Copy, Debug)]
enum News {
    Of(CampaignId),
    /// Some may have been missed.
    Unknown,
}

/// From the one listener of this server to all its open pages.
#[derive(Clone)]
pub(crate) struct Channel(broadcast::Sender<News>);

impl Default for Channel {
    fn default() -> Self {
        Self(broadcast::Sender::new(BEHIND))
    }
}

/// Everything a page shows of a board, for one person.
#[derive(Clone, Debug)]
pub struct BoardPage {
    pub project: Project,
    pub runs: Vec<Run>,
    /// What everyone is called.
    pub people: BTreeMap<UserId, String>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub board: Board,
    /// What causes what, only for a client. Their board has no such links, and nothing says that
    /// one of these runs across a card that they don't see.
    pub causes: Option<Vec<CausePair>>,
    /// How much was said about each card that this person sees.
    talk: BTreeMap<NodeId, i64>,
    /// Changes with the requests of this person, and of nobody else, and with new results.
    work: i64,
}

/// What is different since the last event. Empty where nothing is.
#[derive(Debug)]
pub struct BoardChange {
    /// The board's position now.
    pub seq: u64,
    pub changes: Changes,
    /// All of them.
    pub causes: Option<Vec<CausePair>>,
    pub project: Option<Project>,
    pub runs: Option<Vec<Run>>,
    pub people: Option<BTreeMap<UserId, String>>,
    pub can_undo: Option<bool>,
    pub can_redo: Option<bool>,
    /// The cards about which something new was said.
    pub talk: Vec<NodeId>,
    /// Whether something happened to what this person asked of their AI.
    pub work: bool,
}

#[derive(Debug)]
pub enum BoardEvent {
    Whole(Box<BoardPage>),
    Changed(Box<BoardChange>),
}

/// Counts as open until it is dropped.
struct Counted(UpDownCounter<i64>);

impl Counted {
    fn new() -> Self {
        let meter = global::meter("redthread");
        let open = meter.i64_up_down_counter("redthread.board.pages").build();
        open.add(1, &[]);
        Self(open)
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.add(-1, &[]);
    }
}

pub struct OpenPage {
    service: Service,
    context: AuthContext,
    campaign: CampaignId,
    news: broadcast::Receiver<News>,
    ends: Instant,
    sent: BoardPage,
    /// The first event is still to come.
    new: bool,
    _counted: Counted,
}

fn different<T: PartialEq>(before: &T, now: T) -> Option<T> {
    (*before != now).then_some(now)
}

impl Service {
    /// Passes on what Postgres tells, for as long as the server runs. Without it, open pages get
    /// their first event and nothing more.
    pub async fn follow_news(&self) {
        loop {
            let error = self.follow_until_error().await;
            tracing::warn!(%error, "live updates stopped, and start again shortly");
            tokio::time::sleep(RETRY).await;
        }
    }

    async fn follow_until_error(&self) -> StorageError {
        let mut news = match self.store.news().await {
            Ok(news) => news,
            Err(error) => return error,
        };
        // A page can have been opened before.
        let mut next = News::Unknown;
        loop {
            // Fails when no page is open.
            let _ = self.news.0.send(next);
            next = match news.next().await {
                Ok(Some(campaign)) => News::Of(campaign),
                Ok(None) => News::Unknown,
                Err(error) => return error,
            };
        }
    }

    pub async fn open_board_page(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<OpenPage> {
        // Before reading, so that nothing falls between the two.
        let news = self.news.0.subscribe();
        let (sent, _) = self.board_page(context, campaign).await?;
        let left = context.ends().duration_since(Timestamp::now());
        Ok(OpenPage {
            service: self.clone(),
            context: context.clone(),
            campaign,
            news,
            ends: Instant::now() + left.try_into().unwrap_or_default(),
            sent,
            new: true,
            _counted: Counted::new(),
        })
    }

    /// Once, for whoever doesn't stay to hear of changes.
    pub async fn read_board(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<BoardPage> {
        Ok(self.board_page(context, campaign).await?.0)
    }

    /// The page as this person sees it, and the position of their own newest change in it.
    async fn board_page(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<(BoardPage, u64)> {
        let user = context.user();
        let project = self
            .require_campaign_role(context, campaign, Role::View)
            .await?
            .project;
        let project = self
            .require_project_role(context, project, Role::View)
            .await?;
        if project.role == Role::View {
            return Ok((self.page_for_client(project, campaign).await?, 0));
        }
        let board = self.store.board(campaign).await?;
        let seq = board.seq();
        let own = self.store.records_of(campaign, user).await?;
        let newest = own.iter().rev().find(|record| record.seq <= seq);
        let newest = newest.map_or(0, |record| record.seq.0);
        let runs = self.store.runs(campaign).await?;
        let viewer = Viewer::Team(user);
        let mut talk = self.store.message_counts(campaign).await?;
        let board = visible_to(&board, viewer);
        talk.retain(|card, _| has_card(&board, *card));
        let page = BoardPage {
            project,
            runs: runs.into_iter().map(|(run, _)| run.into()).collect(),
            people: self.store.people_of(campaign).await?,
            can_undo: next_undo(&own, user).is_some(),
            can_redo: next_redo(&own, user).is_some(),
            board,
            causes: None,
            talk,
            work: self.store.work_version(campaign, user).await?,
        };
        Ok((page, newest))
    }

    /// Runs and people are only those that something public tells of.
    async fn page_for_client(&self, project: Project, campaign: CampaignId) -> Result<BoardPage> {
        let board = self.store.board(campaign).await?;
        let causes = causes_for_client(&board);
        let board = visible_to(&board, Viewer::Client);
        let (about, seen) = (board.runs(), board.people());
        let runs = self.store.runs(campaign).await?;
        let runs = runs.into_iter().map(|(run, _)| Run::from(run));
        let runs = runs.filter(|run| about.contains(&run.id));
        let mut people = self.store.people_of(campaign).await?;
        people.retain(|user, _| seen.contains(user));
        Ok(BoardPage {
            project,
            runs: (1..)
                .zip(runs)
                .map(|(at, run)| run.for_client(at))
                .collect(),
            people,
            can_undo: false,
            can_redo: false,
            board,
            causes: Some(causes),
            talk: BTreeMap::new(),
            work: 0,
        })
    }
}

impl OpenPage {
    /// Waits for something that this person sees. `None` when the page has to be opened again:
    /// the access token ran out, or the role is another one.
    pub async fn next(&mut self) -> Result<Option<BoardEvent>> {
        if self.new {
            self.new = false;
            return Ok(Some(BoardEvent::Whole(Box::new(self.sent.clone()))));
        }
        loop {
            let whole = tokio::select! {
                () = tokio::time::sleep_until(self.ends) => return Ok(None),
                whole = self.wait() => whole,
            };
            let read = self.service.board_page(&self.context, self.campaign).await;
            let (page, newest) = match read {
                Err(ServiceError::NotFound | ServiceError::Forbidden) => return Ok(None),
                read => read?,
            };
            if page.project.role != self.sent.project.role {
                return Ok(None);
            }
            let before = &self.sent;
            if whole {
                self.sent = page.clone();
                return Ok(Some(BoardEvent::Whole(Box::new(page))));
            }
            let said = page.talk.iter();
            let said = said.filter(|(card, count)| before.talk.get(card) != Some(count));
            let change = BoardChange {
                talk: said.map(|(card, _)| *card).collect(),
                work: page.work != before.work,
                seq: page.board.seq().0,
                changes: changes(&before.board, &page.board),
                causes: different(&before.causes, page.causes.clone()).flatten(),
                project: different(&before.project, page.project.clone()),
                runs: different(&before.runs, page.runs.clone()),
                people: different(&before.people, page.people.clone()),
                can_undo: different(&before.can_undo, page.can_undo),
                can_redo: different(&before.can_redo, page.can_redo),
            };
            // Their page waits for the position of their own change, also when it changed nothing
            // that shows. For anyone else, an event without one would tell of something hidden. So
            // what else is different, like a new colleague, comes with the next one.
            let own = newest > before.board.seq().0;
            let shows = !change.changes.is_empty()
                || change.causes.is_some()
                || change.runs.is_some()
                || !change.talk.is_empty()
                || change.work;
            if own || shows {
                self.sent = page;
                return Ok(Some(BoardEvent::Changed(Box::new(change))));
            }
        }
    }

    /// Waits for news of this campaign. True when the whole board is needed again.
    async fn wait(&mut self) -> bool {
        loop {
            match self.news.recv().await {
                Ok(News::Of(campaign)) if campaign == self.campaign => return false,
                Ok(News::Of(_)) => {}
                Ok(News::Unknown) | Err(RecvError::Lagged(_)) => return true,
                // Never: this page's own service holds a sender.
                Err(RecvError::Closed) => std::future::pending().await,
            }
        }
    }
}
