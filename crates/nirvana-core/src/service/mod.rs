mod config;
mod connection;
mod credential;
mod info;
mod listen;
mod logs;
mod profile;
mod publish;
mod slot;
#[cfg(feature = "test-support")]
pub(crate) mod test_service;
#[cfg(feature = "test-support")]
mod testing;
mod ticket;
mod tracking;
mod web_key;

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use sea_orm::DatabaseConnection;
use tokio::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard, broadcast};
use tracing::{debug, warn};

use crate::config::{AppConfig, ConfigError};
use crate::domain::{Connection, DataChanged, ShowRequested};
use crate::errors::NirvanaError;
use crate::integration::{self, Integration, IntegrationError};
use crate::paths::AppPaths;
use crate::secrets::{StoreFactory, native_store, read_credential};
use crate::{ipc, storage};

pub struct Nirvana {
    paths: AppPaths,
    config: Result<RwLock<AppConfig>, Arc<ConfigError>>,
    db: DatabaseConnection,
    keyring: StoreFactory,
    http: Result<reqwest::Client, Arc<reqwest::Error>>,
    changes: broadcast::Sender<DataChanged>,
    shows: broadcast::Sender<ShowRequested>,
    listening: AtomicBool,
}

impl Nirvana {
    pub async fn new() -> Result<Self, NirvanaError> {
        Self::open(AppPaths::resolve()?, native_store()).await
    }

    async fn open(paths: AppPaths, keyring: StoreFactory) -> Result<Self, NirvanaError> {
        let mut config = AppConfig::load(&paths).await.map_err(Arc::new);
        let db = storage::open(&paths.db_file).await?;
        match &mut config {
            Ok(config) => {
                config.core.profile = profile::resolve(&db, config.core.profile.take()).await?
            }
            Err(e) => warn!("config unavailable: {e}"),
        }
        let http = integration::http_client().map_err(Arc::new);
        Ok(Self {
            paths,
            config: config.map(RwLock::new),
            db,
            keyring,
            http,
            changes: broadcast::Sender::new(16),
            shows: broadcast::Sender::new(1),
            listening: AtomicBool::new(false),
        })
    }

    /// Returns a receiver of a [`DataChanged`] for every write through this
    /// `Nirvana` that changed the config or the database.
    pub fn changes(&self) -> broadcast::Receiver<DataChanged> {
        self.changes.subscribe()
    }

    /// Returns a receiver of a [`ShowRequested`] for every GUI that started
    /// while this `Nirvana` [listens](Self::listen).
    pub fn show_requests(&self) -> broadcast::Receiver<ShowRequested> {
        self.shows.subscribe()
    }

    /// Tells the receivers of [`changes`](Self::changes) about a write, and
    /// the process that [listens](Self::listen), unless it is this one.
    /// Sending fails when there are no receivers or no process listens.
    async fn notify(&self) {
        let _ = self.changes.send(DataChanged);
        if !self.listening.load(Ordering::Relaxed)
            && let Err(e) = ipc::send(&self.paths.socket_name, ipc::CHANGED).await
            && !matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            )
        {
            debug!("change not sent to the listening process: {e}");
        }
    }

    async fn config(&self) -> Result<RwLockReadGuard<'_, AppConfig>, NirvanaError> {
        match &self.config {
            Ok(config) => Ok(config.read().await),
            Err(e) => Err(e.clone().into()),
        }
    }

    fn http(&self) -> Result<reqwest::Client, IntegrationError> {
        self.http
            .clone()
            .map_err(IntegrationError::ClientUnavailable)
    }

    /// Reads the token of `connection` and builds its integration.
    async fn integration(&self, connection: &Connection) -> Result<Integration, NirvanaError> {
        let token = read_credential(&self.keyring, connection.model.id, &self.db).await?;
        Integration::new(
            connection.kind,
            &connection.model.host,
            connection.model.identity.clone(),
            self.http()?,
            token,
        )
    }

    /// Returns the config for a change. Hold the guard until the changed
    /// config is saved, so concurrent changes are not lost.
    async fn config_mut(&self) -> Result<RwLockWriteGuard<'_, AppConfig>, NirvanaError> {
        match &self.config {
            Ok(config) => Ok(config.write().await),
            Err(e) => Err(e.clone().into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::mock_store;

    #[tokio::test]
    async fn open_with_invalid_config_keeps_database_available() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path());
        std::fs::create_dir_all(&paths.config_dir).unwrap();
        std::fs::write(&paths.config_file, "not toml").unwrap();

        let service = Nirvana::open(paths, mock_store()).await.unwrap();

        assert!(matches!(
            service.config().await,
            Err(NirvanaError::ConfigUnavailable(_))
        ));
        service.list_profiles().await.unwrap();
    }
}
