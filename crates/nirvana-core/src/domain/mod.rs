mod config;
mod connection;
mod credential;
mod info;
mod logs;
mod profile;
mod slot;
mod ticket;

pub use config::{ConfigEntry, DesktopSettings};
pub(crate) use connection::host_url;
pub use connection::{
    Connection, ConnectionData, ConnectionEdit, JiraSettings, JiraSettingsEdit, Kind,
    LinearSettings, LinearSettingsEdit, Settings, SettingsEdit,
};
pub use credential::{Credential, SecretLocation, SecretStore};
pub use info::AppInfo;
pub use logs::LogReader;
pub use profile::{ActiveProfile, Profile};
pub use slot::{
    LinkedSlot, PublishFailure, PublishResult, PublishState, PublishTarget, Slot, SlotTarget,
    StartResult, TargetState, UnpublishedSummary,
};
pub use ticket::{Ticket, TicketConnection, TicketPage, TicketSort, TicketTarget};

/// Sent by [`Nirvana::changes`](crate::Nirvana::changes) after a write
/// through core changed the config or the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataChanged;

/// Returned by [`Nirvana::listen`](crate::Nirvana::listen).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listen {
    /// This `Nirvana` listens for changes, or the socket could not be bound.
    Started,
    /// Something already listens on the change socket of the data
    /// directory, such as another GUI.
    AlreadyRunning,
}

/// How [`Nirvana::edit_slot`](crate::Nirvana::edit_slot) changes the stop
/// of a slot.
#[derive(Debug, Default)]
pub enum StopChange {
    #[default]
    Keep,
    /// Reopens the slot.
    Clear,
    At(i64),
    /// Stops the slot this many seconds after its start.
    After(i64),
}
