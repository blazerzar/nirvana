use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use nirvana_core::{JiraSettingsEdit, LinearSettingsEdit, Nirvana, SettingsEdit};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::web::api::{Error, Json};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new().route("/connections/{name}/settings", get(show).patch(edit))
}

/// The settings of a connection of any kind.
#[derive(Serialize)]
pub(super) struct Settings {
    publish: bool,
    squash: bool,
}

impl From<&nirvana_core::Settings> for Settings {
    fn from(settings: &nirvana_core::Settings) -> Self {
        Self {
            publish: settings.publish(),
            squash: settings.squash(),
        }
    }
}

#[derive(Deserialize)]
struct Edit {
    publish: Option<bool>,
    squash: Option<bool>,
}

async fn show(
    State(nirvana): State<Arc<Nirvana>>,
    Path(name): Path<String>,
) -> Result<Json<Settings>, Error> {
    let connection = nirvana.get_connection(&name).await?;
    Ok(Json(Settings::from(&connection.settings)))
}

async fn edit(
    State(nirvana): State<Arc<Nirvana>>,
    Path(name): Path<String>,
    Json(edit): Json<Edit>,
) -> Result<StatusCode, Error> {
    let connection = nirvana.get_connection(&name).await?;
    let Edit { publish, squash } = edit;
    let edit = match connection.settings {
        nirvana_core::Settings::Jira(_) => SettingsEdit::Jira(JiraSettingsEdit { publish, squash }),
        nirvana_core::Settings::Linear(_) => {
            SettingsEdit::Linear(LinearSettingsEdit { publish, squash })
        }
    };
    nirvana.edit_connection_settings(&name, edit).await?;
    for (key, value) in [("publish", publish), ("squash", squash)] {
        if let Some(value) = value {
            info!(connection = %name, %key, %value, "connection setting changed");
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use nirvana_core::TestConnection::{Jira, Linear};
    use serde_json::json;

    use super::*;
    use crate::web::testing::TestServer;

    #[tokio::test]
    async fn shows_and_edits_jira_settings() {
        let server = TestServer::new(&[Jira]).await;

        let defaults = server.get("/api/connections/Test%20Jira/settings").await;
        assert_eq!(
            defaults,
            (StatusCode::OK, json!({ "publish": true, "squash": false }))
        );

        let edited = server
            .patch(
                "/api/connections/Test%20Jira/settings",
                json!({ "squash": true }),
            )
            .await;
        assert_eq!(edited, (StatusCode::NO_CONTENT, json!(null)));

        let after = server.get("/api/connections/Test%20Jira/settings").await;
        assert_eq!(
            after,
            (StatusCode::OK, json!({ "publish": true, "squash": true }))
        );
    }

    #[tokio::test]
    async fn shows_and_edits_linear_settings() {
        let server = TestServer::new(&[Linear]).await;

        let defaults = server.get("/api/connections/Test%20Linear/settings").await;
        assert_eq!(
            defaults,
            (StatusCode::OK, json!({ "publish": false, "squash": false }))
        );

        server
            .patch(
                "/api/connections/Test%20Linear/settings",
                json!({ "publish": true }),
            )
            .await;
        let after = server.get("/api/connections/Test%20Linear/settings").await;
        assert_eq!(
            after,
            (StatusCode::OK, json!({ "publish": true, "squash": false }))
        );
    }

    #[tokio::test]
    async fn settings_of_a_missing_connection_are_not_found() {
        let server = TestServer::new(&[]).await;

        let (shown, _) = server.get("/api/connections/nope/settings").await;
        assert_eq!(shown, StatusCode::NOT_FOUND);

        let (edited, _) = server
            .patch("/api/connections/nope/settings", json!({ "publish": true }))
            .await;
        assert_eq!(edited, StatusCode::NOT_FOUND);
    }
}
