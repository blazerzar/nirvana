use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use nirvana_core::{Nirvana, PublishState, PublishTarget, SlotTarget, StopChange, TargetState};
use serde::{Deserialize, Deserializer, Serialize};
use tracing::info;

use crate::web::api::{Error, Json, Path, Query};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .route("/slots", get(list).post(add))
        .route("/slots/unpublished", get(unpublished))
        .route("/slots/{id}", get(show).patch(edit).delete(delete))
        .route("/slots/at/{time}", get(show_at))
}

/// A slot with its ticket.
#[derive(Serialize)]
pub(super) struct Slot {
    id: i64,
    uuid: String,
    ticket: Ticket,
    started_at: i64,
    stopped_at: Option<i64>,
    elapsed: i64,
}

#[derive(Serialize)]
struct Ticket {
    id: i64,
    connection_id: Option<i64>,
    key: String,
    title: String,
}

impl From<nirvana_core::Slot> for Slot {
    fn from(slot: nirvana_core::Slot) -> Self {
        Self {
            elapsed: slot.elapsed(),
            id: slot.model.id,
            uuid: slot.model.uuid.to_string(),
            ticket: Ticket {
                id: slot.ticket.id,
                connection_id: slot.ticket.connection_id,
                key: slot.ticket.ticket_key,
                title: slot.ticket.title,
            },
            started_at: slot.model.started_at,
            stopped_at: slot.model.stopped_at,
        }
    }
}

/// A slot of a listing with its publish state.
#[derive(Serialize)]
struct ListedSlot {
    #[serde(flatten)]
    slot: Slot,
    publish_state: &'static str,
}

/// A slot with the publish state of each target it was sent to.
#[derive(Serialize)]
struct SlotTargets {
    #[serde(flatten)]
    slot: Slot,
    targets: Vec<Target>,
}

#[derive(Serialize)]
struct Target {
    connection: String,
    state: &'static str,
    published_at: Option<i64>,
    error: Option<String>,
}

impl From<PublishTarget> for Target {
    fn from(target: PublishTarget) -> Self {
        Self {
            connection: target.connection.name,
            state: match target.state {
                TargetState::Pending => "pending",
                TargetState::Stuck => "stuck",
                TargetState::Failed => "failed",
                TargetState::Published => "published",
            },
            published_at: target.entry.published_at,
            error: target.entry.error,
        }
    }
}

fn publish_state(state: PublishState) -> &'static str {
    match state {
        PublishState::Unpublished => "unpublished",
        PublishState::Pending => "pending",
        PublishState::Failed => "failed",
        PublishState::Published => "published",
    }
}

/// The number and the summed seconds of the stopped slots that are not
/// published.
#[derive(Serialize)]
struct Unpublished {
    slots: u64,
    seconds: i64,
}

#[derive(Deserialize)]
struct List {
    from: i64,
    to: Option<i64>,
    #[serde(default)]
    by_ticket: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewSlot {
    ticket: String,
    started_at: i64,
    stopped_at: Option<i64>,
    duration: Option<i64>,
    connection: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    ticket: Option<String>,
    connection: Option<String>,
    started_at: Option<i64>,
    /// Missing keeps the stop, `null` reopens the slot.
    #[serde(default, deserialize_with = "present")]
    stopped_at: Option<Option<i64>>,
    duration: Option<i64>,
}

/// Deserializes a field that is present, so a missing field stays `None`
/// and `null` becomes `Some(None)`.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

fn both_stop_and_duration() -> Error {
    Error::new(
        StatusCode::BAD_REQUEST,
        "stopped_at and duration cannot both be set",
    )
}

fn stop_after(started_at: i64, duration: i64) -> Result<i64, Error> {
    started_at
        .checked_add(duration)
        .ok_or_else(|| Error::new(StatusCode::BAD_REQUEST, "duration is too large"))
}

async fn list(
    State(nirvana): State<Arc<Nirvana>>,
    Query(list): Query<List>,
) -> Result<Json<Vec<ListedSlot>>, Error> {
    if list.to.is_some_and(|to| to <= list.from) {
        return Err(Error::new(StatusCode::BAD_REQUEST, "to must be after from"));
    }
    let slots = nirvana
        .list_slots(list.from, list.to, list.by_ticket)
        .await?
        .into_iter()
        .map(|(listed, state)| ListedSlot {
            slot: listed.slot.into(),
            publish_state: publish_state(state),
        })
        .collect();
    Ok(Json(slots))
}

async fn unpublished(State(nirvana): State<Arc<Nirvana>>) -> Result<Json<Unpublished>, Error> {
    let summary = nirvana.unpublished_summary().await?;
    Ok(Json(Unpublished {
        slots: summary.slots,
        seconds: summary.seconds,
    }))
}

async fn add(
    State(nirvana): State<Arc<Nirvana>>,
    Json(new): Json<NewSlot>,
) -> Result<(StatusCode, Json<Slot>), Error> {
    let stopped_at = match (new.stopped_at, new.duration) {
        (Some(stopped_at), None) => stopped_at,
        (None, Some(duration)) => stop_after(new.started_at, duration)?,
        (Some(_), Some(_)) => return Err(both_stop_and_duration()),
        (None, None) => {
            return Err(Error::new(
                StatusCode::BAD_REQUEST,
                "stopped_at or duration is required",
            ));
        }
    };
    let slot = nirvana
        .add_slot(
            &new.ticket,
            new.started_at,
            stopped_at,
            new.connection.as_deref(),
        )
        .await?;
    info!(
        key = %slot.ticket.ticket_key,
        slot_id = slot.model.id,
        started_at = new.started_at,
        stopped_at,
        "slot added"
    );
    Ok((StatusCode::CREATED, Json(slot.into())))
}

async fn show(
    State(nirvana): State<Arc<Nirvana>>,
    Path(id): Path<i64>,
) -> Result<Json<SlotTargets>, Error> {
    targets(&nirvana, SlotTarget::Id(id)).await
}

async fn show_at(
    State(nirvana): State<Arc<Nirvana>>,
    Path(time): Path<i64>,
) -> Result<Json<SlotTargets>, Error> {
    targets(&nirvana, SlotTarget::At(time)).await
}

async fn targets(nirvana: &Nirvana, target: SlotTarget) -> Result<Json<SlotTargets>, Error> {
    let (slot, targets) = nirvana.get_slot_targets(target).await?;
    Ok(Json(SlotTargets {
        slot: slot.into(),
        targets: targets.into_iter().map(Target::from).collect(),
    }))
}

async fn edit(
    State(nirvana): State<Arc<Nirvana>>,
    Path(id): Path<i64>,
    Json(edit): Json<Edit>,
) -> Result<Json<Slot>, Error> {
    if edit.connection.is_some() && edit.ticket.is_none() {
        return Err(Error::new(
            StatusCode::BAD_REQUEST,
            "connection requires ticket",
        ));
    }
    let stopped_at = match (edit.stopped_at, edit.duration) {
        (Some(_), Some(_)) => return Err(both_stop_and_duration()),
        (Some(None), None) => StopChange::Clear,
        (Some(Some(stopped_at)), None) => StopChange::At(stopped_at),
        (None, Some(duration)) => StopChange::After(duration),
        (None, None) => StopChange::Keep,
    };
    let slot = nirvana
        .edit_slot(
            id,
            edit.ticket.as_deref(),
            edit.connection.as_deref(),
            edit.started_at,
            stopped_at,
        )
        .await?;
    info!(
        key = %slot.ticket.ticket_key,
        slot_id = slot.model.id,
        started_at = slot.model.started_at,
        stopped_at = slot.model.stopped_at,
        "slot edited"
    );
    Ok(Json(slot.into()))
}

async fn delete(
    State(nirvana): State<Arc<Nirvana>>,
    Path(id): Path<i64>,
) -> Result<StatusCode, Error> {
    let (slot, state) = nirvana.get_slot(SlotTarget::Id(id)).await?;
    nirvana.delete_slot(id).await?;
    info!(key = %slot.ticket.ticket_key, slot_id = slot.model.id, ?state, "slot deleted");
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use nirvana_core::TestConnection;
    use serde_json::{Value, json};

    use super::*;
    use crate::web::testing::TestServer;

    const HOUR: i64 = 3600;

    async fn server_with_tickets(keys: &[&str]) -> TestServer {
        let mut server = TestServer::new(&[TestConnection::Linear]).await;
        server.use_connection(Some(TestConnection::Linear));
        for key in keys {
            server.seed_ticket(key, &format!("{key} title"), 0, 0).await;
        }
        server
    }

    fn hours_ago(hours: i64) -> i64 {
        Utc::now().timestamp() - hours * HOUR
    }

    fn keys(slots: &Value) -> Vec<&str> {
        slots
            .as_array()
            .unwrap()
            .iter()
            .map(|slot| slot["ticket"]["key"].as_str().unwrap())
            .collect()
    }

    #[tokio::test]
    async fn lists_slots_with_their_publish_state() {
        let server = server_with_tickets(&[]).await;
        let first = server.seed_ticket("NIR-1", "First", 0, 0).await;
        let second = server.seed_ticket("NIR-2", "Second", 0, 0).await;
        let published = server
            .seed_slot(&first, hours_ago(5), Some(hours_ago(4)))
            .await;
        server
            .seed_slot(&second, hours_ago(4), Some(hours_ago(3)))
            .await;
        server
            .seed_slot(&first, hours_ago(3), Some(hours_ago(2)))
            .await;
        server
            .seed_publish_entry(
                &published,
                TestConnection::Linear,
                Some(hours_ago(1)),
                None,
                hours_ago(1),
            )
            .await;

        let (status, slots) = server
            .get(&format!("/api/slots?from={}", hours_ago(6)))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(keys(&slots), ["NIR-1", "NIR-2", "NIR-1"]);
        assert_eq!(slots[0]["publish_state"], "published");
        assert_eq!(slots[1]["publish_state"], "unpublished");
        assert_eq!(slots[0]["id"], published.id);

        let (_, by_ticket) = server
            .get(&format!("/api/slots?from={}&by_ticket=true", hours_ago(6)))
            .await;
        assert_eq!(keys(&by_ticket), ["NIR-1", "NIR-1", "NIR-2"]);

        let (_, later) = server
            .get(&format!("/api/slots?from={}", hours_ago(4) + 1))
            .await;
        assert_eq!(keys(&later), ["NIR-1"]);

        let (missing, error) = server.get("/api/slots").await;
        assert_eq!(missing, StatusCode::BAD_REQUEST);
        assert!(error["error"].is_string(), "{error}");

        let inverted = server
            .get(&format!(
                "/api/slots?from={}&to={}",
                hours_ago(1),
                hours_ago(2)
            ))
            .await;
        assert_eq!(
            inverted,
            (
                StatusCode::BAD_REQUEST,
                json!({ "error": "to must be after from" })
            )
        );
    }

    #[tokio::test]
    async fn sums_unpublished_slots() {
        let server = server_with_tickets(&[]).await;
        let ticket = server.seed_ticket("NIR-1", "First", 0, 0).await;
        let published = server
            .seed_slot(&ticket, hours_ago(6), Some(hours_ago(5)))
            .await;
        server
            .seed_publish_entry(
                &published,
                TestConnection::Linear,
                Some(hours_ago(1)),
                None,
                hours_ago(1),
            )
            .await;
        server
            .seed_slot(&ticket, hours_ago(5), Some(hours_ago(4)))
            .await;
        server
            .seed_slot(&ticket, hours_ago(3), Some(hours_ago(1)))
            .await;
        server.seed_slot(&ticket, hours_ago(1), None).await;

        let response = server.get("/api/slots/unpublished").await;

        assert_eq!(
            response,
            (StatusCode::OK, json!({ "slots": 2, "seconds": 3 * HOUR }))
        );
    }

    #[tokio::test]
    async fn adds_slot_with_a_stop_or_a_duration() {
        let server = server_with_tickets(&["NIR-1"]).await;
        let started_at = hours_ago(4);

        let (stopped, by_stop) = server
            .post(
                "/api/slots",
                json!({ "ticket": "NIR-1", "started_at": started_at, "stopped_at": started_at + HOUR }),
            )
            .await;
        assert_eq!(stopped, StatusCode::CREATED);
        assert_eq!(by_stop["stopped_at"], started_at + HOUR);
        assert_eq!(by_stop["elapsed"], HOUR);

        let (lasted, by_duration) = server
            .post(
                "/api/slots",
                json!({ "ticket": "NIR-1", "started_at": started_at + 2 * HOUR, "duration": 1800 }),
            )
            .await;
        assert_eq!(lasted, StatusCode::CREATED);
        assert_eq!(by_duration["stopped_at"], started_at + 2 * HOUR + 1800);
    }

    #[tokio::test]
    async fn rejects_invalid_new_slots() {
        let server = server_with_tickets(&["NIR-1"]).await;
        let started_at = hours_ago(4);
        server
            .post(
                "/api/slots",
                json!({ "ticket": "NIR-1", "started_at": started_at, "duration": HOUR }),
            )
            .await;

        for (body, status, error) in [
            (
                json!({ "ticket": "NIR-1", "started_at": started_at }),
                StatusCode::BAD_REQUEST,
                "stopped_at or duration is required",
            ),
            (
                json!({ "ticket": "NIR-1", "started_at": started_at, "stopped_at": started_at + 60, "duration": 60 }),
                StatusCode::BAD_REQUEST,
                "stopped_at and duration cannot both be set",
            ),
            (
                json!({ "ticket": "NIR-1", "started_at": started_at, "duration": i64::MAX }),
                StatusCode::BAD_REQUEST,
                "duration is too large",
            ),
            (
                json!({ "ticket": "NIR-1", "started_at": started_at + 60, "duration": 60 }),
                StatusCode::CONFLICT,
                "slot overlaps an existing slot",
            ),
        ] {
            assert_eq!(
                server.post("/api/slots", body).await,
                (status, json!({ "error": error }))
            );
        }

        let (unknown, _) = server
            .post(
                "/api/slots",
                json!({ "ticket": "NIR-1", "started_at": started_at, "stop": started_at + 60 }),
            )
            .await;
        assert_eq!(unknown, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn shows_slot_with_its_targets() {
        let server = server_with_tickets(&[]).await;
        let ticket = server.seed_ticket("NIR-1", "First", 0, 0).await;
        let slot = server
            .seed_slot(&ticket, hours_ago(3), Some(hours_ago(2)))
            .await;
        server
            .seed_publish_entry(
                &slot,
                TestConnection::Linear,
                None,
                Some("ticket not found"),
                hours_ago(1),
            )
            .await;
        let target = json!([{
            "connection": TestConnection::Linear.name(),
            "state": "failed",
            "published_at": null,
            "error": "ticket not found",
        }]);

        let (by_id, shown) = server.get(&format!("/api/slots/{}", slot.id)).await;
        assert_eq!(by_id, StatusCode::OK);
        assert_eq!(shown["id"], slot.id);
        assert_eq!(shown["targets"], target);

        let (at, shown_at) = server
            .get(&format!("/api/slots/at/{}", hours_ago(3) + 60))
            .await;
        assert_eq!(at, StatusCode::OK);
        assert_eq!(shown_at["id"], slot.id);

        let (empty, _) = server.get(&format!("/api/slots/at/{}", hours_ago(1))).await;
        assert_eq!(empty, StatusCode::NOT_FOUND);

        let (missing, _) = server.get("/api/slots/999").await;
        assert_eq!(missing, StatusCode::NOT_FOUND);

        let (invalid, error) = server.get("/api/slots/nope").await;
        assert_eq!(invalid, StatusCode::BAD_REQUEST);
        assert!(error["error"].is_string(), "{error}");
    }

    #[tokio::test]
    async fn edits_slot_and_reopens_it() {
        let server = server_with_tickets(&["NIR-2"]).await;
        let ticket = server.seed_ticket("NIR-1", "First", 0, 0).await;
        let started_at = hours_ago(3);
        let slot = server
            .seed_slot(&ticket, started_at, Some(hours_ago(2)))
            .await;
        let path = format!("/api/slots/{}", slot.id);

        let (changed, edited) = server
            .patch(&path, json!({ "ticket": "NIR-2", "duration": 1800 }))
            .await;
        assert_eq!(changed, StatusCode::OK);
        assert_eq!(edited["ticket"]["key"], "NIR-2");
        assert_eq!(edited["stopped_at"], started_at + 1800);

        let (moved, moved_start) = server
            .patch(
                &path,
                json!({ "started_at": started_at + 60, "duration": 60 }),
            )
            .await;
        assert_eq!(moved, StatusCode::OK);
        assert_eq!(moved_start["stopped_at"], started_at + 120);

        let (kept, kept_stop) = server.patch(&path, json!({})).await;
        assert_eq!(kept, StatusCode::OK);
        assert_eq!(kept_stop["stopped_at"], started_at + 120);

        let (reopened, running) = server.patch(&path, json!({ "stopped_at": null })).await;
        assert_eq!(reopened, StatusCode::OK);
        assert_eq!(running["stopped_at"], Value::Null);
    }

    #[tokio::test]
    async fn rejects_invalid_edits() {
        let server = server_with_tickets(&[]).await;
        let ticket = server.seed_ticket("NIR-1", "First", 0, 0).await;
        let slot = server
            .seed_slot(&ticket, hours_ago(3), Some(hours_ago(2)))
            .await;
        let path = format!("/api/slots/{}", slot.id);

        let both = server
            .patch(&path, json!({ "stopped_at": hours_ago(1), "duration": 60 }))
            .await;
        assert_eq!(
            both,
            (
                StatusCode::BAD_REQUEST,
                json!({ "error": "stopped_at and duration cannot both be set" })
            )
        );

        let (before, _) = server
            .patch(&path, json!({ "stopped_at": hours_ago(4) }))
            .await;
        assert_eq!(before, StatusCode::BAD_REQUEST);

        let (missing, _) = server
            .patch("/api/slots/999", json!({ "duration": 60 }))
            .await;
        assert_eq!(missing, StatusCode::NOT_FOUND);

        let connection = server
            .patch(
                &path,
                json!({ "connection": TestConnection::Linear.name() }),
            )
            .await;
        assert_eq!(
            connection,
            (
                StatusCode::BAD_REQUEST,
                json!({ "error": "connection requires ticket" })
            )
        );

        let overflow = server.patch(&path, json!({ "duration": i64::MAX })).await;
        assert_eq!(
            overflow,
            (
                StatusCode::BAD_REQUEST,
                json!({ "error": "slot time cannot be in the future" })
            )
        );

        let (unknown, _) = server.patch(&path, json!({ "stop": null })).await;
        assert_eq!(unknown, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn deletes_slot() {
        let server = server_with_tickets(&[]).await;
        let ticket = server.seed_ticket("NIR-1", "First", 0, 0).await;
        let slot = server
            .seed_slot(&ticket, hours_ago(3), Some(hours_ago(2)))
            .await;
        let path = format!("/api/slots/{}", slot.id);

        let deleted = server.delete(&path).await;
        assert_eq!(deleted, (StatusCode::NO_CONTENT, Value::Null));

        let (again, _) = server.delete(&path).await;
        assert_eq!(again, StatusCode::NOT_FOUND);
    }
}
