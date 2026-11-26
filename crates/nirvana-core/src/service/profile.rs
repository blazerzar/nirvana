//! Profiles.
//!
//! All profiles live in one database. Connections, tickets and slots belong
//! to a profile. The active profile is machine state, stored by name as
//! `[core] profile` in `config.toml`.

use nirvana_entity::profile::Entity as ProfileEntity;
use nirvana_entity::{connection, credential, profile};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ActiveModelTrait, DatabaseConnection, EntityTrait, ModelTrait, QueryFilter, QueryOrder, SqlErr,
};
use tracing::warn;

use crate::domain::{ActiveProfile, Profile, SecretStore};
use crate::errors::{DomainError, NirvanaError};
use crate::secrets::delete_from_keychain;
use crate::service::Nirvana;

impl Nirvana {
    /// Makes the profile named `name` active and saves the config. Returns
    /// `false` if it was already active.
    ///
    /// # Errors
    ///
    /// Returns an error if the profile does not exist, the config is
    /// unavailable or cannot be saved, or the database query fails.
    pub async fn switch_profile(&self, name: &str) -> Result<bool, NirvanaError> {
        let mut config = self.config_mut().await?;
        match ProfileEntity::find_by_name(name).one(&self.db).await? {
            Some(_) if config.core.profile.as_deref() == Some(name) => Ok(false),
            Some(profile) => {
                let mut switched = config.clone();
                switched.core.profile = Some(profile.name);
                switched.save(&self.paths).await?;
                *config = switched;
                self.notify().await;
                Ok(true)
            }
            None => Err(DomainError::ProfileNotFound(name.to_owned()).into()),
        }
    }

    /// Returns all profiles, oldest first.
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails.
    pub async fn list_profiles(&self) -> Result<Vec<Profile>, NirvanaError> {
        Ok(ProfileEntity::find()
            .order_by_asc(profile::COLUMN.id)
            .all(&self.db)
            .await?)
    }

    /// Creates a profile named `name` without making it active.
    ///
    /// # Errors
    ///
    /// Returns an error if the name is empty, a profile with that name already
    /// exists or the database insert fails.
    pub async fn create_profile(&self, name: String) -> Result<Profile, NirvanaError> {
        if name.trim().is_empty() {
            return Err(DomainError::EmptyProfileName.into());
        }

        let profile = profile::ActiveModel {
            name: Set(name.clone()),
            ..Default::default()
        }
        .insert(&self.db)
        .await
        .map_err(|e| match e.sql_err() {
            Some(SqlErr::UniqueConstraintViolation(_)) => DomainError::ProfileExists(name).into(),
            _ => NirvanaError::from(e),
        })?;
        self.notify().await;
        Ok(profile)
    }

    /// Deletes the profile named `name` with its connections, tickets and
    /// slots, and removes the keyring entries of its connections.
    ///
    /// If it was the active profile, the oldest remaining profile becomes
    /// active and is returned, or none if no profile is left. Returns `None`
    /// if it was not the active profile. A keyring entry that cannot be
    /// removed is only logged.
    ///
    /// # Errors
    ///
    /// Returns an error if the profile does not exist, the config is
    /// unavailable or cannot be saved, or a database query fails.
    pub async fn delete_profile(&self, name: &str) -> Result<Option<String>, NirvanaError> {
        let mut config = self.config_mut().await?;
        let Some(profile) = ProfileEntity::find_by_name(name).one(&self.db).await? else {
            return Err(DomainError::ProfileNotFound(name.to_owned()).into());
        };
        let deletes_active = config.core.profile.as_deref() == Some(name);

        let keyring_accounts: Vec<String> = credential::Entity::find()
            .inner_join(connection::Entity)
            .filter(connection::COLUMN.profile_id.eq(profile.id))
            .all(&self.db)
            .await?
            .into_iter()
            .filter(|credential| credential.secret_store == SecretStore::Keyring)
            .map(|credential| credential.credential)
            .collect();
        profile.delete(&self.db).await?;
        for account in keyring_accounts {
            delete_from_keychain(&self.keyring, account).await;
        }

        if !deletes_active {
            self.notify().await;
            return Ok(None);
        }
        let active = resolve(&self.db, None).await?;
        let mut switched = config.clone();
        switched.core.profile.clone_from(&active);
        switched.save(&self.paths).await?;
        *config = switched;
        self.notify().await;
        Ok(active)
    }

    /// Returns the active profile with its connections, oldest first.
    ///
    /// # Errors
    ///
    /// Returns an error if no profile is active, the config is unavailable,
    /// a connection has invalid settings or the database query fails.
    pub async fn active_profile(&self) -> Result<ActiveProfile, NirvanaError> {
        let profile = self.find_active_profile().await?;
        let connections = self.find_connections(profile.id).await?;
        Ok(ActiveProfile {
            profile,
            connections,
        })
    }

    pub(super) async fn find_active_profile(&self) -> Result<Profile, NirvanaError> {
        let name = self
            .config()
            .await?
            .core
            .profile
            .clone()
            .ok_or(DomainError::NoActiveProfile)?;
        Ok(ProfileEntity::find_by_name(&name)
            .one(&self.db)
            .await?
            .ok_or(DomainError::NoActiveProfile)?)
    }

    /// Renames the profile named `name` to `new_name`. If it is the active
    /// profile, the config is updated to the new name.
    ///
    /// # Errors
    ///
    /// Returns an error if the profile does not exist, the new name is empty,
    /// a profile with the new name already exists, the config is unavailable
    /// or cannot be saved, or a database query fails.
    pub async fn rename_profile(&self, name: &str, new_name: String) -> Result<(), NirvanaError> {
        if new_name.trim().is_empty() {
            return Err(DomainError::EmptyProfileName.into());
        }

        let mut config = self.config_mut().await?;
        let Some(profile) = ProfileEntity::find_by_name(name).one(&self.db).await? else {
            return Err(DomainError::ProfileNotFound(name.to_owned()).into());
        };

        let mut profile: profile::ActiveModel = profile.into();
        profile.name = Set(new_name.clone());
        let renamed = profile
            .update(&self.db)
            .await
            .map_err(|e| match e.sql_err() {
                Some(SqlErr::UniqueConstraintViolation(_)) => {
                    NirvanaError::from(DomainError::ProfileExists(new_name))
                }
                _ => e.into(),
            })?;

        if config.core.profile.as_deref() == Some(name) {
            let mut renamed_config = config.clone();
            renamed_config.core.profile = Some(renamed.name);
            renamed_config.save(&self.paths).await?;
            *config = renamed_config;
        }
        self.notify().await;
        Ok(())
    }
}

/// Returns `configured` if a profile with that name exists, otherwise the
/// name of the oldest profile, or `None` if there are no profiles.
pub(crate) async fn resolve(
    db: &DatabaseConnection,
    configured: Option<String>,
) -> Result<Option<String>, NirvanaError> {
    if let Some(name) = &configured
        && ProfileEntity::find_by_name(name).one(db).await?.is_some()
    {
        return Ok(configured);
    }
    let oldest = ProfileEntity::find()
        .order_by_asc(profile::COLUMN.id)
        .one(db)
        .await?
        .map(|profile| profile.name);
    if let Some(name) = configured {
        warn!(%name, fallback = ?oldest, "configured profile not found");
    }
    Ok(oldest)
}

#[cfg(test)]
mod tests {
    use sea_orm::PaginatorTrait;

    use super::*;
    use crate::config::AppConfig;
    use crate::secrets::set_in_keychain;
    use crate::service::test_service::TestConnection::{Jira, KeyringJira, KeyringLinear};
    use crate::service::test_service::TestService;

    async fn profile_names(service: &Nirvana) -> Vec<String> {
        service
            .list_profiles()
            .await
            .unwrap()
            .into_iter()
            .map(|profile| profile.name)
            .collect()
    }

    #[tokio::test]
    async fn create_profile_adds_profile() {
        let service = TestService::new(&[]).await;

        let created = service.create_profile("work".to_string()).await.unwrap();

        assert_eq!(created.name, "work");
        assert_eq!(profile_names(&service).await, ["test", "work"]);
    }

    #[tokio::test]
    async fn create_profile_rejects_empty_name() {
        let service = TestService::new(&[]).await;

        let err = service.create_profile(" ".to_string()).await.unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::EmptyProfileName)
        ));
        assert_eq!(profile_names(&service).await, ["test"]);
    }

    #[tokio::test]
    async fn delete_profile_removes_keyring_entries_and_switches_active() {
        let service = TestService::new(&[Jira, KeyringJira, KeyringLinear]).await;
        set_in_keychain(&service.keyring, Jira.token().to_string(), "kept".into())
            .await
            .unwrap();
        service.create_profile("work".to_string()).await.unwrap();
        assert_eq!(
            service.keyring_passwords(),
            ["kept", KeyringJira.token(), KeyringLinear.token()]
        );

        let active = service.delete_profile("test").await.unwrap();

        assert_eq!(active.as_deref(), Some("work"));
        assert_eq!(profile_names(&service).await, ["work"]);
        assert!(
            service
                .active_profile()
                .await
                .unwrap()
                .connections
                .is_empty()
        );
        assert_eq!(service.keyring_passwords(), ["kept"]);
        assert_eq!(
            service.config().await.unwrap().core.profile.as_deref(),
            Some("work")
        );
    }

    #[tokio::test]
    async fn delete_profile_rejects_missing_profile() {
        let service = TestService::new(&[]).await;

        let err = service.delete_profile("missing").await.unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ProfileNotFound(name)) if name == "missing"
        ));
    }

    #[tokio::test]
    async fn create_profile_rejects_duplicate_name() {
        let service = TestService::new(&[]).await;

        let err = service
            .create_profile("test".to_string())
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ProfileExists(name)) if name == "test"
        ));
    }

    #[tokio::test]
    async fn switch_profile_saves_active_profile() {
        let service = TestService::new(&[]).await;
        service.create_profile("work".to_string()).await.unwrap();

        assert!(service.switch_profile("work").await.unwrap());

        assert_eq!(
            service.config().await.unwrap().core.profile.as_deref(),
            Some("work")
        );
        let saved = AppConfig::load(&service.paths).await.unwrap();
        assert_eq!(saved.core.profile.as_deref(), Some("work"));
    }

    #[tokio::test]
    async fn switch_to_active_profile_changes_nothing() {
        let service = TestService::new(&[]).await;
        std::fs::remove_file(&service.paths.config_file).unwrap();

        assert!(!service.switch_profile("test").await.unwrap());

        assert!(!service.paths.config_file.exists());
        assert_eq!(
            service.config().await.unwrap().core.profile.as_deref(),
            Some("test")
        );
    }

    #[tokio::test]
    async fn switch_profile_rejects_missing_profile() {
        let service = TestService::new(&[]).await;

        let err = service.switch_profile("missing").await.unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ProfileNotFound(name)) if name == "missing"
        ));
        assert_eq!(
            service.config().await.unwrap().core.profile.as_deref(),
            Some("test")
        );
    }

    #[tokio::test]
    async fn delete_profile_keeps_active_profile_when_deleting_another() {
        let mut service = TestService::new(&[Jira]).await;
        service.use_profile("work").await;
        service.seed(Jira).await;
        service.switch_profile("test").await.unwrap();

        let active = service.delete_profile("work").await.unwrap();

        assert_eq!(active, None);
        assert_eq!(profile_names(&service).await, ["test"]);
        assert_eq!(service.active_profile().await.unwrap().connections.len(), 1);
        assert_eq!(
            connection::Entity::find().count(&service.db).await.unwrap(),
            1
        );
        assert_eq!(
            service.config().await.unwrap().core.profile.as_deref(),
            Some("test")
        );
    }

    #[tokio::test]
    async fn active_profile_loads_its_connections() {
        let service = TestService::new(&[Jira]).await;
        service.create_profile("work".to_string()).await.unwrap();

        let profile = service.active_profile().await.unwrap();
        assert_eq!(profile.connections.len(), 1);
        assert_eq!(profile.connections[0].model.name, Jira.name());

        service.switch_profile("work").await.unwrap();
        assert!(
            service
                .active_profile()
                .await
                .unwrap()
                .connections
                .is_empty()
        );
    }

    #[tokio::test]
    async fn delete_last_profile_clears_active_profile() {
        let service = TestService::new(&[]).await;

        let active = service.delete_profile("test").await.unwrap();

        assert_eq!(active, None);
        assert!(profile_names(&service).await.is_empty());
        assert_eq!(service.config().await.unwrap().core.profile, None);
        let saved = AppConfig::load(&service.paths).await.unwrap();
        assert_eq!(saved.core.profile, None);
    }

    #[tokio::test]
    async fn rename_active_profile_updates_config() {
        let service = TestService::new(&[]).await;

        service
            .rename_profile("test", "personal".to_string())
            .await
            .unwrap();

        assert_eq!(profile_names(&service).await, ["personal"]);
        assert_eq!(
            service.config().await.unwrap().core.profile.as_deref(),
            Some("personal")
        );
        let saved = AppConfig::load(&service.paths).await.unwrap();
        assert_eq!(saved.core.profile.as_deref(), Some("personal"));
    }

    #[tokio::test]
    async fn rename_profile_keeps_active_profile_when_renaming_another() {
        let service = TestService::new(&[]).await;
        service.create_profile("work".to_string()).await.unwrap();

        service
            .rename_profile("work", "office".to_string())
            .await
            .unwrap();

        assert_eq!(profile_names(&service).await, ["test", "office"]);
        assert_eq!(
            service.config().await.unwrap().core.profile.as_deref(),
            Some("test")
        );
    }

    #[tokio::test]
    async fn rename_profile_rejects_duplicate_name() {
        let service = TestService::new(&[]).await;
        service.create_profile("work".to_string()).await.unwrap();

        let err = service
            .rename_profile("work", "test".to_string())
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ProfileExists(name)) if name == "test"
        ));
        assert_eq!(profile_names(&service).await, ["test", "work"]);
    }

    #[tokio::test]
    async fn rename_profile_rejects_missing_profile() {
        let service = TestService::new(&[]).await;

        let err = service
            .rename_profile("missing", "work".to_string())
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::ProfileNotFound(name)) if name == "missing"
        ));
    }

    #[tokio::test]
    async fn rename_profile_rejects_empty_name() {
        let service = TestService::new(&[]).await;

        let err = service
            .rename_profile("test", " ".to_string())
            .await
            .unwrap_err();

        assert!(matches!(
            err,
            NirvanaError::Domain(DomainError::EmptyProfileName)
        ));

        assert_eq!(profile_names(&service).await, ["test"]);
        assert_eq!(
            service.config().await.unwrap().core.profile.as_deref(),
            Some("test")
        );
    }

    #[tokio::test]
    async fn resolve_keeps_configured_profile() {
        let service = TestService::new(&[]).await;
        service.create_profile("work".to_string()).await.unwrap();

        let resolved = resolve(&service.db, Some("work".to_string()))
            .await
            .unwrap();

        assert_eq!(resolved.as_deref(), Some("work"));
    }

    #[tokio::test]
    async fn resolve_falls_back_to_first_profile() {
        let service = TestService::new(&[]).await;
        service.create_profile("work".to_string()).await.unwrap();

        let missing = resolve(&service.db, Some("missing".to_string()))
            .await
            .unwrap();
        let unset = resolve(&service.db, None).await.unwrap();

        assert_eq!(missing.as_deref(), Some("test"));
        assert_eq!(unset.as_deref(), Some("test"));
    }

    #[tokio::test]
    async fn resolve_without_profiles_is_none() {
        let service = TestService::new(&[]).await;
        service.delete_profile("test").await.unwrap();

        let resolved = resolve(&service.db, Some("test".to_string()))
            .await
            .unwrap();

        assert_eq!(resolved, None);
    }
}
