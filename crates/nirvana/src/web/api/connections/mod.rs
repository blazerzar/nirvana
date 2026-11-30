mod settings;

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use nirvana_core::{
    ConnectionData, ConnectionEdit, JiraSettingsEdit, Kind, LinearSettingsEdit, Nirvana,
    NirvanaError, SecretStore, SettingsEdit,
};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use settings::Settings;
use tracing::info;

use crate::web::api::credentials::parse_store;
use crate::web::api::{Error, Json, Query};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .route("/connections", get(list).post(add))
        .route("/connections/{name}", patch(edit).delete(delete))
        .route("/connections/{name}/test", post(test))
        .route("/connection-tests", post(test_new))
        .merge(settings::router())
}

#[derive(Serialize)]
struct Connection {
    id: i64,
    name: String,
    kind: &'static str,
    host: String,
    identity: Option<String>,
    storage: String,
    settings: Settings,
}

impl From<nirvana_core::Connection> for Connection {
    fn from(connection: nirvana_core::Connection) -> Self {
        Self {
            id: connection.model.id,
            name: connection.model.name,
            kind: connection.kind.as_str(),
            host: connection.model.host,
            identity: connection.model.identity,
            storage: connection.secret_store.to_string(),
            settings: Settings::from(&connection.settings),
        }
    }
}

#[derive(Deserialize)]
struct NewConnection {
    name: String,
    kind: String,
    host: String,
    identity: Option<String>,
    storage: Option<String>,
    token: SecretString,
    publish: Option<bool>,
    squash: Option<bool>,
}

#[derive(Deserialize)]
struct Edit {
    name: Option<String>,
    host: Option<String>,
    identity: Option<String>,
}

#[derive(Deserialize)]
struct List {
    profile: Option<String>,
}

#[derive(Deserialize)]
struct Delete {
    #[serde(default)]
    with_tickets: bool,
}

#[derive(Deserialize)]
struct NewConnectionTest {
    kind: String,
    host: String,
    identity: Option<String>,
    token: SecretString,
}

async fn list(
    State(nirvana): State<Arc<Nirvana>>,
    Query(list): Query<List>,
) -> Result<Json<Vec<Connection>>, Error> {
    let connections = match list.profile {
        Some(profile) => nirvana.list_profile_connections(&profile).await?,
        None => nirvana.list_connections().await?,
    };
    Ok(Json(
        connections.into_iter().map(Connection::from).collect(),
    ))
}

async fn add(
    State(nirvana): State<Arc<Nirvana>>,
    Json(new): Json<NewConnection>,
) -> Result<(StatusCode, Json<Connection>), Error> {
    let secret_store = match new.storage {
        Some(storage) => parse_store(&storage)?,
        None if nirvana.keyring_status().await.is_ok() => SecretStore::Keyring,
        None => SecretStore::Plaintext,
    };
    let kind = new.kind.parse::<Kind>().map_err(NirvanaError::from)?;
    let (publish, squash) = (new.publish, new.squash);
    let settings = match kind {
        Kind::JiraCloud | Kind::JiraDc => SettingsEdit::Jira(JiraSettingsEdit { publish, squash }),
        Kind::Linear => SettingsEdit::Linear(LinearSettingsEdit { publish, squash }),
    };
    let connection = nirvana
        .add_connection_with_settings(
            ConnectionData {
                name: new.name,
                kind,
                host: new.host,
                identity: new.identity,
                secret_store,
                token: new.token,
            },
            settings,
        )
        .await?;
    info!(
        name = %connection.model.name,
        kind = %connection.kind,
        secret_store = %connection.secret_store,
        "connection added"
    );
    Ok((StatusCode::CREATED, Json(connection.into())))
}

async fn edit(
    State(nirvana): State<Arc<Nirvana>>,
    Path(name): Path<String>,
    Json(edit): Json<Edit>,
) -> Result<StatusCode, Error> {
    let edit = ConnectionEdit {
        name: edit.name,
        host: edit.host,
        identity: edit.identity,
    };
    let changes = format!("{edit:?}");
    nirvana.edit_connection(&name, edit).await?;
    info!(%name, %changes, "connection edited");
    Ok(StatusCode::NO_CONTENT)
}

async fn delete(
    State(nirvana): State<Arc<Nirvana>>,
    Path(name): Path<String>,
    Query(delete): Query<Delete>,
) -> Result<StatusCode, Error> {
    nirvana
        .delete_connection(&name, delete.with_tickets)
        .await?;
    info!(%name, with_tickets = delete.with_tickets, "connection deleted");
    Ok(StatusCode::NO_CONTENT)
}

async fn test(
    State(nirvana): State<Arc<Nirvana>>,
    Path(name): Path<String>,
) -> Result<StatusCode, Error> {
    nirvana.test_connection(&name).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn test_new(
    State(nirvana): State<Arc<Nirvana>>,
    Json(test): Json<NewConnectionTest>,
) -> Result<StatusCode, Error> {
    let kind = test.kind.parse::<Kind>().map_err(NirvanaError::from)?;
    nirvana
        .test_new_connection(kind, &test.host, test.identity, test.token)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use nirvana_core::TestConnection::Linear;
    use nirvana_core::mock::mock_ping;
    use serde_json::{Value, json};
    use wiremock::matchers::any;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::web::testing::TestServer;

    fn jira(host: &str) -> Value {
        json!({
            "name": "Jira",
            "kind": "jira-cloud",
            "host": host,
            "identity": "me@example.com",
            "token": "secret-token",
        })
    }

    fn linear(host: &str) -> Value {
        json!({
            "name": "Linear",
            "kind": "linear",
            "host": host,
            "token": "secret-token",
        })
    }

    fn with(mut body: Value, key: &str, value: Value) -> Value {
        body[key] = value;
        body
    }

    #[tokio::test]
    async fn lists_no_connections_in_an_empty_profile() {
        let server = TestServer::new(&[]).await;

        assert_eq!(
            server.get("/api/connections").await,
            (StatusCode::OK, json!([]))
        );
    }

    #[tokio::test]
    async fn lists_connections_of_the_given_profile() {
        let mut server = TestServer::new(&[Linear]).await;
        server.use_profile("work").await;

        let (status, body) = server.get("/api/connections?profile=test").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body[0]["name"], "Test Linear");
        assert_eq!(
            server.get("/api/connections").await,
            (StatusCode::OK, json!([]))
        );
        let (status, _) = server.get("/api/connections?profile=nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn adding_without_an_active_profile_is_a_conflict() {
        let server = TestServer::empty().await;

        let added = server
            .post("/api/connections", jira("x.atlassian.net"))
            .await;

        assert_eq!(
            added,
            (
                StatusCode::CONFLICT,
                json!({ "error": "no active profile" })
            )
        );
    }

    #[tokio::test]
    async fn adds_connection_to_the_keyring_by_default() {
        let server = TestServer::new(&[]).await;

        let added = server
            .post("/api/connections", jira(" https://x.atlassian.net/ "))
            .await;
        let (_, connections) = server.get("/api/connections").await;

        let expected = json!({
            "id": 1,
            "name": "Jira",
            "kind": "jira-cloud",
            "host": "x.atlassian.net",
            "identity": "me@example.com",
            "storage": "keyring",
            "settings": { "publish": true, "squash": false },
        });
        assert_eq!(added, (StatusCode::CREATED, expected.clone()));
        assert_eq!(connections, json!([expected]));
    }

    #[tokio::test]
    async fn adds_connection_to_the_given_store() {
        let server = TestServer::new(&[]).await;
        let body = with(linear("linear.app/nirvana"), "storage", json!("plaintext"));

        let (status, added) = server.post("/api/connections", body).await;

        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(added["storage"], "plaintext");
    }

    #[tokio::test]
    async fn adds_connection_with_the_given_settings() {
        let server = TestServer::new(&[]).await;
        let body = with(linear("linear.app/nirvana"), "publish", json!(true));

        let (status, added) = server.post("/api/connections", body).await;

        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(
            added["settings"],
            json!({ "publish": true, "squash": false })
        );
    }

    #[tokio::test]
    async fn rejects_invalid_connections() {
        let server = TestServer::new(&[]).await;
        server
            .post("/api/connections", jira("x.atlassian.net"))
            .await;

        for (body, status) in [
            (
                with(linear("linear.app/x"), "storage", json!("nope")),
                StatusCode::BAD_REQUEST,
            ),
            (
                with(linear("linear.app/x"), "kind", json!("nope")),
                StatusCode::BAD_REQUEST,
            ),
            (
                with(jira("x.atlassian.net"), "identity", Value::Null),
                StatusCode::BAD_REQUEST,
            ),
            (jira("x.atlassian.net"), StatusCode::CONFLICT),
        ] {
            let (actual, error) = server.post("/api/connections", body.clone()).await;

            assert_eq!(actual, status, "{body}: {error}");
            assert!(error["error"].is_string(), "{error}");
        }
    }

    #[tokio::test]
    async fn responses_never_contain_the_token() {
        let server = TestServer::new(&[]).await;

        let (_, added) = server
            .post("/api/connections", jira("x.atlassian.net"))
            .await;
        let (_, connections) = server.get("/api/connections").await;

        for body in [added, connections] {
            assert!(!body.to_string().contains("secret-token"), "{body}");
        }
    }

    #[tokio::test]
    async fn edits_connection() {
        let server = TestServer::new(&[Linear]).await;

        let renamed = server
            .patch("/api/connections/Test%20Linear", json!({ "name": "Work" }))
            .await;
        assert_eq!(renamed, (StatusCode::NO_CONTENT, Value::Null));

        let (missing, _) = server
            .patch("/api/connections/Test%20Linear", json!({ "name": "Other" }))
            .await;
        assert_eq!(missing, StatusCode::NOT_FOUND);

        let (identity, _) = server
            .patch("/api/connections/Work", json!({ "identity": "me" }))
            .await;
        assert_eq!(identity, StatusCode::BAD_REQUEST);

        let (_, connections) = server.get("/api/connections").await;
        assert_eq!(connections[0]["name"], "Work");
    }

    #[tokio::test]
    async fn deletes_connection() {
        let server = TestServer::new(&[Linear]).await;

        let (invalid, _) = server
            .delete("/api/connections/Test%20Linear?with_tickets=nope")
            .await;
        assert_eq!(invalid, StatusCode::BAD_REQUEST);

        let deleted = server
            .delete("/api/connections/Test%20Linear?with_tickets=true")
            .await;
        assert_eq!(deleted, (StatusCode::NO_CONTENT, Value::Null));

        let (missing, _) = server.delete("/api/connections/Test%20Linear").await;
        assert_eq!(missing, StatusCode::NOT_FOUND);
        assert_eq!(
            server.get("/api/connections").await,
            (StatusCode::OK, json!([]))
        );
    }

    #[tokio::test]
    async fn tests_saved_connection() {
        let server = TestServer::new(&[]).await;
        let mock = MockServer::start().await;
        server.post("/api/connections", jira(&mock.uri())).await;

        mock_ping(&mock, Kind::JiraCloud, true).await;
        let passed = server.post("/api/connections/Jira/test", json!({})).await;
        assert_eq!(passed, (StatusCode::NO_CONTENT, Value::Null));

        mock.reset().await;
        mock_ping(&mock, Kind::JiraCloud, false).await;
        let rejected = server.post("/api/connections/Jira/test", json!({})).await;
        assert_eq!(
            rejected,
            (
                StatusCode::BAD_GATEWAY,
                json!({ "error": "the token was rejected (401 Unauthorized)" })
            )
        );
    }

    #[tokio::test]
    async fn tests_new_connection_without_saving_it() {
        let server = TestServer::new(&[]).await;
        let mock = MockServer::start().await;
        mock_ping(&mock, Kind::Linear, true).await;

        let passed = server
            .post("/api/connection-tests", linear(&mock.uri()))
            .await;

        assert_eq!(passed, (StatusCode::NO_CONTENT, Value::Null));
        assert_eq!(
            server.get("/api/connections").await,
            (StatusCode::OK, json!([]))
        );
    }

    #[tokio::test]
    async fn new_connection_test_checks_identity_before_pinging() {
        let server = TestServer::new(&[]).await;
        let mock = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&mock)
            .await;

        let body = with(jira(&mock.uri()), "identity", Value::Null);
        let (status, error) = server.post("/api/connection-tests", body).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            error,
            json!({ "error": "jira-cloud connection requires an identity" })
        );
    }
}
