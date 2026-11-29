use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use nirvana_core::{DomainError, Nirvana, NirvanaError};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::web::api::{Error, Json};

pub(super) fn router() -> Router<Arc<Nirvana>> {
    Router::new()
        .route("/profiles", get(list).post(create))
        .route("/profiles/{name}", patch(rename).delete(delete))
        .route("/profiles/{name}/switch", post(switch))
}

#[derive(Serialize)]
struct Profile {
    name: String,
    active: bool,
}

#[derive(Deserialize)]
struct NewProfile {
    name: String,
    #[serde(default)]
    switch: bool,
}

#[derive(Deserialize)]
struct Rename {
    name: String,
}

#[derive(Serialize)]
struct Switched {
    switched: bool,
}

#[derive(Serialize)]
struct Deleted {
    active: Option<String>,
}

async fn list(State(nirvana): State<Arc<Nirvana>>) -> Result<Json<Vec<Profile>>, Error> {
    let active = match nirvana.active_profile().await {
        Ok(active) => Some(active.profile.name),
        Err(NirvanaError::Domain(DomainError::NoActiveProfile)) => None,
        Err(e) => return Err(e.into()),
    };
    let profiles = nirvana
        .list_profiles()
        .await?
        .into_iter()
        .map(|profile| Profile {
            active: active.as_ref() == Some(&profile.name),
            name: profile.name,
        })
        .collect();
    Ok(Json(profiles))
}

async fn create(
    State(nirvana): State<Arc<Nirvana>>,
    Json(new): Json<NewProfile>,
) -> Result<(StatusCode, Json<Profile>), Error> {
    let created = nirvana.create_profile(new.name).await?;
    info!(name = %created.name, "profile created");
    if new.switch {
        nirvana.switch_profile(&created.name).await?;
        info!(name = %created.name, "profile switched");
    }
    let profile = Profile {
        name: created.name,
        active: new.switch,
    };
    Ok((StatusCode::CREATED, Json(profile)))
}

async fn switch(
    State(nirvana): State<Arc<Nirvana>>,
    Path(name): Path<String>,
) -> Result<Json<Switched>, Error> {
    let switched = nirvana.switch_profile(&name).await?;
    if switched {
        info!(%name, "profile switched");
    }
    Ok(Json(Switched { switched }))
}

async fn rename(
    State(nirvana): State<Arc<Nirvana>>,
    Path(name): Path<String>,
    Json(rename): Json<Rename>,
) -> Result<StatusCode, Error> {
    nirvana.rename_profile(&name, rename.name.clone()).await?;
    info!(%name, new_name = %rename.name, "profile renamed");
    Ok(StatusCode::NO_CONTENT)
}

async fn delete(
    State(nirvana): State<Arc<Nirvana>>,
    Path(name): Path<String>,
) -> Result<Json<Deleted>, Error> {
    let active = nirvana.delete_profile(&name).await?;
    info!(%name, "profile deleted");
    if let Some(active) = &active {
        info!(name = %active, "profile switched");
    }
    Ok(Json(Deleted { active }))
}

#[cfg(test)]
mod tests {
    use axum::http::Method;
    use serde_json::json;

    use super::*;
    use crate::web::testing::TestServer;

    async fn server_with(profiles: &[&str]) -> TestServer {
        let mut server = TestServer::empty().await;
        for name in profiles {
            server.use_profile(name).await;
        }
        server
    }

    #[tokio::test]
    async fn lists_no_profiles_on_a_fresh_database() {
        let server = TestServer::empty().await;

        assert_eq!(
            server.get("/api/profiles").await,
            (StatusCode::OK, json!([]))
        );
    }

    #[tokio::test]
    async fn creates_profile_and_switches_to_it() {
        let server = TestServer::empty().await;

        let created = server
            .post("/api/profiles", json!({ "name": "work", "switch": true }))
            .await;
        assert_eq!(
            created,
            (
                StatusCode::CREATED,
                json!({ "name": "work", "active": true })
            )
        );

        let (_, profiles) = server.get("/api/profiles").await;
        assert_eq!(profiles, json!([{ "name": "work", "active": true }]));
    }

    #[tokio::test]
    async fn creates_profile_without_switching() {
        let server = server_with(&["work"]).await;

        let created = server
            .post("/api/profiles", json!({ "name": "home" }))
            .await;
        assert_eq!(
            created,
            (
                StatusCode::CREATED,
                json!({ "name": "home", "active": false })
            )
        );

        let (_, profiles) = server.get("/api/profiles").await;
        assert_eq!(
            profiles,
            json!([
                { "name": "work", "active": true },
                { "name": "home", "active": false },
            ])
        );
    }

    #[tokio::test]
    async fn rejects_duplicate_and_empty_names() {
        let server = server_with(&["work"]).await;

        let duplicate = server
            .post("/api/profiles", json!({ "name": "work" }))
            .await;
        assert_eq!(
            duplicate,
            (
                StatusCode::CONFLICT,
                json!({ "error": "profile 'work' already exists" })
            )
        );

        let (empty, _) = server.post("/api/profiles", json!({ "name": " " })).await;
        assert_eq!(empty, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn rejects_unreadable_bodies_with_an_error() {
        let server = TestServer::empty().await;

        let (malformed, malformed_body) = server
            .send(Method::POST, "/api/profiles", Some("{".to_string()))
            .await;
        assert_eq!(malformed, StatusCode::BAD_REQUEST);
        assert!(malformed_body["error"].is_string(), "{malformed_body}");

        let (missing, missing_body) = server.post("/api/profiles", json!({})).await;
        assert_eq!(missing, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(missing_body["error"].is_string(), "{missing_body}");
    }

    #[tokio::test]
    async fn switches_profile() {
        let server = server_with(&["work", "home"]).await;

        let switched = server.post("/api/profiles/work/switch", json!({})).await;
        assert_eq!(switched, (StatusCode::OK, json!({ "switched": true })));

        let again = server.post("/api/profiles/work/switch", json!({})).await;
        assert_eq!(again, (StatusCode::OK, json!({ "switched": false })));

        let (missing, _) = server.post("/api/profiles/nope/switch", json!({})).await;
        assert_eq!(missing, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn renames_profile() {
        let server = server_with(&["work", "home"]).await;

        let renamed = server
            .patch("/api/profiles/work", json!({ "name": "office" }))
            .await;
        assert_eq!(renamed, (StatusCode::NO_CONTENT, json!(null)));

        let (taken, _) = server
            .patch("/api/profiles/office", json!({ "name": "home" }))
            .await;
        assert_eq!(taken, StatusCode::CONFLICT);

        let (_, profiles) = server.get("/api/profiles").await;
        assert_eq!(
            profiles,
            json!([
                { "name": "office", "active": false },
                { "name": "home", "active": true },
            ])
        );
    }

    #[tokio::test]
    async fn renamed_active_profile_stays_active() {
        let server = server_with(&["work"]).await;

        let renamed = server
            .patch("/api/profiles/work", json!({ "name": "office" }))
            .await;
        assert_eq!(renamed, (StatusCode::NO_CONTENT, json!(null)));

        let (_, profiles) = server.get("/api/profiles").await;
        assert_eq!(profiles, json!([{ "name": "office", "active": true }]));
    }

    #[tokio::test]
    async fn deleting_the_active_profile_activates_another() {
        let server = server_with(&["work", "home"]).await;

        let deleted = server.delete("/api/profiles/home").await;
        assert_eq!(deleted, (StatusCode::OK, json!({ "active": "work" })));

        let last = server.delete("/api/profiles/work").await;
        assert_eq!(last, (StatusCode::OK, json!({ "active": null })));
    }
}
