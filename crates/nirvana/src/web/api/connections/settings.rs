use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use nirvana_core::{JiraSettingsEdit, LinearSettingsEdit, Nirvana, SettingsEdit};
use serde::{Deserialize, Serialize};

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
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::web::api::connections::tests::{jira, linear, server};

    #[tokio::test]
    async fn shows_and_edits_jira_settings() {
        let server = server().await;
        server
            .post("/api/connections", jira("x.atlassian.net"))
            .await;

        let defaults = server.get("/api/connections/Jira/settings").await;
        let edited = server
            .patch("/api/connections/Jira/settings", json!({ "squash": true }))
            .await;
        let after = server.get("/api/connections/Jira/settings").await;

        assert_eq!(
            defaults,
            (StatusCode::OK, json!({ "publish": true, "squash": false }))
        );
        assert_eq!(edited, (StatusCode::NO_CONTENT, json!(null)));
        assert_eq!(
            after,
            (StatusCode::OK, json!({ "publish": true, "squash": true }))
        );
    }

    #[tokio::test]
    async fn shows_and_edits_linear_settings() {
        let server = server().await;
        server
            .post("/api/connections", linear("linear.app/nirvana"))
            .await;

        let defaults = server.get("/api/connections/Linear/settings").await;
        server
            .patch(
                "/api/connections/Linear/settings",
                json!({ "publish": true }),
            )
            .await;
        let after = server.get("/api/connections/Linear/settings").await;

        assert_eq!(
            defaults,
            (StatusCode::OK, json!({ "publish": false, "squash": false }))
        );
        assert_eq!(
            after,
            (StatusCode::OK, json!({ "publish": true, "squash": false }))
        );
    }

    #[tokio::test]
    async fn settings_of_a_missing_connection_are_not_found() {
        let server = server().await;

        let (shown, _) = server.get("/api/connections/nope/settings").await;
        let (edited, _) = server
            .patch("/api/connections/nope/settings", json!({ "publish": true }))
            .await;

        assert_eq!(shown, StatusCode::NOT_FOUND);
        assert_eq!(edited, StatusCode::NOT_FOUND);
    }
}
