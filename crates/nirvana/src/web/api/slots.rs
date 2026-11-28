use serde::Serialize;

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
