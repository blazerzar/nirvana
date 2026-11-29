//! Local socket that tells a running GUI about changes made by another
//! process. One line per message, see [`AppPaths`](crate::paths::AppPaths)
//! for the socket name.

use std::ffi::OsStr;
use std::io;
use std::time::Duration;

use interprocess::local_socket::tokio::prelude::*;
use interprocess::local_socket::tokio::{Listener, Stream};
use interprocess::local_socket::{ListenerOptions, Name};
use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

pub(crate) const CHANGED: &str = "changed";
pub(crate) const SHOW: &str = "show";

const TIMEOUT: Duration = Duration::from_millis(200);

/// Returns whether a process listens on `name`.
pub(crate) async fn is_listening(name: &OsStr) -> bool {
    let Ok(name) = to_name(name) else {
        return false;
    };
    matches!(timeout(TIMEOUT, Stream::connect(name)).await, Ok(Ok(_)))
}

/// Sends `line` to the process listening on `name`.
pub(crate) async fn send(name: &OsStr, line: &str) -> io::Result<()> {
    timeout(TIMEOUT, async {
        let mut stream = Stream::connect(to_name(name)?).await?;
        stream.write_all(format!("{line}\n").as_bytes()).await
    })
    .await?
}

/// Listens on `name`, taking over the socket file of a process that is no
/// longer listening.
pub(crate) async fn bind(name: &OsStr) -> io::Result<Listener> {
    match create(name, false) {
        Err(e) if e.kind() == io::ErrorKind::AddrInUse && !is_listening(name).await => {
            create(name, true)
        }
        result => result,
    }
}

fn create(name: &OsStr, overwrite: bool) -> io::Result<Listener> {
    ListenerOptions::new()
        .name(to_name(name)?)
        .try_overwrite(overwrite)
        .create_tokio()
}

#[cfg(unix)]
fn to_name(name: &OsStr) -> io::Result<Name<'_>> {
    use interprocess::local_socket::GenericFilePath;

    std::path::Path::new(name).to_fs_name::<GenericFilePath>()
}

#[cfg(windows)]
fn to_name(name: &OsStr) -> io::Result<Name<'_>> {
    use interprocess::local_socket::GenericNamespaced;

    name.to_ns_name::<GenericNamespaced>()
}
