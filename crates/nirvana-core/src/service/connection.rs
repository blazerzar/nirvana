//! Connections.
//!
//! A connection belongs to a profile and points to a backend such as Jira.
//! Its token is stored in the `credentials` table, either as plaintext or as
//! the account of a keyring entry. Hosts are stored normalized, without
//! scheme or trailing slash.

use nirvana_entity::connection::Entity as ConnectionEntity;
use nirvana_entity::profile::Entity as ProfileEntity;
use nirvana_entity::{
    connection, credential, jira_settings, linear_settings, publish_entry, slot, ticket,
};
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ConnectionTrait, DatabaseConnection, DbErr, EntityTrait, ModelTrait, NotSet,
    QueryFilter, QueryOrder, QuerySelect, QueryTrait, Set, SqlErr, TransactionTrait,
};
use secrecy::SecretString;
use tracing::debug;

use crate::domain::{
    Connection, ConnectionData, ConnectionEdit, JiraSettingsEdit, Kind, LinearSettingsEdit,
    SecretStore, Settings, SettingsEdit,
};
use crate::errors::{DomainError, NirvanaError};
use crate::integration::Integration;
use crate::secrets::{delete_from_keychain, store_secret};
use crate::service::Nirvana;

impl Nirvana {
    /// Adds a connection to the active profile and stores its token in the
    /// chosen secret store.
    ///
    /// A keyring entry is removed again if the connection cannot be saved.
    ///
    /// # Errors
    ///
    /// Returns an error if the name, host or token is empty, a Jira Cloud
    /// connection has no identity, a Jira DC or Linear connection has one, no
    /// profile is active, the config is unavailable, the profile already has a
    /// connection with that name, the token cannot be stored or the database
    /// insert fails.
    pub async fn add_connection(
        &self,
        connection: ConnectionData,
    ) -> Result<Connection, NirvanaError> {
        let settings = match connection.kind {
            Kind::JiraCloud | Kind::JiraDc => SettingsEdit::Jira(JiraSettingsEdit::default()),
            Kind::Linear => SettingsEdit::Linear(LinearSettingsEdit::default()),
        };
        self.add_connection_with_settings(connection, settings)
            .await
    }

    /// Adds a connection like [`Nirvana::add_connection`], saved together
    /// with `settings`. Settings that are `None` get their defaults.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`Nirvana::add_connection`], or an error if the
    /// settings do not match the kind of the connection.
    pub async fn add_connection_with_settings(
        &self,
        connection: ConnectionData,
        settings: SettingsEdit,
    ) -> Result<Connection, NirvanaError> {
        connection.validate()?;
        if !matches!(
            (connection.kind, &settings),
            (Kind::JiraCloud | Kind::JiraDc, SettingsEdit::Jira(_))
                | (Kind::Linear, SettingsEdit::Linear(_))
        ) {
            return Err(DomainError::UnexpectedSettings(connection.kind).into());
        }
        let ConnectionData {
            name,
            kind,
            host,
            identity,
            secret_store,
            token,
        } = connection;
        let host = normalize_host(&host)?;
        let profile = self.find_active_profile().await?;

        debug!(%name, %kind, %secret_store, "adding connection");
        let secret = store_secret(&self.keyring, &profile.name, &name, secret_store, token).await?;

        let model = connection::ActiveModel {
            name: Set(name.clone()),
            kind: Set(kind.as_str().to_string()),
            host: Set(host),
            identity: Set(identity.map(|identity| identity.trim().to_owned())),
            profile_id: Set(profile.id),
            ..Default::default()
        };
        let credential = credential::ActiveModel {
            secret_store: Set(secret_store),
            credential: Set(secret.clone()),
            ..Default::default()
        };
        let added = insert_connection(&self.db, model, credential, kind, settings)
            .await
            .map_err(|e| match e.sql_err() {
                Some(SqlErr::UniqueConstraintViolation(_)) => {
                    NirvanaError::from(DomainError::ConnectionExists(name))
                }
                _ => e.into(),
            });
        if added.is_err() && secret_store == SecretStore::Keyring {
            delete_from_keychain(&self.keyring, secret).await;
        }
        if added.is_ok() {
            self.notify().await;
        }

        added
    }

    /// Changes the name, host or identity of the connection named `name` in
    /// the active profile. Fields that are `None` are kept. The keyring entry
    /// keeps its account, so the token stays readable after a rename.
    ///
    /// # Errors
    ///
    /// Returns an error if the new name or host is empty, the identity is empty for
    /// Jira Cloud or given for Jira DC or Linear, no profile is active, the
    /// config is unavailable, the connection does not exist, the profile
    /// already has a connection with the new name or a database query fails.
    pub async fn edit_connection(
        &self,
        name: &str,
        edit: ConnectionEdit,
    ) -> Result<(), NirvanaError> {
        if edit
            .name
            .as_deref()
            .is_some_and(|name| name.trim().is_empty())
        {
            return Err(DomainError::EmptyConnectionName.into());
        }
        let host = edit.host.as_deref().map(normalize_host).transpose()?;

        let profile = self.find_active_profile().await?;
        let Some(connection) =
            ConnectionEntity::find_by_name_in_profile((name.to_owned(), profile.id))
                .one(&self.db)
                .await?
        else {
            return Err(DomainError::ConnectionNotFound(name.to_owned()).into());
        };
        if edit.identity.is_some() {
            let kind: Kind = connection.kind.parse()?;
            kind.validate_identity(edit.identity.as_deref())?;
        }

        let mut connection: connection::ActiveModel = connection.into();
        if let Some(new_name) = &edit.name {
            connection.name = Set(new_name.clone());
        }
        if let Some(host) = host {
            connection.host = Set(host);
        }
        if let Some(identity) = edit.identity {
            connection.identity = Set(Some(identity.trim().to_owned()));
        }
        connection
            .update(&self.db)
            .await
            .map_err(|e| match (e.sql_err(), edit.name) {
                (Some(SqlErr::UniqueConstraintViolation(_)), Some(new_name)) => {
                    NirvanaError::from(DomainError::ConnectionExists(new_name))
                }
                _ => e.into(),
            })?;
        self.notify().await;
        Ok(())
    }

    /// Changes the settings of the connection named `name` in the active
    /// profile. Settings that are `None` in the edit are kept.
    ///
    /// # Errors
    ///
    /// Returns an error if no profile is active, the config is unavailable,
    /// the connection does not exist, the edit does not match its kind, its
    /// settings row is missing or a database query fails.
    pub async fn edit_connection_settings(
        &self,
        name: &str,
        edit: SettingsEdit,
    ) -> Result<(), NirvanaError> {
        let profile = self.find_active_profile().await?;
        let Some(connection) =
            ConnectionEntity::find_by_name_in_profile((name.to_owned(), profile.id))
                .one(&self.db)
                .await?
        else {
            return Err(DomainError::ConnectionNotFound(name.to_owned()).into());
        };

        let kind: Kind = connection.kind.parse()?;
        let edited = match (kind, edit) {
            (Kind::JiraCloud | Kind::JiraDc, SettingsEdit::Jira(edit)) => {
                let mut settings: jira_settings::ActiveModel =
                    jira_settings::Entity::find_by_id(connection.id)
                        .one(&self.db)
                        .await?
                        .ok_or(DomainError::MissingConnectionSettings(connection.id))?
                        .into();
                if let Some(publish) = edit.publish {
                    settings.publish = Set(publish);
                }
                if let Some(squash) = edit.squash {
                    settings.squash = Set(squash);
                }
                settings.update(&self.db).await?;
                Ok(())
            }
            (Kind::Linear, SettingsEdit::Linear(edit)) => {
                let mut settings: linear_settings::ActiveModel =
                    linear_settings::Entity::find_by_id(connection.id)
                        .one(&self.db)
                        .await?
                        .ok_or(DomainError::MissingConnectionSettings(connection.id))?
                        .into();
                if let Some(publish) = edit.publish {
                    settings.publish = Set(publish);
                }
                if let Some(squash) = edit.squash {
                    settings.squash = Set(squash);
                }
                settings.update(&self.db).await?;
                Ok(())
            }
            (Kind::JiraCloud | Kind::JiraDc, SettingsEdit::Linear(_))
            | (Kind::Linear, SettingsEdit::Jira(_)) => {
                Err(DomainError::UnexpectedSettings(kind).into())
            }
        };
        if edited.is_ok() {
            self.notify().await;
        }
        edited
    }

    /// Returns the connections of the active profile, oldest first.
    ///
    /// # Errors
    ///
    /// Returns an error if no profile is active, the config is unavailable,
    /// a connection has invalid settings or no credential, or the database
    /// query fails.
    pub async fn list_connections(&self) -> Result<Vec<Connection>, NirvanaError> {
        let profile = self.find_active_profile().await?;
        self.find_connections(profile.id).await
    }

    /// Returns the connections of the profile named `name`, oldest first.
    ///
    /// # Errors
    ///
    /// Returns an error if the profile does not exist, a connection has
    /// invalid settings or no credential, or the database query fails.
    pub async fn list_profile_connections(
        &self,
        name: &str,
    ) -> Result<Vec<Connection>, NirvanaError> {
        let profile = ProfileEntity::find_by_name(name)
            .one(&self.db)
            .await?
            .ok_or_else(|| DomainError::ProfileNotFound(name.to_owned()))?;
        self.find_connections(profile.id).await
    }

    /// Returns the connection named `name` in the active profile.
    ///
    /// # Errors
    ///
    /// Returns an error if no profile is active, the config is unavailable,
    /// the connection does not exist, has invalid settings or no credential,
    /// or the database query fails.
    pub async fn get_connection(&self, name: &str) -> Result<Connection, NirvanaError> {
        let profile = self.find_active_profile().await?;
        let connection = ConnectionEntity::load()
            .with(credential::Entity)
            .with(jira_settings::Entity)
            .with(linear_settings::Entity)
            .filter(connection::COLUMN.profile_id.eq(profile.id))
            .filter(connection::COLUMN.name.eq(name))
            .one(&self.db)
            .await?
            .ok_or_else(|| DomainError::ConnectionNotFound(name.to_owned()))?;
        Ok(Connection::new(connection)?)
    }

    pub(super) async fn find_connection(&self, id: i64) -> Result<Connection, NirvanaError> {
        let connection = ConnectionEntity::load()
            .with(credential::Entity)
            .with(jira_settings::Entity)
            .with(linear_settings::Entity)
            .filter(connection::COLUMN.id.eq(id))
            .one(&self.db)
            .await?
            .ok_or(DomainError::ConnectionIdNotFound(id))?;
        Ok(Connection::new(connection)?)
    }

    pub(super) async fn find_connections(
        &self,
        profile_id: i64,
    ) -> Result<Vec<Connection>, NirvanaError> {
        Ok(ConnectionEntity::load()
            .with(credential::Entity)
            .with(jira_settings::Entity)
            .with(linear_settings::Entity)
            .filter(connection::COLUMN.profile_id.eq(profile_id))
            .order_by_asc(connection::COLUMN.id)
            .all(&self.db)
            .await?
            .into_iter()
            .map(Connection::new)
            .collect::<Result<_, _>>()?)
    }

    /// Deletes the connection named `name` from the active profile with its
    /// credential, settings and publish entries, and removes its keyring
    /// entry.
    ///
    /// With `delete_tickets` its tickets are deleted with their slots.
    /// Otherwise its tickets are kept without a connection. A keyring entry
    /// that cannot be removed is only logged.
    ///
    /// # Errors
    ///
    /// Returns an error if no profile is active, the config is unavailable,
    /// the connection does not exist or a database query fails.
    pub async fn delete_connection(
        &self,
        name: &str,
        delete_tickets: bool,
    ) -> Result<(), NirvanaError> {
        let profile = self.find_active_profile().await?;
        let txn = self.db.begin().await?;
        let Some((connection, credential)) =
            ConnectionEntity::find_by_name_in_profile((name.to_owned(), profile.id))
                .find_also_related(credential::Entity)
                .one(&txn)
                .await?
        else {
            return Err(DomainError::ConnectionNotFound(name.to_owned()).into());
        };

        publish_entry::Entity::delete_many()
            .filter(publish_entry::COLUMN.connection_id.eq(connection.id))
            .exec(&txn)
            .await?;
        if delete_tickets {
            let tickets = ticket::Entity::find()
                .select_only()
                .column(ticket::Column::Id)
                .filter(ticket::COLUMN.connection_id.eq(connection.id))
                .into_query();
            slot::Entity::delete_many()
                .filter(slot::COLUMN.ticket_id.in_subquery(tickets))
                .exec(&txn)
                .await?;
            ticket::Entity::delete_many()
                .filter(ticket::COLUMN.connection_id.eq(connection.id))
                .exec(&txn)
                .await?;
        } else {
            ticket::Entity::update_many()
                .col_expr(ticket::Column::ConnectionId, Expr::value(None::<i64>))
                .filter(ticket::COLUMN.connection_id.eq(connection.id))
                .exec(&txn)
                .await?;
        }
        connection.delete(&txn).await?;
        txn.commit().await?;

        if let Some(credential) = credential
            && credential.secret_store == SecretStore::Keyring
        {
            delete_from_keychain(&self.keyring, credential.credential).await;
        }
        self.notify().await;
        Ok(())
    }

    /// Tests a connection that is not saved by pinging its backend with
    /// `token`. The database and the keyring are not used.
    ///
    /// # Errors
    ///
    /// Returns an error if a Jira Cloud connection has no identity, a Jira DC
    /// or Linear connection has one, the host is empty or invalid, the HTTP client
    /// is unavailable, or the backend cannot be reached or rejects the token.
    pub async fn test_new_connection(
        &self,
        kind: Kind,
        host: &str,
        identity: Option<String>,
        token: SecretString,
    ) -> Result<(), NirvanaError> {
        let identity = identity.map(|identity| identity.trim().to_owned());
        kind.validate_identity(identity.as_deref())?;
        let host = normalize_host(host)?;

        debug!(%kind, %host, "testing new connection");
        Integration::new(kind, &host, identity, self.http()?, token)?
            .test_connection()
            .await?;
        Ok(())
    }

    /// Tests the connection named `name` in the active profile by reading its
    /// token and pinging its backend.
    ///
    /// # Errors
    ///
    /// Returns an error if no profile is active, the config is unavailable,
    /// the connection does not exist, a Jira Cloud connection has no
    /// identity, the token cannot be read, the HTTP client is unavailable,
    /// the backend cannot be reached or rejects the token, or a database
    /// query fails.
    pub async fn test_connection(&self, name: &str) -> Result<(), NirvanaError> {
        let connection = self.get_connection(name).await?;

        debug!(%name, kind = %connection.kind, "testing connection");
        self.integration(&connection)
            .await?
            .test_connection()
            .await?;
        Ok(())
    }
}

/// Finds the connection named `name` in the profile.
pub(super) async fn find_connection_in_profile(
    db: &impl ConnectionTrait,
    profile_id: i64,
    name: String,
) -> Result<connection::Model, NirvanaError> {
    ConnectionEntity::find_by_name_in_profile((name.clone(), profile_id))
        .one(db)
        .await?
        .ok_or_else(|| DomainError::ConnectionNotFound(name).into())
}

/// Inserts the connection with its credential and the default settings of
/// its kind in one transaction.
async fn insert_connection(
    db: &DatabaseConnection,
    model: connection::ActiveModel,
    mut credential: credential::ActiveModel,
    kind: Kind,
    settings: SettingsEdit,
) -> Result<Connection, DbErr> {
    let txn = db.begin().await?;
    let model = model.insert(&txn).await?;
    credential.connection_id = Set(model.id);
    let credential = credential.insert(&txn).await?;
    let settings = match settings {
        SettingsEdit::Jira(edit) => Settings::Jira(
            jira_settings::ActiveModel {
                connection_id: Set(model.id),
                publish: edit.publish.map_or(NotSet, Set),
                squash: edit.squash.map_or(NotSet, Set),
            }
            .insert(&txn)
            .await?
            .into(),
        ),
        SettingsEdit::Linear(edit) => Settings::Linear(
            linear_settings::ActiveModel {
                connection_id: Set(model.id),
                publish: edit.publish.map_or(NotSet, Set),
                squash: edit.squash.map_or(NotSet, Set),
            }
            .insert(&txn)
            .await?
            .into(),
        ),
    };
    txn.commit().await?;
    Ok(Connection {
        model,
        kind,
        settings,
        secret_store: credential.secret_store,
    })
}

/// Trims `url` and strips `https://` and a trailing slash, ignoring the case
/// of the scheme. `http://` is kept in lowercase, so the host is reached over
/// HTTP. Fails if nothing is left of the host.
fn normalize_host(url: &str) -> Result<String, DomainError> {
    let s = url.trim();
    let (scheme, host) = if let Some(host) = strip_scheme(s, "https://") {
        ("", host)
    } else if let Some(host) = strip_scheme(s, "http://") {
        ("http://", host)
    } else {
        ("", s)
    };
    let host = host.strip_suffix('/').unwrap_or(host);
    match host.is_empty() {
        true => Err(DomainError::EmptyHost),
        false => Ok(format!("{scheme}{host}")),
    }
}

fn strip_scheme<'a>(url: &'a str, scheme: &str) -> Option<&'a str> {
    let prefix = url.get(..scheme.len())?;
    prefix
        .eq_ignore_ascii_case(scheme)
        .then(|| &url[scheme.len()..])
}

#[cfg(test)]
mod tests {
    use secrecy::ExposeSecret;

    use super::*;
    use crate::domain::{JiraSettingsEdit, LinearSettings};
    use crate::secrets::read_credential;
    use crate::service::test_service::TestConnection::{Jira, KeyringJira, Linear};
    use crate::service::test_service::{TestConnection, TestService};

    fn keyring_data(name: &str) -> ConnectionData {
        ConnectionData {
            name: name.to_string(),
            kind: Kind::JiraCloud,
            host: "https://other.atlassian.net/".to_string(),
            identity: Some("tester@example.com".to_string()),
            secret_store: SecretStore::Keyring,
            token: "keyring-token".into(),
        }
    }

    async fn connection_names(service: &Nirvana) -> Vec<String> {
        service
            .active_profile()
            .await
            .unwrap()
            .connections
            .into_iter()
            .map(|connection| connection.model.name)
            .collect()
    }

    async fn settings_of(service: &TestService, connection: TestConnection) -> (bool, bool) {
        match service.connection(connection).await.settings {
            Settings::Jira(settings) => (settings.publish, settings.squash),
            Settings::Linear(settings) => (settings.publish, settings.squash),
        }
    }

    async fn publish_entries(service: &Nirvana) -> Vec<(i64, i64)> {
        publish_entry::Entity::find()
            .all(&service.db)
            .await
            .unwrap()
            .into_iter()
            .map(|entry| (entry.slot_id, entry.connection_id))
            .collect()
    }

    #[tokio::test]
    async fn add_connection_adds_to_active_profile() {
        let mut service = TestService::new(&[Jira]).await;
        service.use_profile("work").await;
        let work = service.find_active_profile().await.unwrap();

        let added = service
            .add_connection(keyring_data("Work Jira"))
            .await
            .unwrap();

        assert_eq!(added.model.profile_id, work.id);
        assert_eq!(added.model.host, "other.atlassian.net");
        assert_eq!(added.kind, Kind::JiraCloud);
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
    }

    #[tokio::test]
    async fn add_connection_allows_same_name_in_another_profile() {
        let mut service = TestService::new(&[Jira]).await;
        service.use_profile("work").await;

        let added = service
            .add_connection(ConnectionData {
                secret_store: SecretStore::Plaintext,
                ..keyring_data("Test Jira")
            })
            .await;

        assert!(added.is_ok());
    }

    #[tokio::test]
    async fn keyring_connection_stores_account_and_reads_token() {
        let service = TestService::new(&[Jira]).await;
        let connection = service
            .add_connection(keyring_data("Keyring Jira"))
            .await
            .unwrap();
        let credential = credential::Entity::find_by_id(connection.model.id)
            .one(&service.db)
            .await
            .unwrap()
            .unwrap()
            .credential;

        let key = credential
            .strip_prefix("nirvana_test_Keyring Jira_")
            .unwrap();
        assert_eq!(key.len(), 8);
        assert!(key.chars().all(|c| c.is_ascii_hexdigit()));

        let token = read_credential(&service.keyring, connection.model.id, &service.db)
            .await
            .unwrap();
        assert_eq!(token.expose_secret(), "keyring-token");
    }

    #[tokio::test]
    async fn rejected_keyring_connection_leaves_no_entry() {
        let service = TestService::new(&[Jira, KeyringJira]).await;

        let result = service
            .add_connection(ConnectionData {
                token: "duplicate-token".into(),
                ..service.connection_data(KeyringJira)
            })
            .await;

        assert!(matches!(
            result,
            Err(NirvanaError::Domain(DomainError::ConnectionExists(_)))
        ));
        assert_eq!(service.keyring_passwords(), [KeyringJira.token()]);
    }

    #[tokio::test]
    async fn add_connection_rejects_duplicate_name() {
        let service = TestService::new(&[Jira]).await;

        let result = service
            .add_connection(ConnectionData {
                secret_store: SecretStore::Plaintext,
                ..keyring_data("Test Jira")
            })
            .await;

        assert!(matches!(
            result,
            Err(NirvanaError::Domain(DomainError::ConnectionExists(name))) if name == "Test Jira"
        ));
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
    }

    #[tokio::test]
    async fn add_connection_rejects_empty_name() {
        let service = TestService::new(&[Jira]).await;

        let result = service.add_connection(keyring_data(" ")).await;

        assert!(matches!(
            result,
            Err(NirvanaError::Domain(DomainError::EmptyConnectionName))
        ));
        assert!(service.keyring_passwords().is_empty());
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
    }

    #[tokio::test]
    async fn add_connection_rejects_empty_host() {
        let service = TestService::new(&[Jira]).await;

        let result = service
            .add_connection(ConnectionData {
                host: "https://".to_string(),
                ..keyring_data("Keyring Jira")
            })
            .await;

        assert!(matches!(
            result,
            Err(NirvanaError::Domain(DomainError::EmptyHost))
        ));
        assert!(service.keyring_passwords().is_empty());
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
    }

    #[tokio::test]
    async fn add_connection_rejects_empty_token() {
        let service = TestService::new(&[Jira]).await;

        let result = service
            .add_connection(ConnectionData {
                token: " ".into(),
                ..keyring_data("Keyring Jira")
            })
            .await;

        assert!(matches!(
            result,
            Err(NirvanaError::Domain(DomainError::EmptyToken))
        ));
        assert!(service.keyring_passwords().is_empty());
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
    }

    #[tokio::test]
    async fn add_connection_rejects_jira_cloud_without_identity() {
        let service = TestService::new(&[Jira]).await;

        for identity in [None, Some(" ".to_string())] {
            let result = service
                .add_connection(ConnectionData {
                    identity,
                    ..keyring_data("Cloud Jira")
                })
                .await;

            assert!(matches!(
                result,
                Err(NirvanaError::Domain(DomainError::MissingIdentity(
                    Kind::JiraCloud
                )))
            ));
        }
        assert!(service.keyring_passwords().is_empty());
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
    }

    #[tokio::test]
    async fn add_connection_rejects_jira_dc_with_identity() {
        let service = TestService::new(&[Jira]).await;

        let result = service
            .add_connection(ConnectionData {
                kind: Kind::JiraDc,
                ..keyring_data("DC Jira")
            })
            .await;

        assert!(matches!(
            result,
            Err(NirvanaError::Domain(DomainError::UnexpectedIdentity(
                Kind::JiraDc
            )))
        ));
        assert!(service.keyring_passwords().is_empty());
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
    }

    #[tokio::test]
    async fn add_connection_adds_jira_dc_without_identity() {
        let service = TestService::new(&[Jira]).await;

        let added = service
            .add_connection(ConnectionData {
                kind: Kind::JiraDc,
                identity: None,
                ..keyring_data("DC Jira")
            })
            .await
            .unwrap();

        assert_eq!(added.kind, Kind::JiraDc);
        assert_eq!(added.model.identity, None);
    }

    #[tokio::test]
    async fn add_connection_rejects_linear_with_identity() {
        let service = TestService::new(&[Jira]).await;

        let result = service
            .add_connection(ConnectionData {
                kind: Kind::Linear,
                ..keyring_data("Linear")
            })
            .await;

        assert!(matches!(
            result,
            Err(NirvanaError::Domain(DomainError::UnexpectedIdentity(
                Kind::Linear
            )))
        ));
        assert!(service.keyring_passwords().is_empty());
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
    }

    #[tokio::test]
    async fn add_connection_adds_linear_with_default_settings() {
        let service = TestService::new(&[Jira]).await;

        let added = service
            .add_connection(ConnectionData {
                kind: Kind::Linear,
                identity: None,
                ..keyring_data("Linear")
            })
            .await
            .unwrap();

        assert_eq!(added.kind, Kind::Linear);
        assert_eq!(added.model.identity, None);
        assert!(matches!(
            added.settings,
            Settings::Linear(LinearSettings {
                publish: false,
                squash: false
            })
        ));
        assert!(
            jira_settings::Entity::find_by_id(added.model.id)
                .one(&service.db)
                .await
                .unwrap()
                .is_none()
        );
        let loaded = service.active_profile().await.unwrap().connections;
        assert!(matches!(
            loaded[1].settings,
            Settings::Linear(LinearSettings {
                publish: false,
                squash: false
            })
        ));
    }

    #[tokio::test]
    async fn edit_connection_renames_and_keeps_keyring_token() {
        let service = TestService::new(&[Jira, KeyringJira]).await;
        let added = service.connection(KeyringJira).await;

        service
            .edit_connection(
                "Keyring Jira",
                ConnectionEdit {
                    name: Some("Work Jira".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(connection_names(&service).await, ["Test Jira", "Work Jira"]);
        let token = read_credential(&service.keyring, added.model.id, &service.db)
            .await
            .unwrap();
        assert_eq!(token.expose_secret(), KeyringJira.token());
    }

    #[tokio::test]
    async fn edit_connection_changes_host_and_identity() {
        let service = TestService::new(&[Jira]).await;

        service
            .edit_connection(
                "Test Jira",
                ConnectionEdit {
                    host: Some(" https://new.atlassian.net/ ".to_string()),
                    identity: Some("new@example.com".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();

        let connection = service.connection(Jira).await;
        assert_eq!(connection.model.host, "new.atlassian.net");
        assert_eq!(
            connection.model.identity.as_deref(),
            Some("new@example.com")
        );
    }

    #[tokio::test]
    async fn edit_connection_keeps_fields_that_are_not_edited() {
        let service = TestService::new(&[Jira]).await;

        service
            .edit_connection(
                "Test Jira",
                ConnectionEdit {
                    host: Some("new.atlassian.net".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();

        let connection = service.connection(Jira).await;
        assert_eq!(connection.model.host, "new.atlassian.net");
        assert_eq!(
            connection.model.identity.as_deref(),
            Some("tester@example.com")
        );
    }

    #[tokio::test]
    async fn edit_connection_rejects_empty_jira_cloud_identity() {
        let service = TestService::new(&[Jira]).await;

        let err = service
            .edit_connection(
                "Test Jira",
                ConnectionEdit {
                    identity: Some(" ".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::MissingIdentity(Kind::JiraCloud))
        ));
    }

    #[tokio::test]
    async fn edit_connection_rejects_identity_without_identity_kind() {
        let service = TestService::new(&[Jira]).await;
        for (name, kind) in [("DC Jira", Kind::JiraDc), ("Linear", Kind::Linear)] {
            service
                .add_connection(ConnectionData {
                    kind,
                    identity: None,
                    ..keyring_data(name)
                })
                .await
                .unwrap();

            let err = service
                .edit_connection(
                    name,
                    ConnectionEdit {
                        identity: Some("me@example.com".to_string()),
                        ..Default::default()
                    },
                )
                .await
                .unwrap_err();

            assert!(matches!(
                err,
                NirvanaError::Domain(DomainError::UnexpectedIdentity(k)) if k == kind
            ));
        }
        let identities: Vec<_> = service
            .list_connections()
            .await
            .unwrap()
            .into_iter()
            .map(|connection| connection.model.identity)
            .collect();
        assert_eq!(
            identities,
            [Some("tester@example.com".to_string()), None, None]
        );
    }

    #[tokio::test]
    async fn edit_connection_only_edits_in_active_profile() {
        let mut service = TestService::new(&[Jira]).await;
        service.use_profile("work").await;

        let err = service
            .edit_connection(
                "Test Jira",
                ConnectionEdit {
                    name: Some("Work Jira".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ConnectionNotFound(name)) if name == "Test Jira"
        ));
        service.switch_profile("test").await.unwrap();
        assert_eq!(connection_names(&service).await, ["Test Jira"]);
    }

    #[tokio::test]
    async fn edit_connection_rejects_duplicate_name() {
        let service = TestService::new(&[Jira, KeyringJira]).await;

        let err = service
            .edit_connection(
                "Keyring Jira",
                ConnectionEdit {
                    name: Some("Test Jira".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ConnectionExists(name)) if name == "Test Jira"
        ));
        assert_eq!(
            connection_names(&service).await,
            ["Test Jira", "Keyring Jira"]
        );
    }

    #[tokio::test]
    async fn edit_connection_rejects_missing_connection() {
        let service = TestService::new(&[Jira]).await;

        let err = service
            .edit_connection(
                "missing",
                ConnectionEdit {
                    name: Some("Work Jira".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ConnectionNotFound(name)) if name == "missing"
        ));
    }

    #[tokio::test]
    async fn edit_connection_rejects_empty_name() {
        let service = TestService::new(&[Jira]).await;

        let err = service
            .edit_connection(
                "Test Jira",
                ConnectionEdit {
                    name: Some(" ".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::EmptyConnectionName)
        ));
        assert_eq!(connection_names(&service).await, ["Test Jira"]);
    }

    #[tokio::test]
    async fn edit_connection_rejects_empty_host() {
        let service = TestService::new(&[Jira]).await;
        let host = service.connection(Jira).await.model.host;

        let err = service
            .edit_connection(
                "Test Jira",
                ConnectionEdit {
                    host: Some(" ".to_string()),
                    ..Default::default()
                },
            )
            .await
            .unwrap_err();

        assert!(matches!(err, NirvanaError::Domain(DomainError::EmptyHost)));
        assert_eq!(service.connection(Jira).await.model.host, host);
    }

    #[tokio::test]
    async fn edit_connection_settings_changes_jira_settings() {
        let service = TestService::new(&[Jira]).await;

        service
            .edit_settings(Jira, Some(false), Some(true))
            .await
            .unwrap();

        assert_eq!(settings_of(&service, Jira).await, (false, true));
    }

    #[tokio::test]
    async fn edit_connection_settings_keeps_settings_that_are_not_edited() {
        let service = TestService::new(&[Jira]).await;

        service.edit_settings(Jira, None, Some(true)).await.unwrap();

        assert_eq!(settings_of(&service, Jira).await, (true, true));
    }

    #[tokio::test]
    async fn edit_connection_settings_changes_linear_settings() {
        let service = TestService::new(&[Linear]).await;

        service
            .edit_settings(Linear, Some(true), Some(true))
            .await
            .unwrap();

        assert_eq!(settings_of(&service, Linear).await, (true, true));
    }

    #[tokio::test]
    async fn edit_connection_settings_rejects_settings_of_other_kind() {
        let service = TestService::new(&[Linear]).await;

        let err = service
            .edit_connection_settings(
                Linear.name(),
                SettingsEdit::Jira(JiraSettingsEdit {
                    publish: Some(false),
                    squash: None,
                }),
            )
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::UnexpectedSettings(Kind::Linear))
        ));
    }

    #[tokio::test]
    async fn edit_connection_settings_only_edits_in_active_profile() {
        let mut service = TestService::new(&[Jira]).await;
        service.use_profile("work").await;

        let err = service
            .edit_settings(Jira, Some(false), None)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ConnectionNotFound(name)) if name == "Test Jira"
        ));
        service.switch_profile("test").await.unwrap();
        assert_eq!(settings_of(&service, Jira).await, (true, false));
    }

    #[tokio::test]
    async fn edit_connection_settings_rejects_missing_settings() {
        let service = TestService::new(&[Jira]).await;
        let id = service.connection(Jira).await.model.id;
        jira_settings::Entity::delete_by_id(id)
            .exec(&service.db)
            .await
            .unwrap();

        let err = service
            .edit_settings(Jira, Some(false), None)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::MissingConnectionSettings(missing)) if missing == id
        ));
    }

    #[tokio::test]
    async fn list_connections_returns_active_profile_connections() {
        let mut service = TestService::new(&[Jira, KeyringJira]).await;

        let connections = service.list_connections().await.unwrap();

        assert_eq!(
            connections
                .iter()
                .map(|c| (c.model.name.as_str(), c.secret_store))
                .collect::<Vec<_>>(),
            [
                ("Test Jira", SecretStore::Plaintext),
                ("Keyring Jira", SecretStore::Keyring)
            ]
        );
        service.use_profile("work").await;
        assert!(service.list_connections().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn list_profile_connections_returns_connections_of_any_profile() {
        let mut service = TestService::new(&[Jira]).await;
        service.use_profile("work").await;

        let connections = service.list_profile_connections("test").await.unwrap();
        assert_eq!(
            connections
                .iter()
                .map(|c| c.model.name.as_str())
                .collect::<Vec<_>>(),
            ["Test Jira"]
        );
        let connections = service.list_profile_connections("work").await.unwrap();
        assert!(connections.is_empty());
        let err = service.list_profile_connections("nope").await.unwrap_err();
        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ProfileNotFound(name)) if name == "nope"
        ));
    }

    #[tokio::test]
    async fn get_connection_finds_only_in_active_profile() {
        let mut service = TestService::new(&[Jira]).await;

        let connection = service.get_connection("Test Jira").await.unwrap();
        assert_eq!(connection.model.name, "Test Jira");
        assert_eq!(connection.secret_store, SecretStore::Plaintext);

        service.use_profile("work").await;
        let err = service.get_connection("Test Jira").await.unwrap_err();
        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ConnectionNotFound(name)) if name == "Test Jira"
        ));
    }

    #[tokio::test]
    async fn list_connections_rejects_missing_credential() {
        let service = TestService::new(&[Jira]).await;
        let id = service.connection(Jira).await.model.id;
        credential::Entity::delete_by_id(id)
            .exec(&service.db)
            .await
            .unwrap();

        let err = service.list_connections().await.unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::MissingCredential(missing)) if missing == id
        ));
    }

    #[tokio::test]
    async fn list_connections_rejects_missing_settings() {
        let service = TestService::new(&[Jira]).await;
        let id = service.connection(Jira).await.model.id;
        jira_settings::Entity::delete_by_id(id)
            .exec(&service.db)
            .await
            .unwrap();

        let err = service.list_connections().await.unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::MissingConnectionSettings(missing)) if missing == id
        ));
    }

    struct History {
        deleted_connection: i64,
        deleted_ticket: i64,
        kept_ticket: i64,
        kept_slot: i64,
        kept_connection: i64,
    }

    /// Adds a published slot to "Test Jira", which is deleted, and to "Test
    /// Linear", which is kept. The "Test Linear" slot is published to both.
    async fn add_history(service: &mut TestService) -> History {
        let deleted_connection = service.connection(Jira).await.model.id;
        let kept_connection = service.connection(Linear).await.model.id;
        service.use_connection(Some(Jira));
        let deleted_ticket = service.seed_ticket("DEL-1", "Deleted", 0, 0).await;
        let deleted_slot = service.seed_slot(&deleted_ticket, 0, Some(60)).await;
        service.use_connection(Some(Linear));
        let kept_ticket = service.seed_ticket("KEEP-1", "Kept", 0, 0).await;
        let kept_slot = service.seed_slot(&kept_ticket, 0, Some(60)).await;

        for (slot, connection) in [
            (&deleted_slot, Jira),
            (&kept_slot, Linear),
            (&kept_slot, Jira),
        ] {
            service
                .seed_publish_entry(slot, connection, Some(60), None, 60)
                .await;
        }

        History {
            deleted_connection,
            deleted_ticket: deleted_ticket.id,
            kept_ticket: kept_ticket.id,
            kept_slot: kept_slot.id,
            kept_connection,
        }
    }

    async fn assert_cascaded(service: &Nirvana, connection_id: i64) {
        let credential = credential::Entity::find_by_id(connection_id)
            .one(&service.db)
            .await
            .unwrap();
        let settings = jira_settings::Entity::find_by_id(connection_id)
            .one(&service.db)
            .await
            .unwrap();
        assert_eq!((credential, settings), (None, None));
    }

    #[tokio::test]
    async fn delete_connection_keeps_tickets_without_connection() {
        let mut service = TestService::new(&[Linear, Jira]).await;
        let history = add_history(&mut service).await;

        service.delete_connection(Jira.name(), false).await.unwrap();

        assert_eq!(connection_names(&service).await, [Linear.name()]);
        assert_cascaded(&service, history.deleted_connection).await;
        let ticket = ticket::Entity::find_by_id(history.deleted_ticket)
            .one(&service.db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ticket.connection_id, None);
        assert_eq!(
            slot::Entity::find().all(&service.db).await.unwrap().len(),
            2
        );
        assert_eq!(
            publish_entries(&service).await,
            [(history.kept_slot, history.kept_connection)]
        );
    }

    #[tokio::test]
    async fn delete_connection_deletes_tickets_and_slots() {
        let mut service = TestService::new(&[Linear, Jira]).await;
        let history = add_history(&mut service).await;

        service.delete_connection(Jira.name(), true).await.unwrap();

        assert_eq!(connection_names(&service).await, [Linear.name()]);
        assert_cascaded(&service, history.deleted_connection).await;
        let tickets = ticket::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(
            tickets.iter().map(|t| t.id).collect::<Vec<_>>(),
            [history.kept_ticket]
        );
        let slots = slot::Entity::find().all(&service.db).await.unwrap();
        assert_eq!(
            slots.iter().map(|s| s.id).collect::<Vec<_>>(),
            [history.kept_slot]
        );
        assert_eq!(
            publish_entries(&service).await,
            [(history.kept_slot, history.kept_connection)]
        );
    }

    #[tokio::test]
    async fn delete_connection_deletes_linear_settings() {
        let service = TestService::new(&[Linear]).await;
        let id = service.connection(Linear).await.model.id;

        service
            .delete_connection(Linear.name(), false)
            .await
            .unwrap();

        assert!(
            linear_settings::Entity::find_by_id(id)
                .one(&service.db)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn delete_connection_removes_keyring_entry() {
        let service = TestService::new(&[KeyringJira]).await;

        service
            .delete_connection("Keyring Jira", false)
            .await
            .unwrap();

        assert!(service.keyring_passwords().is_empty());
    }

    #[tokio::test]
    async fn delete_connection_rejects_missing_connection() {
        let service = TestService::new(&[Jira]).await;

        let err = service
            .delete_connection("missing", true)
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ConnectionNotFound(name)) if name == "missing"
        ));
        assert_eq!(connection_names(&service).await, ["Test Jira"]);
    }

    #[tokio::test]
    async fn test_connection_rejects_missing_connection() {
        let service = TestService::new(&[Jira]).await;

        let err = service.test_connection("missing").await.unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ConnectionNotFound(name)) if name == "missing"
        ));
    }

    #[test]
    fn normalize_host_strips_https_whitespace_and_trailing_slash_ignoring_case() {
        for host in [
            "example.com",
            "https://example.com",
            " https://example.com/ ",
            "HTTPS://example.com",
        ] {
            assert_eq!(normalize_host(host).unwrap(), "example.com");
        }
        for host in [" http://example.com/ ", "HTTP://example.com"] {
            assert_eq!(normalize_host(host).unwrap(), "http://example.com");
        }
    }

    #[test]
    fn normalize_host_rejects_empty_host() {
        for host in ["", " ", "/", "https://", "HTTP://", "http:///"] {
            assert!(
                matches!(normalize_host(host), Err(DomainError::EmptyHost)),
                "{host}"
            );
        }
    }
}
