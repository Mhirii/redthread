use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use redthread_core::{Actor, ItemId, OpError, Subject, Timestamp, UndoError};
use redthread_service::{LOGIN_WINDOW, QueryError, ServiceError};
use serde::Serialize;
use ts_rs::TS;

/// The front end turns the code into a sentence. No text for people leaves the API.
#[derive(Serialize, TS)]
pub(crate) struct ErrorBody {
    error: ErrorCode,
    /// What stops an undo. Only for something that the person asking can see.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    in_the_way: Option<InTheWay>,
    /// The numbers of the parts still to send, when some are missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    missing: Option<Vec<u32>>,
    /// The runs whose files are still read or analyzed, when something waits for them.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    unfinished: Option<Vec<UnfinishedRun>>,
}

#[derive(Serialize, TS)]
pub(crate) struct UnfinishedRun {
    run: String,
    /// The names of its files.
    files: Vec<String>,
}

#[derive(Serialize, TS)]
pub(crate) struct InTheWay {
    #[ts(type = r#""problem" | "node" | "link" | "paragraph" | "proposal""#)]
    kind: &'static str,
    id: String,
    /// Who changed it. Null for something that is only public now.
    #[ts(type = "import(\"./board/Actor\").Actor | null")]
    by: Option<Actor>,
    /// In milliseconds. Null when it was built on, not changed.
    #[ts(type = "number | null")]
    at: Option<Timestamp>,
}

impl InTheWay {
    fn of(error: &UndoError) -> Option<Self> {
        let (item, by, at) = match error {
            UndoError::ChangedSince { item, by, at } => (*item, Some(by), Some(*at)),
            UndoError::NeededBy { item, by } => (*item, Some(by), None),
            UndoError::Public(item) => (
                match item {
                    ItemId::Problem(id) => Subject::Problem(*id),
                    ItemId::Node(id) => Subject::Node(*id),
                    ItemId::Link(id) => Subject::Link(*id),
                },
                None,
                None,
            ),
            UndoError::NotYours
            | UndoError::Nothing
            | UndoError::AlreadyUndone
            | UndoError::Hidden
            | UndoError::Refused(_) => return None,
        };
        let (kind, id) = match item {
            Subject::Problem(id) => ("problem", id.to_string()),
            Subject::Node(id) => ("node", id.to_string()),
            Subject::Link(id) => ("link", id.to_string()),
            Subject::Paragraph(id) => ("paragraph", id.to_string()),
            Subject::Proposal(id) => ("proposal", id.to_string()),
        };
        Some(Self {
            kind,
            id,
            by: by.map(|by| (**by).clone()),
            at,
        })
    }
}

#[derive(Clone, Copy, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ErrorCode {
    BadRequest,
    NotFound,
    OtherSite,
    WrongCredentials,
    NotLoggedIn,
    TooManyAttempts,
    Forbidden,
    WrongPassword,
    WeakPassword,
    BadName,
    NameTaken,
    WrongName,
    UnsupportedFile,
    EmptyFile,
    FileTooBig,
    BadPart,
    PartBusy,
    PartsMissing,
    UnknownTimezone,
    BadEdges,
    PhasesChanged,
    TooSlow,
    FilesUnavailable,
    NotAnalyzed,
    QueryRefused,
    QueryTooSlow,
    QueryTooBig,
    QueriesBusy,
    NoDrawing,
    StillWorking,
    Internal,
    // Why a board refused a change.
    ItemNotFound,
    ChangeNotAllowed,
    EnteredByAPerson,
    NothingToDo,
    IdInUse,
    WrongKind,
    EmptyText,
    TextTooLong,
    ImpactTooHigh,
    WrongLines,
    PointOutside,
    TooManyPoints,
    QueryWithoutRun,
    WrongHome,
    NoRun,
    LeftOutOfAnotherRun,
    AlreadyDecided,
    MergedIntoItself,
    PrivateProblem,
    PrivateWithoutOwner,
    AddedBySomeoneElse,
    NotVerified,
    NotConfirmed,
    CardsNotPublic,
    AlreadyPublic,
    PairNotAllowed,
    LinkToItself,
    DuplicateLink,
    Circle,
    SameRun,
    NotInAProposal,
    DecidesItsOwnCard,
    IncompletePublishRequest,
    FromTheFuture,
    AlreadyDecidedProposal,
    Stale,
    UnprovenCard,
    NothingToUndo,
    ChangedSince,
    NeededBy,
    HiddenInTheWay,
    PublicNow,
}

#[derive(Debug)]
pub(crate) enum ApiError {
    Service(ServiceError),
    BadRequest,
    TooSlow,
    UnknownPath,
    OtherSite,
}

impl From<ServiceError> for ApiError {
    fn from(error: ServiceError) -> Self {
        Self::Service(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            Self::BadRequest => (StatusCode::BAD_REQUEST, ErrorCode::BadRequest),
            Self::TooSlow => (StatusCode::REQUEST_TIMEOUT, ErrorCode::TooSlow),
            Self::UnknownPath => (StatusCode::NOT_FOUND, ErrorCode::NotFound),
            Self::OtherSite => (StatusCode::FORBIDDEN, ErrorCode::OtherSite),
            Self::Service(error) => match error {
                ServiceError::WrongCredentials => {
                    (StatusCode::UNAUTHORIZED, ErrorCode::WrongCredentials)
                }
                ServiceError::NotLoggedIn => (StatusCode::UNAUTHORIZED, ErrorCode::NotLoggedIn),
                ServiceError::TooManyAttempts => {
                    (StatusCode::TOO_MANY_REQUESTS, ErrorCode::TooManyAttempts)
                }
                ServiceError::NotFound => (StatusCode::NOT_FOUND, ErrorCode::NotFound),
                ServiceError::Forbidden => (StatusCode::FORBIDDEN, ErrorCode::Forbidden),
                ServiceError::WrongPassword => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::WrongPassword)
                }
                ServiceError::WeakPassword(_) => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::WeakPassword)
                }
                ServiceError::BadName(_) => (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::BadName),
                ServiceError::NameTaken => (StatusCode::CONFLICT, ErrorCode::NameTaken),
                ServiceError::WrongName => (StatusCode::BAD_REQUEST, ErrorCode::WrongName),
                ServiceError::UnsupportedFile => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::UnsupportedFile)
                }
                ServiceError::EmptyFile => (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::EmptyFile),
                ServiceError::FileTooBig => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::FileTooBig)
                }
                ServiceError::NotAScript | ServiceError::BadLabel | ServiceError::BadLimits => {
                    (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
                }
                ServiceError::BadPart => (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::BadPart),
                ServiceError::UnknownTimezone => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::UnknownTimezone)
                }
                ServiceError::BadEdges(_) => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::BadEdges)
                }
                ServiceError::PhasesChanged => (StatusCode::CONFLICT, ErrorCode::PhasesChanged),
                ServiceError::PartBusy => (StatusCode::CONFLICT, ErrorCode::PartBusy),
                ServiceError::PartsMissing(_) => (StatusCode::CONFLICT, ErrorCode::PartsMissing),
                ServiceError::NotAnalyzed => (StatusCode::CONFLICT, ErrorCode::NotAnalyzed),
                ServiceError::Query(QueryError::Refused(_)) => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::QueryRefused)
                }
                ServiceError::Query(QueryError::TooSlow) => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::QueryTooSlow)
                }
                ServiceError::Query(QueryError::TooBig) => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::QueryTooBig)
                }
                ServiceError::QueriesBusy => {
                    (StatusCode::SERVICE_UNAVAILABLE, ErrorCode::QueriesBusy)
                }
                ServiceError::NoDrawing(_) => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::NoDrawing)
                }
                ServiceError::StillWorking(_) => (StatusCode::CONFLICT, ErrorCode::StillWorking),
                ServiceError::Files(_) => {
                    tracing::error!(%error, "request failed");
                    (StatusCode::SERVICE_UNAVAILABLE, ErrorCode::FilesUnavailable)
                }
                ServiceError::Board(error) | ServiceError::Undo(UndoError::Refused(error)) => {
                    match refusal(*error) {
                        Some(code) => (StatusCode::UNPROCESSABLE_ENTITY, code),
                        None => {
                            tracing::error!(%error, "request failed");
                            (StatusCode::INTERNAL_SERVER_ERROR, ErrorCode::Internal)
                        }
                    }
                }
                ServiceError::Refused(_) => (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    ErrorCode::ChangeNotAllowed,
                ),
                // Only an agent has a claim, and it hears of it in its own words.
                ServiceError::Claim(_) => (StatusCode::CONFLICT, ErrorCode::ChangeNotAllowed),
                ServiceError::Undo(error) => {
                    let code = match error {
                        UndoError::ChangedSince { .. } => ErrorCode::ChangedSince,
                        UndoError::NeededBy { .. } => ErrorCode::NeededBy,
                        UndoError::Hidden => ErrorCode::HiddenInTheWay,
                        UndoError::Public(_) => ErrorCode::PublicNow,
                        // The server finds the step, so the first two don't happen.
                        UndoError::NotYours
                        | UndoError::AlreadyUndone
                        | UndoError::Nothing
                        | UndoError::Refused(_) => ErrorCode::NothingToUndo,
                    };
                    (StatusCode::UNPROCESSABLE_ENTITY, code)
                }
                ServiceError::Query(QueryError::Unreadable | QueryError::NotStarted)
                | ServiceError::Storage(_)
                | ServiceError::Internal(_) => {
                    tracing::error!(%error, "request failed");
                    (StatusCode::INTERNAL_SERVER_ERROR, ErrorCode::Internal)
                }
            },
        };
        let in_the_way = match &self {
            Self::Service(ServiceError::Undo(error)) => InTheWay::of(error),
            _ => None,
        };
        let unfinished = match &self {
            Self::Service(ServiceError::StillWorking(runs)) => {
                let runs = runs.iter().map(|it| UnfinishedRun {
                    run: it.run.to_string(),
                    files: it.files.clone(),
                });
                Some(runs.collect())
            }
            _ => None,
        };
        let missing = match self {
            Self::Service(ServiceError::PartsMissing(missing)) => Some(missing),
            _ => None,
        };
        let body = ErrorBody {
            error: code,
            in_the_way,
            missing,
            unfinished,
        };
        let mut response = (status, Json(body)).into_response();
        if status == StatusCode::TOO_MANY_REQUESTS {
            // The longest it can take. The exact time would tell an attacker more than a person.
            response.headers_mut().insert(
                header::RETRY_AFTER,
                HeaderValue::from(LOGIN_WINDOW.as_secs()),
            );
        }
        response
    }
}

pub(crate) async fn unknown_path() -> ApiError {
    ApiError::UnknownPath
}

/// Nothing for a damaged board, which nobody can do anything about.
fn refusal(error: OpError) -> Option<ErrorCode> {
    Some(match error {
        OpError::NotFound => ErrorCode::ItemNotFound,
        OpError::NotAllowed => ErrorCode::ChangeNotAllowed,
        OpError::EnteredByAPerson => ErrorCode::EnteredByAPerson,
        OpError::Empty => ErrorCode::NothingToDo,
        OpError::IdInUse => ErrorCode::IdInUse,
        OpError::WrongKind => ErrorCode::WrongKind,
        OpError::EmptyText => ErrorCode::EmptyText,
        OpError::TextTooLong => ErrorCode::TextTooLong,
        OpError::ImpactTooHigh => ErrorCode::ImpactTooHigh,
        OpError::WrongLines => ErrorCode::WrongLines,
        OpError::PointOutside => ErrorCode::PointOutside,
        OpError::TooManyPoints => ErrorCode::TooManyPoints,
        OpError::QueryWithoutRun => ErrorCode::QueryWithoutRun,
        OpError::WrongHome => ErrorCode::WrongHome,
        OpError::NoRun => ErrorCode::NoRun,
        OpError::LeftOutOfAnotherRun => ErrorCode::LeftOutOfAnotherRun,
        OpError::AlreadyDecided => ErrorCode::AlreadyDecided,
        OpError::MergedIntoItself => ErrorCode::MergedIntoItself,
        OpError::PrivateProblem => ErrorCode::PrivateProblem,
        OpError::PrivateWithoutOwner => ErrorCode::PrivateWithoutOwner,
        OpError::AddedBySomeoneElse => ErrorCode::AddedBySomeoneElse,
        OpError::NotVerified => ErrorCode::NotVerified,
        OpError::NotConfirmed => ErrorCode::NotConfirmed,
        OpError::CardsNotPublic => ErrorCode::CardsNotPublic,
        OpError::AlreadyPublic => ErrorCode::AlreadyPublic,
        OpError::PairNotAllowed => ErrorCode::PairNotAllowed,
        OpError::LinkToItself => ErrorCode::LinkToItself,
        OpError::DuplicateLink => ErrorCode::DuplicateLink,
        OpError::Circle => ErrorCode::Circle,
        OpError::SameRun => ErrorCode::SameRun,
        OpError::NotInAProposal => ErrorCode::NotInAProposal,
        OpError::DecidesItsOwnCard => ErrorCode::DecidesItsOwnCard,
        OpError::IncompletePublishRequest => ErrorCode::IncompletePublishRequest,
        OpError::FromTheFuture => ErrorCode::FromTheFuture,
        OpError::AlreadyDecidedProposal => ErrorCode::AlreadyDecidedProposal,
        OpError::Stale => ErrorCode::Stale,
        OpError::UnprovenCard => ErrorCode::UnprovenCard,
        OpError::Damaged(_) => return None,
    })
}
