use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use interprocess::local_socket::tokio::prelude::*;
use interprocess::local_socket::tokio::{Listener, Stream};
use tokio::io::{AsyncBufReadExt, BufReader};
use tracing::warn;

use super::{Nirvana, profile};
use crate::config::AppConfig;
use crate::domain::{DataChanged, Listen};
use crate::errors::NirvanaError;
use crate::ipc;

impl Nirvana {
    /// Listens on the change socket of the data directory for changes made
    /// by other processes. On a change the config is read again from
    /// `config.toml` and the receivers of [`changes`](Self::changes) get a
    /// [`DataChanged`].
    ///
    /// Returns [`Listen::AlreadyRunning`] if something already listens on the
    /// socket, such as another GUI or an earlier call. A socket that cannot
    /// be bound is logged and not listened on.
    pub async fn listen(self: &Arc<Self>) -> Listen {
        let name = &self.paths.socket_name;
        match ipc::bind(name).await {
            Ok(listener) => {
                self.listening.store(true, Ordering::Relaxed);
                tokio::spawn(accept(listener, Arc::downgrade(self)));
            }
            Err(_) if ipc::is_listening(name).await => return Listen::AlreadyRunning,
            Err(e) => warn!("change socket {} unavailable: {e}", name.display()),
        }
        Listen::Started
    }

    async fn receive(&self, stream: Stream) {
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if line == ipc::CHANGED {
                self.reload_config().await;
                let _ = self.changes.send(DataChanged);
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
