use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use redthread_core::OpError;
use redthread_service::{LOGIN_WINDOW, ServiceError};
use serde::Serialize;
use ts_rs::TS;

/// The front end turns the code into a sentence. No text for people leaves the API.
#[derive(Serialize, TS)]
pub(crate) struct ErrorBody {
    error: ErrorCode,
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
    UnsupportedFile,
    EmptyFile,
    FileTooBig,
    BadPart,
    PartBusy,
    PartsMissing,
    UnknownTimezone,
    TooSlow,
    FilesUnavailable,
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
                ServiceError::UnsupportedFile => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::UnsupportedFile)
                }
                ServiceError::EmptyFile => (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::EmptyFile),
                ServiceError::FileTooBig => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::FileTooBig)
                }
                ServiceError::NotAScript | ServiceError::BadLabel => {
                    (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
                }
                ServiceError::BadPart => (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::BadPart),
                ServiceError::UnknownTimezone => {
                    (StatusCode::UNPROCESSABLE_ENTITY, ErrorCode::UnknownTimezone)
                }
                ServiceError::PartBusy => (StatusCode::CONFLICT, ErrorCode::PartBusy),
                ServiceError::PartsMissing => (StatusCode::CONFLICT, ErrorCode::PartsMissing),
                ServiceError::Files(_) => {
                    tracing::error!(%error, "request failed");
                    (StatusCode::SERVICE_UNAVAILABLE, ErrorCode::FilesUnavailable)
                }
                ServiceError::Board(error) => match refusal(*error) {
                    Some(code) => (StatusCode::UNPROCESSABLE_ENTITY, code),
                    None => {
                        tracing::error!(%error, "request failed");
                        (StatusCode::INTERNAL_SERVER_ERROR, ErrorCode::Internal)
                    }
                },
                ServiceError::Storage(_) | ServiceError::Internal(_) => {
                    tracing::error!(%error, "request failed");
                    (StatusCode::INTERNAL_SERVER_ERROR, ErrorCode::Internal)
                }
            },
        };
        let mut response = (status, Json(ErrorBody { error: code })).into_response();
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
