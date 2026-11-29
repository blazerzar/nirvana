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

/// Sent by [`Nirvana::show_requests`](crate::Nirvana::show_requests) when
/// another GUI started and asked this one to show itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShowRequested;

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
