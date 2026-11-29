use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use nirvana_core::{Nirvana, StartResult};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::web::api::slots::Slot;
use crate::web::api::{Error, Json};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .route("/tracking/status", get(status))
        .route("/tracking/start", post(start))
        .route("/tracking/stop", post(stop))
        .route("/tracking/resume", post(resume))
        .route("/tracking/switch", post(switch))
}

#[derive(Serialize)]
struct Status {
    running: Option<Slot>,
}

#[derive(Serialize)]
struct Started {
    started: Slot,
    stopped: Option<Slot>,
}

impl From<StartResult> for Started {
    fn from(result: StartResult) -> Self {
        Self {
            started: result.started.into(),
            stopped: result.stopped.map(Slot::from),
        }
    }
}

#[derive(Deserialize)]
struct Start {
    ticket: String,
    at: Option<i64>,
    connection: Option<String>,
}

#[derive(Deserialize)]
struct At {
    at: Option<i64>,
}

impl At {
    /// Returns the time of an optional body.
    fn of(body: Option<Json<Self>>) -> Option<i64> {
        body.and_then(|Json(body)| body.at)
    }
}

async fn status(State(nirvana): State<Arc<Nirvana>>) -> Result<Json<Status>, Error> {
    let running = nirvana.running_slot().await?.map(Slot::from);
    Ok(Json(Status { running }))
}

async fn start(
    State(nirvana): State<Arc<Nirvana>>,
    Json(start): Json<Start>,
) -> Result<Json<Started>, Error> {
    let result = nirvana
        .start_slot(&start.ticket, start.at, start.connection.as_deref())
        .await?;
    let slot = &result.started;
    info!(
        key = %slot.ticket.ticket_key,
        slot_id = slot.model.id,
        started_at = slot.model.started_at,
        "slot started"
    );
    Ok(Json(result.into()))
}

async fn stop(
    State(nirvana): State<Arc<Nirvana>>,
    stop: Option<Json<At>>,
) -> Result<Json<Option<Slot>>, Error> {
    let stopped = nirvana.stop_slot(At::of(stop)).await?;
    if let Some(slot) = &stopped {
        info!(
            key = %slot.ticket.ticket_key,
            slot_id = slot.model.id,
            stopped_at = slot.model.stopped_at,
            "slot stopped"
        );
    }
    Ok(Json(stopped.map(Slot::from)))
}

async fn resume(
    State(nirvana): State<Arc<Nirvana>>,
    resume: Option<Json<At>>,
) -> Result<Json<Slot>, Error> {
    let started = nirvana.resume_slot(At::of(resume)).await?;
    info!(
        key = %started.ticket.ticket_key,
        slot_id = started.model.id,
        started_at = started.model.started_at,
        "slot resumed"
    );
    Ok(Json(started.into()))
}

async fn switch(
    State(nirvana): State<Arc<Nirvana>>,
    switch: Option<Json<At>>,
) -> Result<Json<Started>, Error> {
    let result = nirvana.switch_slot(At::of(switch)).await?;
    let slot = &result.started;
    info!(
        key = %slot.ticket.ticket_key,
        slot_id = slot.model.id,
        started_at = slot.model.started_at,
        "slot switched"
    );
    Ok(Json(result.into()))
}

#[cfg(test)]
mod tests {
    use axum::http::{Method, StatusCode};
    use chrono::Utc;
    use nirvana_core::TestConnection;
    use serde_json::{Value, json};

    use crate::web::testing::TestServer;

    async fn server_with_tickets(keys: &[&str]) -> TestServer {
        let mut server = TestServer::new(&[TestConnection::Linear]).await;
        server.use_connection(Some(TestConnection::Linear));
        for key in keys {
            server.seed_ticket(key, &format!("{key} title"), 0, 0).await;
        }
        server
    }

    fn minutes_ago(minutes: i64) -> i64 {
        Utc::now().timestamp() - minutes * 60
    }

    async fn post_without_body(server: &TestServer, path: &str) -> (StatusCode, Value) {
        server.send(Method::POST, path, None).await
    }

    #[tokio::test]
    async fn status_without_tracking_has_no_running_slot() {
        let server = server_with_tickets(&[]).await;

        assert_eq!(
            server.get("/api/tracking/status").await,
            (StatusCode::OK, json!({ "running": null }))
        );
    }

    #[tokio::test]
    async fn starts_shows_and_stops_a_slot() {
        let server = server_with_tickets(&["NIR-1"]).await;
        let at = minutes_ago(10);

        let (started, body) = server
            .post(
                "/api/tracking/start",
                json!({ "ticket": "NIR-1", "at": at }),
            )
            .await;
        assert_eq!(started, StatusCode::OK);
        assert_eq!(body["stopped"], Value::Null);
        assert_eq!(body["started"]["ticket"]["key"], "NIR-1");
        assert_eq!(body["started"]["ticket"]["title"], "NIR-1 title");
        assert_eq!(body["started"]["started_at"], at);
        assert_eq!(body["started"]["stopped_at"], Value::Null);
        assert!(body["started"]["uuid"].is_string(), "{body}");

        let (_, status) = server.get("/api/tracking/status").await;
        assert_eq!(status["running"]["id"], body["started"]["id"]);

        let (stopped, slot) = post_without_body(&server, "/api/tracking/stop").await;
        assert_eq!(stopped, StatusCode::OK);
        assert_eq!(slot["id"], body["started"]["id"]);
        assert!(slot["stopped_at"].is_i64(), "{slot}");
        assert!(slot["elapsed"].as_i64().unwrap() >= 600, "{slot}");

        assert_eq!(
            post_without_body(&server, "/api/tracking/stop").await,
            (StatusCode::OK, Value::Null)
        );
    }

    #[tokio::test]
    async fn stops_at_a_given_time() {
        let server = server_with_tickets(&["NIR-1"]).await;
        let at = minutes_ago(10);
        server
            .post(
                "/api/tracking/start",
                json!({ "ticket": "NIR-1", "at": minutes_ago(20) }),
            )
            .await;

        let (status, slot) = server.post("/api/tracking/stop", json!({ "at": at })).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(slot["stopped_at"], at);
        assert_eq!(slot["elapsed"], 600);
    }

    #[tokio::test]
    async fn starts_a_ticket_of_the_given_connection() {
        let mut server = TestServer::new(&[TestConnection::Linear, TestConnection::Jira]).await;
        for connection in [TestConnection::Linear, TestConnection::Jira] {
            server.use_connection(Some(connection));
            server.seed_ticket("NIR-1", "NIR-1 title", 0, 0).await;
        }
        let jira = server.connection(TestConnection::Jira).await.model.id;

        let (ambiguous, _) = server
            .post("/api/tracking/start", json!({ "ticket": "NIR-1" }))
            .await;
        assert_eq!(ambiguous, StatusCode::CONFLICT);

        let (status, body) = server
            .post(
                "/api/tracking/start",
                json!({ "ticket": "NIR-1", "connection": TestConnection::Jira.name() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["started"]["ticket"]["connection_id"], jira);
    }

    #[tokio::test]
    async fn rejects_tracking_without_an_active_profile() {
        let server = TestServer::empty().await;

        let (status, _) = server.get("/api/tracking/status").await;
        assert_eq!(status, StatusCode::CONFLICT);

        let (stop, _) = post_without_body(&server, "/api/tracking/stop").await;
        assert_eq!(stop, StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn starting_while_tracking_stops_the_running_slot() {
        let server = server_with_tickets(&["NIR-1", "NIR-2"]).await;
        let (_, first) = server
            .post(
                "/api/tracking/start",
                json!({ "ticket": "NIR-1", "at": minutes_ago(10) }),
            )
            .await;

        let (status, second) = server
            .post("/api/tracking/start", json!({ "ticket": "NIR-2" }))
            .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(second["started"]["ticket"]["key"], "NIR-2");
        assert_eq!(second["stopped"]["id"], first["started"]["id"]);
    }

    #[tokio::test]
    async fn loads_a_ticket_that_is_not_stored() {
        let mut server = server_with_tickets(&[]).await;
        server.start_mock().await;
        server.mock_issue("NIR-7", "Loaded title").await;

        let (status, body) = server
            .post("/api/tracking/start", json!({ "ticket": "NIR-7" }))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["started"]["ticket"]["title"], "Loaded title");

        let (missing, _) = server
            .post("/api/tracking/start", json!({ "ticket": "NIR-8" }))
            .await;
        assert_eq!(missing, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn rejects_a_start_in_the_future() {
        let server = server_with_tickets(&["NIR-1"]).await;
        let at = minutes_ago(-10);

        let (status, error) = server
            .post(
                "/api/tracking/start",
                json!({ "ticket": "NIR-1", "at": at }),
            )
            .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            error,
            json!({ "error": "slot time cannot be in the future" })
        );
    }

    #[tokio::test]
    async fn resumes_the_previous_ticket() {
        let server = server_with_tickets(&["NIR-1"]).await;

        let (none, _) = post_without_body(&server, "/api/tracking/resume").await;
        assert_eq!(none, StatusCode::NOT_FOUND);

        server
            .post(
                "/api/tracking/start",
                json!({ "ticket": "NIR-1", "at": minutes_ago(20) }),
            )
            .await;
        let (tracking, _) = post_without_body(&server, "/api/tracking/resume").await;
        assert_eq!(tracking, StatusCode::CONFLICT);

        server
            .post("/api/tracking/stop", json!({ "at": minutes_ago(10) }))
            .await;
        let (resumed, slot) = post_without_body(&server, "/api/tracking/resume").await;
        assert_eq!(resumed, StatusCode::OK);
        assert_eq!(slot["ticket"]["key"], "NIR-1");
        assert_eq!(slot["stopped_at"], Value::Null);
    }

    #[tokio::test]
    async fn switches_to_the_previous_ticket() {
        let server = server_with_tickets(&["NIR-1", "NIR-2"]).await;

        let (not_tracking, _) = post_without_body(&server, "/api/tracking/switch").await;
        assert_eq!(not_tracking, StatusCode::CONFLICT);

        server
            .post(
                "/api/tracking/start",
                json!({ "ticket": "NIR-1", "at": minutes_ago(20) }),
            )
            .await;
        let (_, second) = server
            .post(
                "/api/tracking/start",
                json!({ "ticket": "NIR-2", "at": minutes_ago(10) }),
            )
            .await;
        let (switched, body) = post_without_body(&server, "/api/tracking/switch").await;
        assert_eq!(switched, StatusCode::OK);
        assert_eq!(body["started"]["ticket"]["key"], "NIR-1");
        assert_eq!(body["stopped"]["id"], second["started"]["id"]);
    }
}
