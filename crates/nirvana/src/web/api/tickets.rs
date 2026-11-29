use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use nirvana_core::{Nirvana, NirvanaError, TicketConnection, TicketPage, TicketSort, TicketTarget};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::web::api::{Error, Json, Path, Query};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .route("/tickets", get(list).post(load).delete(delete_by_key))
        .route("/tickets/sync", post(sync))
        .route("/tickets/{id}", delete(delete_by_id))
}

#[derive(Serialize)]
struct Ticket {
    id: i64,
    key: String,
    title: String,
    connection_id: Option<i64>,
    last_worked_at: Option<i64>,
    synced_at: i64,
}

impl From<nirvana_core::Ticket> for Ticket {
    fn from(ticket: nirvana_core::Ticket) -> Self {
        Self {
            id: ticket.id,
            key: ticket.ticket_key,
            title: ticket.title,
            connection_id: ticket.connection_id,
            last_worked_at: Some(ticket.last_worked_at).filter(|&timestamp| timestamp != 0),
            synced_at: ticket.synced_at,
        }
    }
}

/// A ticket of a listing with the name of its connection.
#[derive(Serialize)]
struct ListedTicket {
    #[serde(flatten)]
    ticket: Ticket,
    connection: Option<String>,
}

/// A page of a ticket listing with the number of all listed tickets.
#[derive(Serialize)]
struct TicketList {
    tickets: Vec<ListedTicket>,
    total: u64,
}

#[derive(Deserialize)]
struct List {
    connection: Option<String>,
    #[serde(default)]
    no_connection: bool,
    sort: Option<String>,
    limit: Option<u64>,
    #[serde(default)]
    offset: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Key {
    key: String,
    connection: Option<String>,
}

#[derive(Deserialize)]
struct DeleteByKey {
    key: String,
    connection: Option<String>,
    #[serde(default)]
    with_slots: bool,
}

#[derive(Deserialize)]
struct DeleteById {
    #[serde(default)]
    with_slots: bool,
}

async fn list(
    State(nirvana): State<Arc<Nirvana>>,
    Query(list): Query<List>,
) -> Result<Json<TicketList>, Error> {
    let connection = match (list.connection, list.no_connection) {
        (Some(_), true) => {
            return Err(Error::new(
                StatusCode::BAD_REQUEST,
                "connection and no_connection cannot both be set",
            ));
        }
        (Some(name), false) => TicketConnection::Named(name),
        (None, true) => TicketConnection::Disconnected,
        (None, false) => TicketConnection::Any,
    };
    let sort = match list.sort {
        Some(sort) => sort.parse().map_err(NirvanaError::from)?,
        None => TicketSort::default(),
    };
    let page = match (list.limit, list.offset) {
        (Some(limit), offset) => Some(TicketPage { limit, offset }),
        (None, 0) => None,
        (None, _) => {
            return Err(Error::new(StatusCode::BAD_REQUEST, "offset requires limit"));
        }
    };
    let (tickets, total) = nirvana
        .list_tickets_paginate(connection, sort, page)
        .await?;
    let tickets = tickets
        .into_iter()
        .map(|(ticket, connection)| ListedTicket {
            ticket: ticket.into(),
            connection: connection.map(|connection| connection.name),
        })
        .collect();
    Ok(Json(TicketList { tickets, total }))
}

async fn load(
    State(nirvana): State<Arc<Nirvana>>,
    Json(load): Json<Key>,
) -> Result<Json<Ticket>, Error> {
    let ticket = nirvana
        .load_ticket(&load.key, load.connection.as_deref())
        .await?;
    info!(key = %ticket.ticket_key, connection_id = ?ticket.connection_id, "ticket loaded");
    Ok(Json(ticket.into()))
}

async fn sync(
    State(nirvana): State<Arc<Nirvana>>,
    Json(sync): Json<Key>,
) -> Result<Json<Ticket>, Error> {
    let ticket = nirvana
        .sync_ticket(&sync.key, sync.connection.as_deref())
        .await?;
    info!(key = %ticket.ticket_key, id = ticket.id, "ticket synced");
    Ok(Json(ticket.into()))
}

async fn delete_by_key(
    State(nirvana): State<Arc<Nirvana>>,
    Query(delete): Query<DeleteByKey>,
) -> Result<Json<Ticket>, Error> {
    let target = TicketTarget::Key {
        key: delete.key,
        connection: delete.connection,
    };
    let ticket = nirvana.delete_ticket(target, delete.with_slots).await?;
    info!(key = %ticket.ticket_key, id = ticket.id, "ticket deleted");
    Ok(Json(ticket.into()))
}

async fn delete_by_id(
    State(nirvana): State<Arc<Nirvana>>,
    Path(id): Path<i64>,
    Query(delete): Query<DeleteById>,
) -> Result<Json<Ticket>, Error> {
    let ticket = nirvana
        .delete_ticket(TicketTarget::Id(id), delete.with_slots)
        .await?;
    info!(key = %ticket.ticket_key, id = ticket.id, "ticket deleted");
    Ok(Json(ticket.into()))
}

#[cfg(test)]
mod tests {
    use nirvana_core::TestConnection::{Jira, Linear};
    use serde_json::{Value, json};

    use super::*;
    use crate::web::testing::TestServer;

    fn keys(tickets: &Value) -> Vec<&str> {
        tickets["tickets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|ticket| ticket["key"].as_str().unwrap())
            .collect()
    }

    #[tokio::test]
    async fn lists_tickets_by_connection_and_sort() {
        let mut server = TestServer::new(&[Linear]).await;
        server.use_connection(Some(Linear));
        let connected = server.seed_ticket("NIR-2", "Beta", 20, 0).await;
        server.use_connection(None);
        server.seed_ticket("NIR-1", "Alpha", 10, 0).await;

        let (status, tickets) = server.get("/api/tickets").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(keys(&tickets), ["NIR-2", "NIR-1"]);
        assert_eq!(
            tickets["tickets"][0],
            json!({
                "id": connected.id,
                "key": "NIR-2",
                "title": "Beta",
                "connection_id": connected.connection_id,
                "connection": Linear.name(),
                "last_worked_at": 20,
                "synced_at": 0,
            })
        );
        assert_eq!(tickets["tickets"][1]["connection"], Value::Null);
        assert_eq!(tickets["total"], 2);

        let (_, by_key) = server.get("/api/tickets?sort=key").await;
        assert_eq!(keys(&by_key), ["NIR-1", "NIR-2"]);

        let (_, named) = server.get("/api/tickets?connection=Test%20Linear").await;
        assert_eq!(keys(&named), ["NIR-2"]);

        let (_, disconnected) = server.get("/api/tickets?no_connection=true").await;
        assert_eq!(keys(&disconnected), ["NIR-1"]);

        let (sort, _) = server.get("/api/tickets?sort=nope").await;
        assert_eq!(sort, StatusCode::BAD_REQUEST);

        let (both, _) = server
            .get("/api/tickets?connection=x&no_connection=true")
            .await;
        assert_eq!(both, StatusCode::BAD_REQUEST);

        let (paged, page) = server.get("/api/tickets?limit=1&offset=1").await;
        assert_eq!(paged, StatusCode::OK);
        assert_eq!(keys(&page), ["NIR-1"]);
        assert_eq!(page["total"], 2);

        let (offset_only, _) = server.get("/api/tickets?offset=1").await;
        assert_eq!(offset_only, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn pages_through_all_tickets() {
        let server = TestServer::new(&[]).await;
        for number in 1..=52 {
            server
                .seed_ticket(&format!("NIR-{number}"), "Ticket", number, 0)
                .await;
        }

        for (offset, first, len) in [
            (0, 52, 10),
            (10, 42, 10),
            (20, 32, 10),
            (30, 22, 10),
            (40, 12, 10),
            (50, 2, 2),
        ] {
            let (status, page) = server
                .get(&format!("/api/tickets?limit=10&offset={offset}"))
                .await;
            assert_eq!(status, StatusCode::OK);
            let expected: Vec<_> = (0..len)
                .map(|index| format!("NIR-{}", first - index))
                .collect();
            assert_eq!(keys(&page), expected, "offset {offset}");
            assert_eq!(page["total"], 52);
        }

        let (status, past_end) = server.get("/api/tickets?limit=10&offset=60").await;
        assert_eq!(status, StatusCode::OK);
        assert!(keys(&past_end).is_empty());
        assert_eq!(past_end["total"], 52);
    }

    #[tokio::test]
    async fn loads_and_syncs_ticket() {
        let mut server = TestServer::new(&[Linear]).await;
        server.use_connection(Some(Linear));
        server.start_mock().await;
        server.mock_issue("NIR-1", "Loaded").await;
        server.mock_issue("NIR-2", "Synced").await;
        let stale = server.seed_ticket("NIR-2", "Stale", 0, 0).await;
        server.use_connection(None);
        server.seed_ticket("NIR-3", "Disconnected", 0, 0).await;

        let (loaded, ticket) = server.post("/api/tickets", json!({ "key": "NIR-1" })).await;
        assert_eq!(loaded, StatusCode::OK);
        assert_eq!(ticket["key"], "NIR-1");
        assert_eq!(ticket["title"], "Loaded");
        assert_eq!(ticket["last_worked_at"], Value::Null);

        let (synced, synced_ticket) = server
            .post("/api/tickets/sync", json!({ "key": "NIR-2" }))
            .await;
        assert_eq!(synced, StatusCode::OK);
        assert_eq!(synced_ticket["id"], stale.id);
        assert_eq!(synced_ticket["title"], "Synced");

        let (disconnected, _) = server
            .post("/api/tickets/sync", json!({ "key": "NIR-3" }))
            .await;
        assert_eq!(disconnected, StatusCode::CONFLICT);

        let (missing, _) = server.post("/api/tickets", json!({ "key": "NIR-4" })).await;
        assert_eq!(missing, StatusCode::NOT_FOUND);

        let (not_stored, _) = server
            .post("/api/tickets/sync", json!({ "key": "NIR-4" }))
            .await;
        assert_eq!(not_stored, StatusCode::NOT_FOUND);

        let (unknown_field, _) = server
            .post("/api/tickets", json!({ "key": "NIR-1", "conection": "x" }))
            .await;
        assert_eq!(unknown_field, StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn deletes_ticket_by_id_only_with_its_slots() {
        let mut server = TestServer::new(&[Linear]).await;
        server.use_connection(Some(Linear));
        let ticket = server.seed_ticket("NIR-1", "Alpha", 0, 0).await;
        server.seed_slot(&ticket, 0, Some(60)).await;
        let path = format!("/api/tickets/{}", ticket.id);

        let (has_slots, error) = server.delete(&path).await;
        assert_eq!(has_slots, StatusCode::CONFLICT);
        assert_eq!(error, json!({ "error": "ticket NIR-1 has 1 slots" }));

        let (deleted, body) = server.delete(&format!("{path}?with_slots=true")).await;
        assert_eq!(deleted, StatusCode::OK);
        assert_eq!(body["id"], ticket.id);

        let (missing, _) = server.delete(&path).await;
        assert_eq!(missing, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn deletes_ticket_by_key_and_connection() {
        let mut server = TestServer::new(&[Linear, Jira]).await;
        for connection in [Linear, Jira] {
            server.use_connection(Some(connection));
            server.seed_ticket("NIR-1", "Alpha", 0, 0).await;
        }

        let (ambiguous, _) = server.delete("/api/tickets?key=NIR-1").await;
        assert_eq!(ambiguous, StatusCode::CONFLICT);

        let (deleted, ticket) = server
            .delete("/api/tickets?key=NIR-1&connection=Test%20Jira")
            .await;
        assert_eq!(deleted, StatusCode::OK);
        assert_eq!(ticket["key"], "NIR-1");

        let (_, tickets) = server.get("/api/tickets").await;
        assert_eq!(keys(&tickets), ["NIR-1"]);
        assert_eq!(tickets["tickets"][0]["connection"], Linear.name());

        let (no_key, error) = server.delete("/api/tickets").await;
        assert_eq!(no_key, StatusCode::BAD_REQUEST);
        assert!(error["error"].is_string(), "{error}");
    }
}
