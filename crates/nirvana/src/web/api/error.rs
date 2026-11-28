use axum::Json;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use nirvana_core::{DomainError, IntegrationError, NirvanaError, SecretError};
use serde::Serialize;

use crate::errors::chain;

/// An API error, sent as its status and `{ "error": "<message>" }`.
#[derive(Debug)]
pub(in crate::web) struct Error {
    status: StatusCode,
    message: String,
}

impl Error {
    pub(in crate::web) fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

impl From<NirvanaError> for Error {
    fn from(error: NirvanaError) -> Self {
        let message = match &error {
            NirvanaError::Integration(e) => e.reason(),
            e => chain(e),
        };
        Self::new(status(&error), message)
    }
}

impl From<JsonRejection> for Error {
    fn from(rejection: JsonRejection) -> Self {
        Self::new(rejection.status(), rejection.body_text())
    }
}

impl From<PathRejection> for Error {
    fn from(rejection: PathRejection) -> Self {
        Self::new(rejection.status(), rejection.body_text())
    }
}

impl From<QueryRejection> for Error {
    fn from(rejection: QueryRejection) -> Self {
        Self::new(rejection.status(), rejection.body_text())
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let body = ErrorBody {
            error: self.message,
        };
        (self.status, Json(body)).into_response()
    }
}

fn status(error: &NirvanaError) -> StatusCode {
    match error {
        NirvanaError::Domain(e) => domain_status(e),
        NirvanaError::Integration(e) => integration_status(e),
        NirvanaError::Secret(e) => secret_status(e),
        NirvanaError::Config(_)
        | NirvanaError::ConfigUnavailable(_)
        | NirvanaError::Db(_)
        | NirvanaError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn domain_status(error: &DomainError) -> StatusCode {
    use DomainError::*;
    match error {
        ProfileNotFound(_)
        | ConnectionNotFound(_)
        | ConnectionIdNotFound(_)
        | TicketNotFound(_)
        | TicketIdNotFound(_)
        | SlotNotFound(_)
        | NoSlotAt
        | NoPreviousTicket => StatusCode::NOT_FOUND,
        ProfileExists(_)
        | ConnectionExists(_)
        | CredentialAlreadyIn(..)
        | NoActiveProfile
        | AlreadyTracking
        | NotTracking
        | SlotOverlap
        | SlotAlreadyPublished
        | SlotBeingPublished
        | SlotTicketLocked
        | RunningSlotJustStarted
        | TicketHasSlots(..)
        | TicketHasNoConnection(_)
        | AmbiguousTicket(..)
        | PublishDisabled(_) => StatusCode::CONFLICT,
        EmptyProfileName
        | EmptyConnectionName
        | EmptyHost
        | EmptyToken
        | MissingIdentity(_)
        | UnexpectedIdentity(_)
        | UnsupportedConnectionKind(_)
        | UnexpectedSettings(_)
        | InvalidHost(_)
        | UnsupportedTicketSort(_)
        | InvalidTimeRange
        | FutureTime
        | StartBeforeRunningSlot
        | UnknownConfigKey(_)
        | InvalidConfigValue(..)
        | ConfigKeyRequired(_) => StatusCode::BAD_REQUEST,
        MissingCredential(_) | MissingConnectionSettings(_) | PublishEntryNotFound(_) => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

fn integration_status(error: &IntegrationError) -> StatusCode {
    match error {
        IntegrationError::TicketNotFound(_) => StatusCode::NOT_FOUND,
        IntegrationError::Network(_) | IntegrationError::Api(_) | IntegrationError::Auth(_) => {
            StatusCode::BAD_GATEWAY
        }
        IntegrationError::ClientUnavailable(_)
        | IntegrationError::InvalidTimestamp(_)
        | IntegrationError::WorklogTooShort(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

fn secret_status(error: &SecretError) -> StatusCode {
    match error {
        SecretError::KeyringUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
        SecretError::InvalidEnvName | SecretError::UnsupportedStore(_) => StatusCode::BAD_REQUEST,
        SecretError::MissingEntry { .. }
        | SecretError::MissingEnv(_)
        | SecretError::Keyring(_)
        | SecretError::Join(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use axum::body::to_bytes;

    use super::*;

    async fn send(error: impl Into<NirvanaError>) -> (StatusCode, String) {
        let response = Error::from(error.into()).into_response();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn conflict_sends_its_message() {
        let (status, body) = send(DomainError::ProfileExists("work".to_string())).await;

        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body, r#"{"error":"profile 'work' already exists"}"#);
    }

    #[tokio::test]
    async fn rejected_token_is_a_bad_gateway_with_its_reason() {
        let error = IntegrationError::Auth("401 Unauthorized".to_string());

        let (status, body) = send(error).await;

        assert_eq!(status, StatusCode::BAD_GATEWAY);
        assert_eq!(
            body,
            r#"{"error":"the token was rejected (401 Unauthorized)"}"#
        );
    }

    #[tokio::test]
    async fn unavailable_keyring_is_service_unavailable() {
        let error = SecretError::KeyringUnavailable("no backend".to_string());

        let (status, _) = send(error).await;

        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn other_errors_send_their_chain() {
        let (status, body) = send(io::Error::other("disk full")).await;

        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body, r#"{"error":"I/O error: disk full"}"#);
    }
}
