//! Use cases and permissions.
//!
//! Every function takes an [`AuthContext`], except the ones that have no user yet or never will:
//! login, refresh, the [`Operator`]'s commands and the jobs.

mod analyzing;
mod auth;
mod banishing;
mod board;
mod campaigns;
mod corrections;
mod drawings;
mod evidence;
mod files;
mod findings;
mod incidents;
mod label;
mod live;
mod matching;
mod metrics;
mod obliterating;
mod operator;
mod password;
mod phases;
mod projects;
mod questions;
mod reading;
mod reconciling;
mod releases;
mod reports;
mod requests;
mod script_gaps;
mod searching;
mod sessions;
mod suggesting;
mod talk;
mod to_fetch;
mod token;
mod tokens;
mod workspaces;

use jiff::SignedDuration;
use redthread_core::{BadEdges, BadName, OpError, UndoError};
use redthread_storage::{StorageError, Store};

pub use analyzing::Queries;
pub use auth::{AuthContext, LOGIN_WINDOW, Login, Tokens};
pub use banishing::{BanishedProject, Obliteration, ObliterationState, ProjectContents};
pub use board::Step;
pub use campaigns::{Campaign, CampaignSla, Run};
pub use drawings::{DRAWING_COLUMNS, Drawing, Evidence};
pub use files::{Download, File, Files, RunAnalysis, RunScript};
pub use live::{BoardChange, BoardEvent, BoardPage, OpenPage};
pub use metrics::{MOST_POINTS, MetricCurve, Spread};
pub use operator::{Operator, OperatorError, WorkerJobs};
pub use password::{MIN_PASSWORD_LENGTH, WeakPassword};
pub use projects::Project;
pub use questions::QUERY_TIME;
pub use reading::Reading;
pub use reconciling::{Reconciled, WhatChanged};
pub use redthread_analysis::{
    Answer, Cell, Cut, MAX_BYTES as MAX_ANSWER_BYTES, MAX_ROWS as MAX_ANSWER_ROWS, QueryError,
    Sentence, SlaError,
};
pub use redthread_ingest::Limits;
pub use redthread_report::{Table, Wording, Words as ReportWords};
pub use redthread_storage::{Left, ObjectError, RequestRow as Request, UnfinishedRun};
pub use reports::{
    FileRun, Hidden, ReportFile, ReportFormat, StoredReport, StoredSection, StoredSentence,
    Unexplained, load_generator_decides,
};
pub use requests::{ClaimError, Outcome, Work};
pub use script_gaps::ScriptAnswer;
pub use searching::{Found, FoundCard, FoundFile};
pub use sessions::Session;
pub use suggesting::Refusal;
pub use to_fetch::DataToFetch;
pub use token::{ACCESS_LIFETIME, JwtKey, REFRESH_LIFETIME, ShortKey};
pub use tokens::{CreatedToken, Token};
pub use workspaces::Workspace;

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    /// The email or the password is wrong. Which one is never said.
    #[error("wrong email or password")]
    WrongCredentials,
    #[error("too many failed logins")]
    TooManyAttempts,
    #[error("not logged in")]
    NotLoggedIn,
    /// It doesn't exist, or this user may not know that it does.
    #[error("not found")]
    NotFound,
    #[error("the role is too low")]
    Forbidden,
    #[error("the current password is wrong")]
    WrongPassword,
    #[error(transparent)]
    WeakPassword(#[from] WeakPassword),
    #[error(transparent)]
    BadName(#[from] BadName),
    #[error("this name is taken")]
    NameTaken,
    #[error("this isn't the name of the project")]
    WrongName,
    #[error("only JTL and JMX files can be uploaded")]
    UnsupportedFile,
    #[error("the file is empty")]
    EmptyFile,
    #[error("the file is too big")]
    FileTooBig,
    #[error("this isn't a part of the file")]
    BadPart,
    #[error("this part is already being sent")]
    PartBusy,
    /// With their numbers.
    #[error("some parts are missing")]
    PartsMissing(Vec<u32>),
    #[error("there is no timezone with this name")]
    UnknownTimezone,
    #[error("only a script can be the main one")]
    NotAScript,
    #[error("this can't be a label")]
    BadLabel,
    #[error("this run has no finished result yet")]
    NotAnalyzed,
    /// With the runs and their files. Without any when newer results kept coming in.
    #[error("files of the campaign are still being read or analyzed")]
    StillWorking(Vec<UnfinishedRun>),
    /// The board refused a change.
    #[error(transparent)]
    Board(#[from] OpError),
    #[error(transparent)]
    Undo(#[from] UndoError),
    /// An AI agent can't do this, or not again.
    #[error(transparent)]
    Refused(#[from] Refusal),
    /// The claim that an AI agent sent along doesn't count, or not any more.
    #[error(transparent)]
    Claim(#[from] ClaimError),
    #[error("these can't be the limits of a campaign")]
    BadLimits,
    #[error(transparent)]
    BadEdges(#[from] BadEdges),
    #[error("the phases were guessed again since, or are about to be")]
    PhasesChanged,
    #[error(transparent)]
    Query(#[from] QueryError),
    /// As many run as may at once, and none ended in time.
    #[error("too many queries run at once")]
    QueriesBusy,
    #[error("what was read doesn't fit the drawing")]
    NoDrawing(Sentence),
    #[error(transparent)]
    Files(#[from] ObjectError),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("{0}")]
    Internal(&'static str),
}

pub type Result<T, E = ServiceError> = std::result::Result<T, E>;

#[derive(Clone)]
pub struct Service {
    store: Store,
    key: JwtKey,
    hasher: password::Hasher,
    files: Files,
    questions: questions::Places,
    news: live::Channel,
    /// How long a banished project can be brought back.
    banished_retention: SignedDuration,
}

impl Service {
    pub fn new(
        store: Store,
        key: JwtKey,
        files: Files,
        banished_retention: SignedDuration,
    ) -> Self {
        Self {
            store,
            key,
            hasher: password::Hasher::default(),
            files,
            questions: questions::Places::default(),
            news: live::Channel::default(),
            banished_retention,
        }
    }
}

/// Answers the health routes.
#[derive(Clone)]
pub struct Health(Store);

impl Health {
    pub fn new(store: Store) -> Self {
        Self(store)
    }

    pub async fn is_ready(&self) -> bool {
        self.0.is_ready().await
    }
}
