use std::str::FromStr;

pub use nirvana_entity::ticket::Model as Ticket;

use crate::errors::DomainError;

#[derive(Clone, Debug, Default)]
pub enum TicketConnection {
    #[default]
    Any,
    Named(String),
    Connected,
    Disconnected,
}

#[derive(Clone, Debug)]
pub enum TicketTarget {
    Key {
        key: String,
        connection: Option<String>,
    },
    Id(i64),
}

/// A page of a ticket listing: at most `limit` tickets after skipping
/// `offset` of them.
#[derive(Clone, Copy, Debug)]
pub struct TicketPage {
    pub limit: u64,
    pub offset: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub enum TicketSort {
    Key,
    Title,
    Connection,
    #[default]
    LastWorked,
    Synced,
}

impl TicketSort {
    pub const ALL: [Self; 5] = [
        Self::Key,
        Self::Title,
        Self::Connection,
        Self::LastWorked,
        Self::Synced,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Key => "key",
            Self::Title => "title",
            Self::Connection => "connection",
            Self::LastWorked => "last-worked",
            Self::Synced => "synced",
        }
    }
}

impl FromStr for TicketSort {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|sort| sort.as_str() == s)
            .ok_or_else(|| DomainError::UnsupportedTicketSort(s.to_string()))
    }
}
