use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use nirvana_core::{ConnectionData, DataChanged, Kind, Nirvana, SecretStore, ShowRequested, Theme};
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::TryRecvError;
use tokio::time::{sleep, timeout};

const CONNECTION: &str = "Linear";

/// Opens a listening `Nirvana` in `dir` with the active profile "work".
async fn gui(dir: &Path) -> Arc<Nirvana> {
    let gui = Nirvana::listening_in(dir).await.unwrap().unwrap();
    gui.create_profile("work".to_string()).await.unwrap();
    gui.switch_profile("work").await.unwrap();
    gui
}

async fn next_change(changes: &mut Receiver<DataChanged>) {
    timeout(Duration::from_secs(5), changes.recv())
        .await
        .expect("no change received")
        .unwrap();
}

async fn next_show_request(shows: &mut Receiver<ShowRequested>) {
    timeout(Duration::from_secs(5), shows.recv())
        .await
        .expect("no show request received")
        .unwrap();
}

#[tokio::test]
async fn write_in_another_process_notifies_the_listening_one() {
    let dir = tempfile::tempdir().unwrap();
    let gui = gui(dir.path()).await;
    gui.add_connection(ConnectionData {
        name: CONNECTION.to_string(),
        kind: Kind::Linear,
        host: "linear.app/nirvana".to_string(),
        identity: None,
        secret_store: SecretStore::Plaintext,
        token: "token".into(),
    })
    .await
    .unwrap();
    gui.store_test_ticket(CONNECTION, "NIR-1", "Fix login")
        .await
        .unwrap();
    let started_at = Utc::now().timestamp() - 600;
    gui.start_slot("NIR-1", Some(started_at), None)
        .await
        .unwrap();
    let mut changes = gui.changes();
    let cli = Nirvana::open_in(dir.path()).await.unwrap();

    cli.stop_slot(None).await.unwrap();

    next_change(&mut changes).await;
    assert!(gui.running_slot().await.unwrap().is_none());
}

#[tokio::test]
async fn config_change_in_another_process_is_reloaded() {
    let dir = tempfile::tempdir().unwrap();
    let gui = gui(dir.path()).await;
    let mut changes = gui.changes();
    let cli = Nirvana::open_in(dir.path()).await.unwrap();

    cli.set_config("gui.theme", "dark").await.unwrap();

    next_change(&mut changes).await;
    assert_eq!(gui.desktop_settings().await.unwrap().theme, Theme::Dark);
}

#[tokio::test]
async fn own_write_is_not_sent_to_own_socket() {
    let dir = tempfile::tempdir().unwrap();
    let gui = gui(dir.path()).await;
    let mut changes = gui.changes();

    gui.set_port(8080).await.unwrap();

    next_change(&mut changes).await;
    sleep(Duration::from_millis(100)).await;
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));
}

#[tokio::test]
async fn second_listening_shows_the_running_process() {
    let dir = tempfile::tempdir().unwrap();
    let first = gui(dir.path()).await;
    let mut shows = first.show_requests();
    let mut changes = first.changes();

    assert!(Nirvana::listening_in(dir.path()).await.unwrap().is_none());

    next_show_request(&mut shows).await;
    assert_eq!(changes.try_recv(), Err(TryRecvError::Empty));
}

#[tokio::test]
async fn change_is_not_a_show_request() {
    let dir = tempfile::tempdir().unwrap();
    let gui = gui(dir.path()).await;
    let mut shows = gui.show_requests();
    let mut changes = gui.changes();
    let cli = Nirvana::open_in(dir.path()).await.unwrap();

    cli.set_port(8080).await.unwrap();

    next_change(&mut changes).await;
    assert_eq!(shows.try_recv(), Err(TryRecvError::Empty));
}

#[tokio::test]
#[cfg(unix)]
async fn stale_socket_does_not_block_listening() {
    let dir = tempfile::tempdir().unwrap();
    drop(std::os::unix::net::UnixListener::bind(dir.path().join("nirvana.sock")).unwrap());
    let gui = gui(dir.path()).await;
    let mut changes = gui.changes();
    let cli = Nirvana::open_in(dir.path()).await.unwrap();

    cli.set_port(8080).await.unwrap();

    next_change(&mut changes).await;
}
