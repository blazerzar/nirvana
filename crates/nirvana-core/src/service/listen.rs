use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use interprocess::local_socket::tokio::prelude::*;
use interprocess::local_socket::tokio::{Listener, Stream};
use tokio::io::{AsyncBufReadExt, BufReader};
use tracing::warn;

use super::{Nirvana, profile};
use crate::config::AppConfig;
use crate::domain::{DataChanged, ShowRequested};
use crate::errors::NirvanaError;
use crate::ipc;
use crate::paths::AppPaths;
use crate::secrets::{StoreFactory, native_store};

impl Nirvana {
    /// Opens the config and database, listening on the change socket of the
    /// data directory for changes made by other processes. On a change the
    /// config is read again from `config.toml` and the receivers of
    /// [`changes`](Self::changes) get a [`DataChanged`]. When another GUI
    /// starts, the receivers of [`show_requests`](Self::show_requests) get a
    /// [`ShowRequested`].
    ///
    /// Returns `None` without opening the database if something already
    /// listens on the socket, such as another GUI, and asks it to show itself.
    /// A socket that cannot be bound is logged and not listened on.
    pub async fn listening() -> Result<Option<Arc<Self>>, NirvanaError> {
        Self::open_listening(AppPaths::resolve()?, native_store()).await
    }

    pub(super) async fn open_listening(
        paths: AppPaths,
        keyring: StoreFactory,
    ) -> Result<Option<Arc<Self>>, NirvanaError> {
        tokio::fs::create_dir_all(&paths.data_dir).await?;
        let listener = match ipc::bind(&paths.socket_name).await {
            Ok(listener) => Some(listener),
            Err(_) if ipc::send(&paths.socket_name, ipc::SHOW).await.is_ok() => return Ok(None),
            Err(e) => {
                warn!(
                    "change socket {} unavailable: {e}",
                    paths.socket_name.display()
                );
                None
            }
        };
        let nirvana = Arc::new(Self::open(paths, keyring).await?);
        if let Some(listener) = listener {
            nirvana.listening.store(true, Ordering::Relaxed);
            tokio::spawn(accept(listener, Arc::downgrade(&nirvana)));
        }
        Ok(Some(nirvana))
    }

    async fn receive(&self, stream: Stream) {
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if line == ipc::CHANGED {
                self.reload_config().await;
                let _ = self.changes.send(DataChanged);
            } else if line == ipc::SHOW {
                let _ = self.shows.send(ShowRequested);
            }
        }
    }

    /// Reads the held config again from `config.toml`. A config that failed
    /// to load stays unavailable, and one that fails to reload is kept.
    async fn reload_config(&self) {
        let Ok(config) = &self.config else {
            return;
        };
        let mut config = config.write().await;
        match self.load_config().await {
            Ok(loaded) => *config = loaded,
            Err(e) => warn!("config not reloaded: {e}"),
        }
    }

    async fn load_config(&self) -> Result<AppConfig, NirvanaError> {
        let mut config = AppConfig::load(&self.paths).await?;
        config.core.profile = profile::resolve(&self.db, config.core.profile.take()).await?;
        Ok(config)
    }
}

async fn accept(listener: Listener, nirvana: Weak<Nirvana>) {
    loop {
        let stream = match listener.accept().await {
            Ok(stream) => stream,
            Err(e) => {
                warn!("change socket accept failed: {e}");
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        };
        let Some(nirvana) = nirvana.upgrade() else {
            return;
        };
        tokio::spawn(async move { nirvana.receive(stream).await });
    }
}
