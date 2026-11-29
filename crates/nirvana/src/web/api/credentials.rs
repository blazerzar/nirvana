use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use nirvana_core::{Nirvana, SecretLocation, SecretStore};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::web::api::{Error, Json};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .route("/credentials", get(list))
        .route("/credentials/{connection}", put(update))
        .route("/credentials/{connection}/move", post(move_to))
}

/// Parses a secret store, accepting the same values as `--storage`.
pub(super) fn parse_store(storage: &str) -> Result<SecretStore, Error> {
    storage.parse().map_err(|_| {
        Error::new(
            StatusCode::BAD_REQUEST,
            format!("unsupported secret store: {storage}"),
        )
    })
}

/// Where the token of a connection is stored.
#[derive(Serialize)]
struct Credential {
    connection: String,
    storage: String,
    account: Option<String>,
    variable: Option<String>,
}

impl From<nirvana_core::Credential> for Credential {
    fn from(credential: nirvana_core::Credential) -> Self {
        let storage = credential.location.store().to_string();
        let (account, variable) = match credential.location {
            SecretLocation::Plaintext => (None, None),
            SecretLocation::Keyring { account } => (Some(account), None),
            SecretLocation::Env { variable } => (None, Some(variable)),
        };
        Self {
            connection: credential.connection,
            storage,
            account,
            variable,
        }
    }
}

#[derive(Deserialize)]
struct Update {
    token: SecretString,
}

#[derive(Deserialize)]
struct Move {
    to: String,
}

async fn list(State(nirvana): State<Arc<Nirvana>>) -> Result<Json<Vec<Credential>>, Error> {
    let credentials = nirvana.list_credentials().await?;
    Ok(Json(
        credentials.into_iter().map(Credential::from).collect(),
    ))
}

async fn update(
    State(nirvana): State<Arc<Nirvana>>,
    Path(connection): Path<String>,
    Json(update): Json<Update>,
) -> Result<StatusCode, Error> {
    nirvana.update_credential(&connection, update.token).await?;
    info!(name = %connection, "credential updated");
    Ok(StatusCode::NO_CONTENT)
}

async fn move_to(
    State(nirvana): State<Arc<Nirvana>>,
    Path(connection): Path<String>,
    Json(to): Json<Move>,
) -> Result<StatusCode, Error> {
    let to = parse_store(&to.to)?;
    nirvana.move_credential(&connection, to).await?;
    info!(name = %connection, %to, "credential moved");
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use nirvana_core::ConnectionData;
    use nirvana_core::TestConnection::{self, EnvLinear, KeyringJira, KeyringLinear, Linear};
    use serde_json::{Value, json};
    use wiremock::matchers::{body_string_contains, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::web::testing::TestServer;

    #[tokio::test]
    async fn lists_where_tokens_are_stored() {
        let server = TestServer::new(&[KeyringJira, Linear, EnvLinear]).await;

        let (status, credentials) = server.get("/api/credentials").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(credentials[0]["connection"], "Keyring Jira");
        assert_eq!(credentials[0]["storage"], "keyring");
        assert!(credentials[0]["account"].is_string(), "{credentials}");
        assert_eq!(
            credentials[1],
            json!({
                "connection": "Test Linear",
                "storage": "plaintext",
                "account": null,
                "variable": null,
            })
        );
        assert_eq!(
            credentials[2],
            json!({
                "connection": "Env Linear",
                "storage": "env",
                "account": null,
                "variable": EnvLinear.token(),
            })
        );
        for token in [KeyringJira.token(), Linear.token()] {
            assert!(!credentials.to_string().contains(token), "{credentials}");
        }
    }

    #[tokio::test]
    async fn updated_token_is_used_by_the_next_request() {
        for (connection, name) in [
            (KeyringLinear, "Keyring%20Linear"),
            (Linear, "Test%20Linear"),
        ] {
            assert_updated_token_is_used(connection, name).await;
        }
    }

    async fn assert_updated_token_is_used(connection: TestConnection, name: &str) {
        let server = TestServer::new(&[]).await;
        let mock = MockServer::start().await;
        server
            .add_connection(ConnectionData {
                host: mock.uri(),
                ..server.connection_data(connection)
            })
            .await
            .unwrap();
        Mock::given(method("POST"))
            .and(path("/graphql"))
            .and(header("authorization", "new-token"))
            .and(body_string_contains("viewer"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "data": { "viewer": { "id": "1" } } })),
            )
            .expect(1)
            .mount(&mock)
            .await;

        let updated = server
            .put(
                &format!("/api/credentials/{name}"),
                json!({ "token": "new-token" }),
            )
            .await;
        let tested = server
            .post(&format!("/api/connections/{name}/test"), json!({}))
            .await;

        assert_eq!(updated, (StatusCode::NO_CONTENT, Value::Null), "{name}");
        assert_eq!(tested, (StatusCode::NO_CONTENT, Value::Null), "{name}");
    }

    #[tokio::test]
    async fn updating_an_env_credential_is_a_bad_request() {
        let server = TestServer::new(&[EnvLinear]).await;

        let (status, _) = server
            .put("/api/credentials/Env%20Linear", json!({ "token": "token" }))
            .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn updating_a_missing_credential_is_not_found() {
        let server = TestServer::new(&[]).await;

        let (status, _) = server
            .put("/api/credentials/nope", json!({ "token": "token" }))
            .await;

        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn moves_token_between_stores() {
        let server = TestServer::new(&[Linear]).await;

        let moved = server
            .post(
                "/api/credentials/Test%20Linear/move",
                json!({ "to": "keyring" }),
            )
            .await;
        assert_eq!(moved, (StatusCode::NO_CONTENT, Value::Null));

        let (again, _) = server
            .post(
                "/api/credentials/Test%20Linear/move",
                json!({ "to": "keyring" }),
            )
            .await;
        assert_eq!(again, StatusCode::CONFLICT);

        let (env, _) = server
            .post(
                "/api/credentials/Test%20Linear/move",
                json!({ "to": "env" }),
            )
            .await;
        assert_eq!(env, StatusCode::BAD_REQUEST);

        let (unknown, _) = server
            .post(
                "/api/credentials/Test%20Linear/move",
                json!({ "to": "nope" }),
            )
            .await;
        assert_eq!(unknown, StatusCode::BAD_REQUEST);

        let (missing, _) = server
            .post("/api/credentials/nope/move", json!({ "to": "keyring" }))
            .await;
        assert_eq!(missing, StatusCode::NOT_FOUND);

        let (_, credentials) = server.get("/api/credentials").await;
        assert_eq!(credentials[0]["storage"], "keyring");
        assert!(credentials[0]["account"].is_string(), "{credentials}");
    }
}
