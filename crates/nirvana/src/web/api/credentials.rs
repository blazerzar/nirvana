use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use nirvana_core::{Nirvana, SecretLocation, SecretStore};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};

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
    Ok(StatusCode::NO_CONTENT)
}

async fn move_to(
    State(nirvana): State<Arc<Nirvana>>,
    Path(connection): Path<String>,
    Json(to): Json<Move>,
) -> Result<StatusCode, Error> {
    nirvana
        .move_credential(&connection, parse_store(&to.to)?)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use wiremock::matchers::{body_string_contains, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::web::api::connections::tests::{jira, linear, server};

    fn env_linear() -> Value {
        json!({
            "name": "Linear env",
            "kind": "linear",
            "host": "linear.app/nirvana",
            "storage": "env",
            "token": "NIRVANA_TOKEN",
        })
    }

    #[tokio::test]
    async fn lists_where_tokens_are_stored() {
        let server = server().await;
        server
            .post("/api/connections", jira("x.atlassian.net"))
            .await;
        let mut plaintext = linear("linear.app/nirvana");
        plaintext["storage"] = json!("plaintext");
        server.post("/api/connections", plaintext).await;
        server.post("/api/connections", env_linear()).await;

        let (status, credentials) = server.get("/api/credentials").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(credentials[0]["connection"], "Jira");
        assert_eq!(credentials[0]["storage"], "keyring");
        assert!(credentials[0]["account"].is_string(), "{credentials}");
        assert_eq!(
            credentials[1],
            json!({
                "connection": "Linear",
                "storage": "plaintext",
                "account": null,
                "variable": null,
            })
        );
        assert_eq!(
            credentials[2],
            json!({
                "connection": "Linear env",
                "storage": "env",
                "account": null,
                "variable": "NIRVANA_TOKEN",
            })
        );
        assert!(
            !credentials.to_string().contains("secret-token"),
            "{credentials}"
        );
    }

    #[tokio::test]
    async fn updated_token_is_used_by_the_next_request() {
        for storage in ["keyring", "plaintext"] {
            assert_updated_token_is_used(storage).await;
        }
    }

    async fn assert_updated_token_is_used(storage: &str) {
        let server = server().await;
        let mock = MockServer::start().await;
        let mut connection = linear(&mock.uri());
        connection["storage"] = json!(storage);
        server.post("/api/connections", connection).await;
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
            .put("/api/credentials/Linear", json!({ "token": "new-token" }))
            .await;
        let tested = server.post("/api/connections/Linear/test", json!({})).await;

        assert_eq!(updated, (StatusCode::NO_CONTENT, Value::Null), "{storage}");
        assert_eq!(tested, (StatusCode::NO_CONTENT, Value::Null), "{storage}");
    }

    #[tokio::test]
    async fn updating_an_env_credential_is_a_bad_request() {
        let server = server().await;
        server.post("/api/connections", env_linear()).await;

        let (status, _) = server
            .put("/api/credentials/Linear%20env", json!({ "token": "token" }))
            .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn updating_a_missing_credential_is_not_found() {
        let server = server().await;

        let (status, _) = server
            .put("/api/credentials/nope", json!({ "token": "token" }))
            .await;

        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn moves_token_between_stores() {
        let server = server().await;
        let mut plaintext = linear("linear.app/nirvana");
        plaintext["storage"] = json!("plaintext");
        server.post("/api/connections", plaintext).await;

        let moved = server
            .post("/api/credentials/Linear/move", json!({ "to": "keyring" }))
            .await;
        let (again, _) = server
            .post("/api/credentials/Linear/move", json!({ "to": "keyring" }))
            .await;
        let (env, _) = server
            .post("/api/credentials/Linear/move", json!({ "to": "env" }))
            .await;
        let (unknown, _) = server
            .post("/api/credentials/Linear/move", json!({ "to": "nope" }))
            .await;
        let (missing, _) = server
            .post("/api/credentials/nope/move", json!({ "to": "keyring" }))
            .await;
        let (_, credentials) = server.get("/api/credentials").await;

        assert_eq!(moved, (StatusCode::NO_CONTENT, Value::Null));
        assert_eq!(again, StatusCode::CONFLICT);
        assert_eq!(env, StatusCode::BAD_REQUEST);
        assert_eq!(unknown, StatusCode::BAD_REQUEST);
        assert_eq!(missing, StatusCode::NOT_FOUND);
        assert_eq!(credentials[0]["storage"], "keyring");
        assert!(credentials[0]["account"].is_string(), "{credentials}");
    }
}
