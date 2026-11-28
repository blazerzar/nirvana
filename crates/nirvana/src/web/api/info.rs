use std::env;
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::routing::get;
use nirvana_core::Nirvana;
use serde::Serialize;

use crate::about;
use crate::web::api::{Error, Json};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new().route("/info", get(info))
}

#[derive(Serialize)]
struct Info {
    version: String,
    os: &'static str,
    arch: &'static str,
    binary: String,
    commit: Option<Commit>,
    sqlite_version: String,
    keyring: Keyring,
    config_file: PathBuf,
    db_file: PathBuf,
    log_file: PathBuf,
}

#[derive(Serialize)]
struct Commit {
    hash: &'static str,
    date: &'static str,
}

/// The keyring backend, or why the keyring is unavailable.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Keyring {
    Backend(String),
    Error(String),
}

async fn info(State(nirvana): State<Arc<Nirvana>>) -> Result<Json<Info>, Error> {
    let info = nirvana.info().await?;
    Ok(Json(Info {
        version: about::version(&info),
        os: env::consts::OS,
        arch: env::consts::ARCH,
        binary: about::binary(),
        commit: about::commit().map(|(hash, date)| Commit { hash, date }),
        sqlite_version: info.sqlite_version,
        keyring: match info.keyring {
            Ok(backend) => Keyring::Backend(backend),
            Err(reason) => Keyring::Error(reason),
        },
        config_file: info.config_file,
        db_file: info.db_file,
        log_file: info.log_file,
    }))
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;

    use crate::web::testing::TestServer;

    #[tokio::test]
    async fn returns_info() {
        let (status, info) = TestServer::new(&[]).await.get("/api/info").await;

        assert_eq!(status, StatusCode::OK);
        assert!(
            info["version"]
                .as_str()
                .unwrap()
                .starts_with(env!("CARGO_PKG_VERSION")),
            "{info}"
        );
        assert_eq!(info["os"], std::env::consts::OS);
        assert_eq!(info["arch"], std::env::consts::ARCH);
        assert!(info["binary"].is_string(), "{info}");
        assert!(info["keyring"]["backend"].is_string(), "{info}");
        assert!(info["db_file"].is_string(), "{info}");
    }
}
