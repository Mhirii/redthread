use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use redthread_service::{LOGIN_WINDOW, ServiceError};
use serde::Serialize;

/// The front end turns the code into a sentence. No text for people leaves the API.
#[derive(Serialize)]
pub(crate) struct ErrorBody {
    error: &'static str,
}

#[derive(Debug)]
pub(crate) enum ApiError {
    Service(ServiceError),
    BadRequest,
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
            Self::BadRequest => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::UnknownPath => (StatusCode::NOT_FOUND, "not_found"),
            Self::OtherSite => (StatusCode::FORBIDDEN, "other_site"),
            Self::Service(error) => match error {
                ServiceError::WrongCredentials => (StatusCode::UNAUTHORIZED, "wrong_credentials"),
                ServiceError::NotLoggedIn => (StatusCode::UNAUTHORIZED, "not_logged_in"),
                ServiceError::TooManyAttempts => {
                    (StatusCode::TOO_MANY_REQUESTS, "too_many_attempts")
                }
                ServiceError::NotFound => (StatusCode::NOT_FOUND, "not_found"),
                ServiceError::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
                ServiceError::WrongPassword => (StatusCode::UNPROCESSABLE_ENTITY, "wrong_password"),
                ServiceError::WeakPassword(_) => {
                    (StatusCode::UNPROCESSABLE_ENTITY, "weak_password")
                }
                ServiceError::Storage(_) | ServiceError::Internal(_) => {
                    tracing::error!(%error, "request failed");
                    (StatusCode::INTERNAL_SERVER_ERROR, "internal")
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
