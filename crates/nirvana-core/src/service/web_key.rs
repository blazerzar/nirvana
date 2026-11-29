//! The key nirvana web and the API require.
//!
//! The key file is readable only by the user, so the key keeps other OS
//! users out of the API. The redirect page that opens nirvana web with the
//! key is readable only by the user too.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use secrecy::{ExposeSecret, SecretString};
use tokio::fs::{self, OpenOptions};
use tokio::io::AsyncWriteExt;
use tracing::{debug, warn};

use crate::errors::NirvanaError;
use crate::service::Nirvana;

const KEY_BYTES: usize = 32;

impl Nirvana {
    /// Returns the web key, created when the key file is missing and
    /// replaced when it holds an invalid key.
    ///
    /// Concurrent calls agree on one created key, even across processes.
    ///
    /// # Errors
    ///
    /// Returns an error if the key file cannot be read or written.
    pub async fn web_key(&self) -> Result<SecretString, NirvanaError> {
        let path = &self.paths.web_key_file;
        let key = match read(path).await {
            Err(e) if e.kind() == ErrorKind::NotFound => create(path).await?,
            result => result?,
        };
        match key {
            Some(key) => Ok(key),
            None => {
                warn!(path = %path.display(), "invalid web key replaced");
                self.rotate_web_key().await
            }
        }
    }

    /// Replaces the web key with a new one and returns it.
    ///
    /// # Errors
    ///
    /// Returns an error if the key file cannot be written.
    pub async fn rotate_web_key(&self) -> Result<SecretString, NirvanaError> {
        let path = &self.paths.web_key_file;
        let key = generate();
        replace(path, &key).await?;
        debug!(path = %path.display(), "web key rotated");
        Ok(key.into())
    }

    /// Writes a page that redirects to `url`, readable only by the user, and
    /// returns its path. Opening the page instead of `url` keeps the web key
    /// out of process arguments.
    ///
    /// # Errors
    ///
    /// Returns an error if the page cannot be written.
    pub async fn write_web_redirect(&self, url: &SecretString) -> Result<PathBuf, NirvanaError> {
        let path = &self.paths.web_redirect_file;
        let page = format!(
            r#"<!DOCTYPE html><meta http-equiv="refresh" content="0;url={}">"#,
            url.expose_secret()
        );
        replace(path, &page).await?;
        Ok(path.clone())
    }
}

/// Replaces `path` with a file holding `contents`, readable only by the user.
async fn replace(path: &Path, contents: &str) -> io::Result<()> {
    let temp = write_temp(path, contents).await?;
    if let Err(e) = fs::rename(&temp, path).await {
        let _ = fs::remove_file(&temp).await;
        return Err(e);
    }
    Ok(())
}

/// Reads the key file, `None` when it holds an invalid key.
async fn read(path: &Path) -> io::Result<Option<SecretString>> {
    let contents = fs::read_to_string(path).await?;
    let key = contents.trim();
    let is_valid = key.len() == KEY_BYTES * 2 && key.bytes().all(|byte| byte.is_ascii_hexdigit());
    Ok(is_valid.then(|| key.into()))
}

/// Creates the key file, or reads the key another caller created first.
///
/// The key is written to a temporary file and hard linked to `path`, so the
/// key file never exists without its key.
async fn create(path: &Path) -> io::Result<Option<SecretString>> {
    let key = generate();
    let temp = write_temp(path, &key).await?;
    let linked = fs::hard_link(&temp, path).await;
    let _ = fs::remove_file(&temp).await;
    match linked {
        Ok(()) => {
            debug!(path = %path.display(), "web key created");
            Ok(Some(key.into()))
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => read(path).await,
        Err(e) => Err(e),
    }
}

/// Writes `contents` to a new file next to `path`, readable only by the user.
async fn write_temp(path: &Path, contents: &str) -> io::Result<PathBuf> {
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".{:08x}.tmp", rand::random::<u32>()));
    let temp = PathBuf::from(temp);

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&temp).await?;
    let written = async {
        file.write_all(contents.as_bytes()).await?;
        file.sync_all().await
    };
    if let Err(e) = written.await {
        let _ = fs::remove_file(&temp).await;
        return Err(e);
    }
    Ok(temp)
}

fn generate() -> String {
    rand::random::<[u8; KEY_BYTES]>()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    async fn open(dir: &Path) -> Nirvana {
        Nirvana::open_in(dir).await.unwrap()
    }

    fn assert_key(key: &SecretString) {
        let key = key.expose_secret();
        assert_eq!(key.len(), 64, "{key}");
        assert!(key.bytes().all(|byte| byte.is_ascii_hexdigit()), "{key}");
    }

    fn file_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("web.key"))
            .collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn web_key_creates_key_once() {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;

        let first = nirvana.web_key().await.unwrap();
        let second = nirvana.web_key().await.unwrap();

        assert_key(&first);
        assert_eq!(first.expose_secret(), second.expose_secret());
        assert_eq!(file_names(dir.path()), ["web.key"]);
    }

    #[tokio::test]
    async fn concurrent_web_key_calls_agree() {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;

        let (first, second) = tokio::join!(nirvana.web_key(), nirvana.web_key());

        assert_eq!(
            first.unwrap().expose_secret(),
            second.unwrap().expose_secret()
        );
        assert_eq!(file_names(dir.path()), ["web.key"]);
    }

    #[tokio::test]
    async fn rotate_web_key_replaces_key() {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;
        let old = nirvana.web_key().await.unwrap();

        let new = nirvana.rotate_web_key().await.unwrap();

        assert_key(&new);
        assert_ne!(old.expose_secret(), new.expose_secret());
        let current = nirvana.web_key().await.unwrap();
        assert_eq!(current.expose_secret(), new.expose_secret());
        assert_eq!(file_names(dir.path()), ["web.key"]);
    }

    #[tokio::test]
    async fn rotate_web_key_creates_missing_key() {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;

        let new = nirvana.rotate_web_key().await.unwrap();

        let current = nirvana.web_key().await.unwrap();
        assert_eq!(current.expose_secret(), new.expose_secret());
    }

    #[tokio::test]
    async fn web_key_replaces_invalid_key() {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;
        let path = dir.path().join("web.key");
        fs::write(&path, "not a key").unwrap();

        let key = nirvana.web_key().await.unwrap();

        assert_key(&key);
        assert_eq!(fs::read_to_string(&path).unwrap(), key.expose_secret());
        assert_eq!(file_names(dir.path()), ["web.key"]);
    }

    #[tokio::test]
    async fn web_key_trims_whitespace() {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;
        let key = "ab".repeat(KEY_BYTES);
        fs::write(dir.path().join("web.key"), format!("{key}\n")).unwrap();

        let read = nirvana.web_key().await.unwrap();

        assert_eq!(read.expose_secret(), key);
    }

    #[tokio::test]
    async fn write_web_redirect_writes_page_to_url() {
        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;

        let path = nirvana
            .write_web_redirect(&SecretString::from("http://127.0.0.1:5167/#key=first"))
            .await
            .unwrap();
        assert_eq!(path, dir.path().join("web.html"));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            r#"<!DOCTYPE html><meta http-equiv="refresh" content="0;url=http://127.0.0.1:5167/#key=first">"#
        );

        nirvana
            .write_web_redirect(&SecretString::from("http://127.0.0.1:5167/#key=second"))
            .await
            .unwrap();
        assert!(
            fs::read_to_string(&path).unwrap().contains("#key=second"),
            "{path:?}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn web_redirect_is_readable_only_by_user() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;

        let path = nirvana
            .write_web_redirect(&SecretString::from("http://127.0.0.1:5167/#key=k"))
            .await
            .unwrap();

        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn key_file_is_readable_only_by_user() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let nirvana = open(dir.path()).await;
        let path = dir.path().join("web.key");
        let mode = || fs::metadata(&path).unwrap().permissions().mode() & 0o777;

        nirvana.web_key().await.unwrap();
        assert_eq!(mode(), 0o600);

        nirvana.rotate_web_key().await.unwrap();
        assert_eq!(mode(), 0o600);
    }
}
