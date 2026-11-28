//! Test service for the tests of core and its users.
//!
//! [`TestService`] is a [`Nirvana`] opened in a temporary directory with an
//! in-memory keyring, by default with the active profile "test". It seeds
//! connections, tickets and slots, and mocks the Jira and Linear APIs.
//!
//! All connections share one mock server (see [`crate::mock`]), so two
//! connections of the same kind get the same responses.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use nirvana_entity::credential::SecretStore;
use nirvana_entity::{publish_entry, slot, ticket};
use sea_orm::{ActiveModelTrait, Set};
use tempfile::TempDir;
use wiremock::MockServer;

use crate::domain::{
    Connection, ConnectionData, ConnectionEdit, JiraSettingsEdit, Kind, LinearSettingsEdit,
    SettingsEdit, TicketConnection, TicketSort,
};
use crate::errors::NirvanaError;
use crate::mock;
use crate::paths::AppPaths;
use crate::secrets::{KEYRING_SERVICE, mock_store};
use crate::service::Nirvana;

const UNREACHABLE_HOST: &str = "http://127.0.0.1:9";

/// A connection of the test service.
#[derive(Clone, Copy)]
pub enum TestConnection {
    Linear,
    Jira,
    JiraDc,
    KeyringLinear,
    KeyringJira,
    EnvLinear,
}

impl TestConnection {
    /// Returns the name, token, kind and secret store of the connection.
    fn spec(self) -> (&'static str, &'static str, Kind, SecretStore) {
        use Kind::{JiraCloud, JiraDc, Linear};
        use SecretStore::{Env, Keyring, Plaintext};

        match self {
            Self::Linear => ("Test Linear", "linear-token", Linear, Plaintext),
            Self::Jira => ("Test Jira", "jira-token", JiraCloud, Plaintext),
            Self::JiraDc => ("Test Jira DC", "jira-dc-token", JiraDc, Plaintext),
            Self::KeyringLinear => ("Keyring Linear", "keyring-linear-token", Linear, Keyring),
            Self::KeyringJira => ("Keyring Jira", "keyring-jira-token", JiraCloud, Keyring),
            Self::EnvLinear => ("Env Linear", "NIRVANA_TEST_TOKEN", Linear, Env),
        }
    }

    pub fn name(self) -> &'static str {
        self.spec().0
    }

    pub fn token(self) -> &'static str {
        self.spec().1
    }

    fn identity(self) -> Option<String> {
        (self.spec().2 == Kind::JiraCloud).then(|| "tester@example.com".to_string())
    }
}

/// A service in a temporary directory. Seeded tickets go to the active
/// profile and the current connection, and mocked responses use the API of
/// the current connection's kind. Connections point to an unreachable host
/// until the mock server is started.
pub struct TestService {
    service: Arc<Nirvana>,
    current_connection: Option<TestConnection>,
    mock: Option<MockServer>,
    _dir: TempDir,
}

impl Deref for TestService {
    type Target = Nirvana;

    fn deref(&self) -> &Self::Target {
        &self.service
    }
}

/// Panics if the [`Nirvana`] is shared through [`TestService::nirvana`].
impl DerefMut for TestService {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::get_mut(&mut self.service).expect("the Nirvana is shared")
    }
}

impl TestService {
    /// Returns a service without profiles.
    pub async fn empty() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let service = Nirvana::open(AppPaths::in_dir(dir.path()), mock_store())
            .await
            .unwrap();
        Self {
            service: Arc::new(service),
            current_connection: None,
            mock: None,
            _dir: dir,
        }
    }

    /// Returns a service with the active profile "test" and `connections`,
    /// without a current connection.
    pub async fn new(connections: &[TestConnection]) -> Self {
        let mut service = Self::empty().await;
        service.use_profile("test").await;
        for connection in connections {
            service.seed(*connection).await;
        }
        service
    }

    /// Starts a mock server that finds no tickets unless they are mocked,
    /// and points the connections of the active profile to it.
    pub async fn start_mock(&mut self) {
        let mock = MockServer::start().await;
        mock::mount_missing_issues(&mock).await;
        for connection in self.list_connections().await.unwrap() {
            self.edit_connection(
                &connection.model.name,
                ConnectionEdit {
                    host: Some(mock.uri()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        }
        self.mock = Some(mock);
    }

    /// Returns the [`Nirvana`] of the service, for sharing it.
    pub fn nirvana(&self) -> Arc<Nirvana> {
        Arc::clone(&self.service)
    }

    fn host(&self) -> String {
        self.mock
            .as_ref()
            .map_or_else(|| UNREACHABLE_HOST.to_string(), MockServer::uri)
    }

    /// Returns the data `connection` is seeded with.
    pub fn connection_data(&self, connection: TestConnection) -> ConnectionData {
        let (name, token, kind, secret_store) = connection.spec();
        ConnectionData {
            name: name.to_string(),
            kind,
            host: self.host(),
            identity: connection.identity(),
            secret_store,
            token: token.into(),
        }
    }

    /// Adds `connection` to the active profile.
    pub async fn seed(&self, connection: TestConnection) {
        self.add_connection(self.connection_data(connection))
            .await
            .unwrap();
    }

    /// Creates the profile `name` and makes it active.
    pub async fn use_profile(&mut self, name: &str) {
        self.create_profile(name.to_string()).await.unwrap();
        self.switch_profile(name).await.unwrap();
    }

    /// Edits the settings of `connection`, keeping the ones that are `None`.
    pub async fn edit_settings(
        &self,
        connection: TestConnection,
        publish: Option<bool>,
        squash: Option<bool>,
    ) -> Result<(), NirvanaError> {
        let edit = match self.connection_data(connection).kind {
            Kind::Linear => SettingsEdit::Linear(LinearSettingsEdit { publish, squash }),
            Kind::JiraCloud | Kind::JiraDc => {
                SettingsEdit::Jira(JiraSettingsEdit { publish, squash })
            }
        };
        self.edit_connection_settings(connection.name(), edit).await
    }

    /// Makes `connection` the connection of seeded tickets, or seeds them
    /// without one.
    pub fn use_connection(&mut self, connection: Option<TestConnection>) {
        self.current_connection = connection;
    }

    /// Returns `connection` of the active profile.
    pub async fn connection(&self, connection: TestConnection) -> Connection {
        self.get_connection(connection.name()).await.unwrap()
    }

    pub async fn seed_ticket(
        &self,
        key: &str,
        title: &str,
        last_worked_at: i64,
        synced_at: i64,
    ) -> ticket::Model {
        let connection_id = match self.current_connection {
            Some(connection) => Some(self.connection(connection).await.model.id),
            None => None,
        };
        ticket::ActiveModel {
            profile_id: Set(self.find_active_profile().await.unwrap().id),
            connection_id: Set(connection_id),
            ticket_key: Set(key.to_string()),
            title: Set(title.to_string()),
            last_worked_at: Set(last_worked_at),
            synced_at: Set(synced_at),
            ..Default::default()
        }
        .insert(&self.db)
        .await
        .unwrap()
    }

    pub async fn seed_slot(
        &self,
        ticket: &ticket::Model,
        started_at: i64,
        stopped_at: Option<i64>,
    ) -> slot::Model {
        slot::ActiveModel {
            ticket_id: Set(ticket.id),
            profile_id: Set(ticket.profile_id),
            started_at: Set(started_at),
            stopped_at: Set(stopped_at),
            ..Default::default()
        }
        .insert(&self.db)
        .await
        .unwrap()
    }

    pub async fn seed_publish_entry(
        &self,
        slot: &slot::Model,
        connection: TestConnection,
        published_at: Option<i64>,
        error: Option<&str>,
        claimed_at: i64,
    ) -> publish_entry::Model {
        publish_entry::ActiveModel {
            slot_id: Set(slot.id),
            connection_id: Set(self.connection(connection).await.model.id),
            published_at: Set(published_at),
            error: Set(error.map(str::to_string)),
            claimed_at: Set(claimed_at),
        }
        .insert(&self.db)
        .await
        .unwrap()
    }

    /// Returns the keys of the tickets that `list_tickets` returns.
    pub async fn ticket_keys(&self, connection: TicketConnection, sort: TicketSort) -> Vec<String> {
        self.list_tickets(connection, sort)
            .await
            .unwrap()
            .into_iter()
            .map(|(ticket, _)| ticket.ticket_key)
            .collect()
    }

    /// Mocks the ticket `key` with `title` in the API of the current
    /// connection's kind. The ticket must be requested at least once.
    pub async fn mock_issue(&self, key: &str, title: &str) {
        let connection = self
            .current_connection
            .expect("mocks need a current connection");
        let kind = self.connection_data(connection).kind;
        mock::mock_issue(self.mock_server(), kind, key, title).await;
    }

    /// Mocks a Jira worklog of `seconds` on the ticket `key`. One such
    /// worklog is expected.
    pub async fn mock_worklog(&self, key: &str, seconds: i64) {
        mock::mock_worklog(self.mock_server(), key, seconds).await;
    }

    /// Mocks a Linear comment on the ticket `key` that logs `duration`, such
    /// as "1h 5m". One such comment is expected.
    pub async fn mock_comment(&self, key: &str, duration: &str) {
        mock::mock_comment(self.mock_server(), key, duration).await;
    }

    fn mock_server(&self) -> &MockServer {
        self.mock.as_ref().expect("mocks need start_mock")
    }

    /// Returns the paths of the requests the mock server received.
    pub async fn requested_paths(&self) -> Vec<String> {
        let mock = self.mock.as_ref().expect("requests need start_mock");
        mock.received_requests()
            .await
            .unwrap()
            .into_iter()
            .map(|request| request.url.path().to_string())
            .collect()
    }

    fn keyring_entries(&self) -> Vec<keyring_core::Entry> {
        let store = (self.keyring)().unwrap();
        store
            .search(&[("service", KEYRING_SERVICE)].into())
            .unwrap()
    }

    /// Returns the passwords stored in the keyring, sorted.
    pub fn keyring_passwords(&self) -> Vec<String> {
        let mut passwords: Vec<String> = self
            .keyring_entries()
            .into_iter()
            .filter_map(|entry| match entry.get_password() {
                Ok(password) => Some(password),
                Err(keyring_core::Error::NoEntry) => None,
                Err(e) => panic!("keyring read failed: {e}"),
            })
            .collect();
        passwords.sort();
        passwords
    }

    /// Deletes every password stored in the keyring.
    pub fn clear_keyring(&self) {
        for entry in self.keyring_entries() {
            entry.delete_credential().unwrap();
        }
    }
}
