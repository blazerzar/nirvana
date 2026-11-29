use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::routing::post;
use nirvana_core::{Nirvana, PublishFailure, PublishResult};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::web::api::slots::Slot;
use crate::web::api::{Error, Json};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new().route("/publish", post(publish))
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Publish {
    from: Option<i64>,
    to: Option<i64>,
    target: Option<String>,
    #[serde(default)]
    retry: bool,
}

#[derive(Serialize)]
struct Published {
    published: Vec<Slot>,
    failed: Vec<Failure>,
}

#[derive(Serialize)]
struct Failure {
    slot: Slot,
    error: String,
}

impl From<PublishResult> for Published {
    fn from(result: PublishResult) -> Self {
        Self {
            published: result.published.into_iter().map(Slot::from).collect(),
            failed: result
                .failed
                .into_iter()
                .map(|PublishFailure { slot, error }| Failure {
                    slot: slot.into(),
                    error,
                })
                .collect(),
        }
    }
}

async fn publish(
    State(nirvana): State<Arc<Nirvana>>,
    publish: Option<Json<Publish>>,
) -> Result<Json<Published>, Error> {
    let publish = publish.map(|Json(publish)| publish).unwrap_or_default();
    let result = nirvana
        .publish_slots(
            publish.from,
            publish.to,
            publish.target.as_deref(),
            publish.retry,
        )
        .await?;
    info!(
        published = result.published.len(),
        failed = result.failed.len(),
        target = ?publish.target,
        retry = publish.retry,
        "slots published"
    );
    Ok(Json(result.into()))
}

#[cfg(test)]
mod tests {
    use axum::http::{Method, StatusCode};
    use chrono::Utc;
    use nirvana_core::TestConnection::{Jira, Linear};
    use serde_json::{Value, json};

    use crate::web::testing::TestServer;

    const HOUR: i64 = 3600;

    fn ids(slots: &Value) -> Vec<i64> {
        slots
            .as_array()
            .unwrap()
            .iter()
            .map(|slot| slot["id"].as_i64().unwrap())
            .collect()
    }

    #[tokio::test]
    async fn publishes_nothing_without_slots() {
        let server = TestServer::new(&[Jira]).await;

        assert_eq!(
            server.post("/api/publish", json!({})).await,
            (StatusCode::OK, json!({ "published": [], "failed": [] }))
        );
        assert_eq!(
            server.send(Method::POST, "/api/publish", None).await,
            (StatusCode::OK, json!({ "published": [], "failed": [] }))
        );
    }

    #[tokio::test]
    async fn rejects_unknown_fields() {
        let server = TestServer::new(&[Jira]).await;

        let (status, _) = server
            .post("/api/publish", json!({ "connection": Jira.name() }))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn publishes_slots_and_retries_failed_ones() {
        let mut server = TestServer::new(&[Jira]).await;
        server.use_connection(Some(Jira));
        server.start_mock().await;
        let now = Utc::now().timestamp();
        let sent = server.seed_ticket("KAR-1", "Sent", 0, 0).await;
        let rejected = server.seed_ticket("KAR-2", "Rejected", 0, 0).await;
        let first = server
            .seed_slot(&sent, now - 3 * HOUR, Some(now - 2 * HOUR))
            .await;
        let second = server
            .seed_slot(&rejected, now - 2 * HOUR, Some(now - HOUR))
            .await;
        server.mock_worklog("KAR-1", HOUR).await;

        let (status, result) = server
            .post("/api/publish", json!({ "from": now - 4 * HOUR }))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ids(&result["published"]), [first.id]);
        assert_eq!(result["failed"][0]["slot"]["id"], second.id);
        assert!(result["failed"][0]["error"].is_string(), "{result}");

        let (_, again) = server
            .post("/api/publish", json!({ "from": now - 4 * HOUR }))
            .await;
        assert_eq!(again, json!({ "published": [], "failed": [] }));

        let (_, retried) = server
            .post(
                "/api/publish",
                json!({ "from": now - 4 * HOUR, "retry": true }),
            )
            .await;
        assert_eq!(retried["failed"][0]["slot"]["id"], second.id);

        let (_, slots) = server
            .get(&format!("/api/slots?from={}", now - 4 * HOUR))
            .await;
        assert_eq!(slots[0]["publish_state"], "published");
        assert_eq!(slots[1]["publish_state"], "failed");
    }

    #[tokio::test]
    async fn publishing_to_a_target_that_does_not_publish_is_a_conflict() {
        let server = TestServer::new(&[Linear]).await;

        let (status, error) = server
            .post("/api/publish", json!({ "target": Linear.name() }))
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            error,
            json!({ "error": format!("publishing is disabled for connection '{}'", Linear.name()) })
        );
    }
}
