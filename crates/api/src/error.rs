use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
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
