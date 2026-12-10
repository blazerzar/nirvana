//! Machine config (`config.toml`).
//!
//! The file is read according to its `schema_version`:
//!
//! - missing in an empty file: the defaults
//! - missing in a flat file without sections: 0.1 format, replaced with the
//!   defaults by `legacy_010`
//! - missing in any other file: [`ConfigError::MissingSchema`]
//! - `1`: 0.3 sectioned format, parsed by `legacy_030`
//! - `2`: the current format
//! - anything else: [`ConfigError::UnsupportedSchema`]
//!
//! Each legacy module converts its TOML table to the current [`AppConfig`].
//! A legacy format without `schema_version` is detected by its module.
//! A file in an older format is backed up and rewritten on load.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::fs;
use tracing::info;

use crate::paths::{AppPaths, backup_path};

mod legacy_010;
mod legacy_030;

const CURRENT_SCHEMA_VERSION: i64 = 2;

/// Config keys as `section.key`, in the order of [`AppConfig`].
pub(crate) const KEYS: &[&str] = &[
    "core.profile",
    "core.port",
    "gui.theme",
    "gui.server",
    "gui.renderer",
    "idle.enabled",
    "idle.methods",
    "idle.threshold_secs",
    "log.level",
];

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("config I/O error")]
    Io(#[from] std::io::Error),
    #[error("config parse error")]
    Parse(#[from] toml::de::Error),
    #[error("config save error")]
    Save(#[from] toml::ser::Error),
    #[error("unsupported config schema_version: {0}")]
    UnsupportedSchema(toml::Value),
    #[error("config has sections but no schema_version")]
    MissingSchema,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Schema {
    Empty,
    Legacy010,
    Legacy030,
    Current,
}

impl Schema {
    fn of(table: &toml::Table) -> Result<Self, ConfigError> {
        match table.get("schema_version") {
            None if table.is_empty() => Ok(Self::Empty),
            None if legacy_010::is_flat(table) => Ok(Self::Legacy010),
            None => Err(ConfigError::MissingSchema),
            Some(toml::Value::Integer(1)) => Ok(Self::Legacy030),
            Some(toml::Value::Integer(CURRENT_SCHEMA_VERSION)) => Ok(Self::Current),
            Some(version) => Err(ConfigError::UnsupportedSchema(version.clone())),
        }
    }

    fn is_legacy(self) -> bool {
        matches!(self, Self::Legacy010 | Self::Legacy030)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct AppConfig {
    schema_version: i64,
    #[serde(default)]
    pub(crate) core: CoreConfig,
    #[serde(default)]
    pub(crate) gui: GuiConfig,
    #[serde(default)]
    pub(crate) idle: IdleConfig,
    #[serde(default)]
    pub(crate) log: LogConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            core: CoreConfig::default(),
            gui: GuiConfig::default(),
            idle: IdleConfig::default(),
            log: LogConfig::default(),
        }
    }
}

/// Returns `log.level` from `config.toml`, or `None` if the file is missing,
/// unreadable, not in the current schema or has no valid level.
///
/// Used to build the log filter before [`AppConfig::load`] runs, so it does
/// not migrate the file or report errors. `load` reports them.
pub(crate) fn log_level(paths: &AppPaths) -> Option<LogLevel> {
    startup_value(paths, "log", "level")
}

/// Returns `gui.renderer` from `config.toml`, or `None` in the same cases as
/// [`log_level`].
///
/// Used to select the renderer before the GUI starts and [`AppConfig::load`]
/// runs.
pub(crate) fn renderer(paths: &AppPaths) -> Option<Renderer> {
    startup_value(paths, "gui", "renderer")
}

fn startup_value<T: DeserializeOwned>(paths: &AppPaths, section: &str, name: &str) -> Option<T> {
    let table: toml::Table = std::fs::read_to_string(&paths.config_file)
        .ok()?
        .parse()
        .ok()?;
    if table.get("schema_version")?.as_integer()? != CURRENT_SCHEMA_VERSION {
        return None;
    }
    table.get(section)?.get(name)?.clone().try_into().ok()
}

impl AppConfig {
    fn parse(schema: Schema, table: toml::Table) -> Result<Self, ConfigError> {
        match schema {
            Schema::Empty => Ok(Self::default()),
            Schema::Legacy010 => legacy_010::parse(table),
            Schema::Legacy030 => legacy_030::parse(table),
            Schema::Current => Ok(table.try_into()?),
        }
    }

    /// Reads `config.toml` and returns it in the current format.
    ///
    /// A missing file gives the defaults and nothing is written. A file in an
    /// older format is copied to `data_dir/backup` and rewritten in the
    /// current format with only non-default values.
    pub(crate) async fn load(paths: &AppPaths) -> Result<Self, ConfigError> {
        if !fs::try_exists(&paths.config_file).await? {
            return Ok(Self::default());
        }
        let table: toml::Table = fs::read_to_string(&paths.config_file).await?.parse()?;
        let schema = Schema::of(&table)?;
        let config = Self::parse(schema, table)?;
        if schema.is_legacy() {
            let backup_path =
                backup_path(&paths.config_file, &paths.data_dir.join("backup")).await?;
            fs::copy(&paths.config_file, &backup_path).await?;
            info!("config backed up to {}", backup_path.display());
            config.write(paths, &toml::Table::new()).await?;
            info!("config migrated from {schema:?} to schema version {CURRENT_SCHEMA_VERSION}");
        }
        Ok(config)
    }

    /// Writes the config to `config.toml` in the current format, creating the
    /// config directory if it does not exist.
    ///
    /// A key is written only if its value differs from the default or the key
    /// is already present in the file. `schema_version` is always written. A
    /// file that cannot be read is overwritten.
    pub(crate) async fn save(&self, paths: &AppPaths) -> Result<(), ConfigError> {
        self.write(paths, &existing_table(paths).await).await
    }

    /// Writes the config like [`save`](Self::save), as if `key`
    /// (`section.key`) was not present in the file.
    pub(crate) async fn save_without(
        &self,
        paths: &AppPaths,
        key: &str,
    ) -> Result<(), ConfigError> {
        let mut existing = existing_table(paths).await;
        if let Some((section, name)) = key.split_once('.')
            && let Some(section) = existing
                .get_mut(section)
                .and_then(toml::Value::as_table_mut)
        {
            section.remove(name);
        }
        self.write(paths, &existing).await
    }

    /// Returns the table [`save`](Self::save) would write, given the
    /// [`defaults_table`].
    pub(crate) async fn saved_table(
        &self,
        paths: &AppPaths,
        defaults: &toml::Table,
    ) -> Result<toml::Table, ConfigError> {
        self.table_without_defaults(&existing_table(paths).await, defaults)
    }

    /// Writes the config like [`save`](Self::save), keeping default values
    /// only for keys present in `existing`.
    async fn write(&self, paths: &AppPaths, existing: &toml::Table) -> Result<(), ConfigError> {
        let table = self.table_without_defaults(existing, &defaults_table()?)?;
        fs::create_dir_all(&paths.config_dir).await?;
        let temp_file = paths.config_file.with_extension("toml.tmp");
        fs::write(&temp_file, toml::to_string_pretty(&table)?).await?;
        fs::rename(&temp_file, &paths.config_file).await?;
        Ok(())
    }

    /// Returns the config as a table without default values, except for keys
    /// present in `existing`. `schema_version` is always kept.
    fn table_without_defaults(
        &self,
        existing: &toml::Table,
        defaults: &toml::Table,
    ) -> Result<toml::Table, ConfigError> {
        let mut table = toml::Table::try_from(self)?;
        table.retain(|key, value| {
            if key == "schema_version" {
                return true;
            }
            let existing = existing.get(key);
            let default = defaults.get(key);
            match value {
                toml::Value::Table(keys) => {
                    keys.retain(|key, value| {
                        existing.and_then(|s| s.get(key)).is_some()
                            || default.and_then(|s| s.get(key)) != Some(value)
                    });
                    !keys.is_empty()
                }
                value => existing.is_some() || default != Some(value),
            }
        });
        Ok(table)
    }
}

/// Returns the default config as a table.
pub(crate) fn defaults_table() -> Result<toml::Table, ConfigError> {
    Ok(toml::Table::try_from(AppConfig::default())?)
}

/// Returns the content of `config.toml`, or an empty table if it cannot be
/// read.
async fn existing_table(paths: &AppPaths) -> toml::Table {
    fs::read_to_string(&paths.config_file)
        .await
        .ok()
        .and_then(|content| content.parse().ok())
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct CoreConfig {
    #[serde(default)]
    pub(crate) profile: Option<String>,
    #[serde(default = "default_port")]
    pub(crate) port: u16,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            profile: None,
            port: default_port(),
        }
    }
}

fn default_port() -> u16 {
    5167
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct GuiConfig {
    #[serde(default)]
    pub(crate) theme: Theme,
    #[serde(default = "default_server")]
    pub(crate) server: bool,
    #[serde(default)]
    pub(crate) renderer: Renderer,
}

impl Default for GuiConfig {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            server: default_server(),
            renderer: Renderer::default(),
        }
    }
}

fn default_server() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// How the GUI is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Renderer {
    /// On the GPU, or on the CPU when no GPU is available at startup.
    #[default]
    Auto,
    /// On the CPU.
    Software,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub(crate) struct LogConfig {
    pub(crate) level: Option<LogLevel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct IdleConfig {
    #[serde(default = "default_idle_enabled")]
    pub enabled: bool,
    #[serde(default = "default_idle_methods")]
    pub methods: Vec<IdleMethod>,
    #[serde(default = "default_idle_threshold_secs")]
    pub threshold_secs: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IdleMethod {
    Lock,
    Sleep,
    Input,
}

impl IdleMethod {
    pub const ALL: [Self; 3] = [Self::Lock, Self::Sleep, Self::Input];
}

impl Default for IdleConfig {
    fn default() -> Self {
        Self {
            enabled: default_idle_enabled(),
            methods: default_idle_methods(),
            threshold_secs: default_idle_threshold_secs(),
        }
    }
}

fn default_idle_enabled() -> bool {
    true
}

fn default_idle_methods() -> Vec<IdleMethod> {
    IdleMethod::ALL.to_vec()
}

fn default_idle_threshold_secs() -> u64 {
    300
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const FIXTURE_010: &str = include_str!("../../tests/fixtures/v0_3_0/config_010.toml");
    pub(super) const FIXTURE_020: &str =
        include_str!("../../tests/fixtures/v0_3_0/config_020.toml");
    pub(super) const FIXTURE_030: &str =
        include_str!("../../tests/fixtures/v0_3_0/config_030.toml");

    /// Parses the content of a config file into the current config.
    pub(super) fn parse(content: &str) -> Result<AppConfig, ConfigError> {
        let table: toml::Table = content.parse()?;
        AppConfig::parse(Schema::of(&table)?, table)
    }

    #[test]
    fn parses_current_format() {
        let config = parse(
            r#"
schema_version = 2

[core]
profile = "work"
port = 8080

[gui]
theme = "dark"
server = false
renderer = "software"

[idle]
enabled = false
methods = ["lock", "input"]
threshold_secs = 600

[log]
level = "debug"
"#,
        )
        .unwrap();

        assert_eq!(
            config,
            AppConfig {
                schema_version: 2,
                core: CoreConfig {
                    profile: Some("work".into()),
                    port: 8080,
                },
                gui: GuiConfig {
                    theme: Theme::Dark,
                    server: false,
                    renderer: Renderer::Software,
                },
                idle: IdleConfig {
                    enabled: false,
                    methods: vec![IdleMethod::Lock, IdleMethod::Input],
                    threshold_secs: 600,
                },
                log: LogConfig {
                    level: Some(LogLevel::Debug),
                },
            }
        );
    }

    #[test]
    fn keys_are_all_config_keys() {
        let config = AppConfig {
            schema_version: CURRENT_SCHEMA_VERSION,
            core: CoreConfig {
                profile: Some("work".into()),
                port: 8080,
            },
            gui: GuiConfig {
                theme: Theme::Dark,
                server: false,
                renderer: Renderer::Software,
            },
            idle: IdleConfig {
                enabled: false,
                methods: vec![IdleMethod::Lock],
                threshold_secs: 600,
            },
            log: LogConfig {
                level: Some(LogLevel::Debug),
            },
        };

        let mut keys: Vec<String> = toml::Table::try_from(config)
            .unwrap()
            .into_iter()
            .filter_map(|(section, keys)| Some((section, keys.as_table()?.clone())))
            .flat_map(|(section, keys)| {
                keys.into_iter()
                    .map(move |(key, _)| format!("{section}.{key}"))
            })
            .collect();
        keys.sort();
        let mut expected = KEYS.to_vec();
        expected.sort();

        assert_eq!(keys, expected);
    }

    #[test]
    fn unknown_log_level_fails() {
        let result = parse("schema_version = 2\n\n[log]\nlevel = \"verbose\"");

        assert!(matches!(result, Err(ConfigError::Parse(_))));
    }

    #[test]
    fn log_level_reads_level_from_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path());
        fs::write(
            &paths.config_file,
            "schema_version = 2\n\n[log]\nlevel = \"warn\"",
        )
        .unwrap();

        assert_eq!(log_level(&paths), Some(LogLevel::Warn));
    }

    #[test]
    fn log_level_is_none_without_valid_level() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path());
        assert_eq!(log_level(&paths), None);

        for content in [
            FIXTURE_030,
            "not = [valid",
            "schema_version = 2\n\n[log]\nlevel = \"verbose\"",
            "schema_version = 1\n\n[log]\nlevel = \"warn\"",
            "[log]\nlevel = \"warn\"",
        ] {
            fs::write(&paths.config_file, content).unwrap();
            assert_eq!(log_level(&paths), None, "{content}");
        }
    }

    #[test]
    fn renderer_reads_renderer_from_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path());
        assert_eq!(renderer(&paths), None);

        fs::write(
            &paths.config_file,
            "schema_version = 2\n\n[gui]\nrenderer = \"software\"",
        )
        .unwrap();
        assert_eq!(renderer(&paths), Some(Renderer::Software));
    }

    #[test]
    fn saved_config_parses_back() {
        let config = AppConfig {
            core: CoreConfig {
                profile: Some("work".into()),
                ..CoreConfig::default()
            },
            ..AppConfig::default()
        };

        let content = toml::to_string_pretty(&config).unwrap();

        assert_eq!(parse(&content).unwrap(), config);
    }

    #[test]
    fn sections_without_schema_version_fail() {
        let result = parse("[gui]\ntheme = \"dark\"");

        assert!(matches!(result, Err(ConfigError::MissingSchema)));
    }

    #[test]
    fn defaults_idle_enabled_with_all_methods() {
        let config = AppConfig::default();

        assert!(config.idle.enabled);
        assert_eq!(config.idle.methods, IdleMethod::ALL);
        assert_eq!(config.idle.threshold_secs, 300);
    }

    /// Saves `config` in a temporary directory and returns the saved
    /// `config.toml`.
    ///
    /// `file_before_save` is the content of `config.toml` before saving, `None`
    /// means the file does not exist yet.
    async fn save_and_read(config: &AppConfig, file_before_save: Option<&str>) -> toml::Table {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path());
        if let Some(content) = file_before_save {
            fs::write(&paths.config_file, content).unwrap();
        }
        config.save(&paths).await.unwrap();
        fs::read_to_string(&paths.config_file)
            .unwrap()
            .parse()
            .unwrap()
    }

    #[tokio::test]
    async fn saves_only_schema_version_for_defaults() {
        let saved = save_and_read(&AppConfig::default(), None).await;

        assert_eq!(saved, "schema_version = 2".parse().unwrap());
    }

    #[tokio::test]
    async fn saves_non_default_values() {
        let config = AppConfig {
            core: CoreConfig {
                profile: Some("work".into()),
                ..CoreConfig::default()
            },
            idle: IdleConfig {
                enabled: default_idle_enabled(),
                methods: default_idle_methods(),
                threshold_secs: 450,
            },
            log: LogConfig {
                level: Some(LogLevel::Warn),
            },
            ..AppConfig::default()
        };

        let saved = save_and_read(&config, None).await;

        assert_eq!(
            saved,
            r#"
schema_version = 2

[core]
profile = "work"

[idle]
threshold_secs = 450

[log]
level = "warn"
"#
            .parse()
            .unwrap()
        );
    }

    #[tokio::test]
    async fn keeps_default_values_already_in_file() {
        let saved = save_and_read(
            &AppConfig::default(),
            Some(
                r#"
schema_version = 2

[idle]
enabled = true
"#,
            ),
        )
        .await;

        assert_eq!(
            saved,
            r#"
schema_version = 2

[idle]
enabled = true
"#
            .parse()
            .unwrap()
        );
    }

    #[tokio::test]
    async fn writes_default_values_when_key_already_in_file() {
        let saved = save_and_read(
            &AppConfig::default(),
            Some(
                r#"
schema_version = 2

[idle]
enabled = false
"#,
            ),
        )
        .await;

        assert_eq!(
            saved,
            r#"
schema_version = 2

[idle]
enabled = true
"#
            .parse()
            .unwrap()
        );
    }

    /// Returns the files in `data_dir/backup`, empty if the directory does not
    /// exist.
    fn backups(paths: &AppPaths) -> Vec<std::path::PathBuf> {
        fs::read_dir(paths.data_dir.join("backup"))
            .map(|entries| entries.map(|entry| entry.unwrap().path()).collect())
            .unwrap_or_default()
    }

    /// Writes `content` to `config.toml` in `dir` and loads it.
    async fn load_file(
        dir: &std::path::Path,
        content: &str,
    ) -> (AppPaths, Result<AppConfig, ConfigError>) {
        let paths = AppPaths::in_dir(dir);
        fs::write(&paths.config_file, content).unwrap();
        let result = AppConfig::load(&paths).await;
        (paths, result)
    }

    #[tokio::test]
    async fn loading_030_fixture_backs_it_up() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, result) = load_file(dir.path(), FIXTURE_030).await;
        result.unwrap();

        let backups = backups(&paths);
        assert_eq!(backups.len(), 1);
        let name = backups[0].file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("config.toml.") && name.ends_with(".bak"));
        assert_eq!(fs::read(&backups[0]).unwrap(), FIXTURE_030.as_bytes());
    }

    #[tokio::test]
    async fn loading_030_fixture_rewrites_only_non_default_values() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, result) = load_file(dir.path(), FIXTURE_030).await;
        result.unwrap();

        let saved: toml::Table = fs::read_to_string(&paths.config_file)
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            saved,
            r#"
schema_version = 2

[gui]
theme = "dark"

[idle]
methods = ["lock"]
threshold_secs = 600
"#
            .parse()
            .unwrap()
        );
    }

    #[tokio::test]
    async fn reloading_migrated_config_skips_backup_and_rewrite() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, result) = load_file(dir.path(), FIXTURE_030).await;
        let migrated = result.unwrap();
        let content = fs::read_to_string(&paths.config_file).unwrap();

        assert_eq!(backups(&paths).len(), 1);
        assert_eq!(AppConfig::load(&paths).await.unwrap(), migrated);
        assert_eq!(backups(&paths).len(), 1);
        assert_eq!(fs::read_to_string(&paths.config_file).unwrap(), content);
    }

    #[tokio::test]
    async fn loading_010_fixture_backs_it_up_and_writes_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, result) = load_file(dir.path(), FIXTURE_010).await;

        assert_eq!(result.unwrap(), AppConfig::default());
        assert_eq!(backups(&paths).len(), 1);
        assert_eq!(
            fs::read_to_string(&paths.config_file)
                .unwrap()
                .parse::<toml::Table>()
                .unwrap(),
            "schema_version = 2".parse().unwrap()
        );
    }

    #[tokio::test]
    async fn parse_error_leaves_file_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, result) = load_file(dir.path(), "not = [valid").await;

        assert!(matches!(result, Err(ConfigError::Parse(_))));
        assert_eq!(
            fs::read_to_string(&paths.config_file).unwrap(),
            "not = [valid"
        );
        assert!(backups(&paths).is_empty());
    }

    #[tokio::test]
    async fn unsupported_schema_version_fails_and_leaves_file_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, result) = load_file(dir.path(), "schema_version = 3").await;

        assert!(matches!(result, Err(ConfigError::UnsupportedSchema(_))));
        assert_eq!(
            fs::read_to_string(&paths.config_file).unwrap(),
            "schema_version = 3"
        );
        assert!(backups(&paths).is_empty());
    }

    #[tokio::test]
    async fn comment_only_file_gives_defaults_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (paths, result) = load_file(dir.path(), "# theme = \"dark\"\n").await;

        assert_eq!(result.unwrap(), AppConfig::default());
        assert_eq!(
            fs::read_to_string(&paths.config_file).unwrap(),
            "# theme = \"dark\"\n"
        );
        assert!(backups(&paths).is_empty());
    }

    #[tokio::test]
    async fn missing_file_gives_defaults_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::in_dir(dir.path());

        assert_eq!(AppConfig::load(&paths).await.unwrap(), AppConfig::default());
        assert!(!paths.config_file.exists());
        assert!(!paths.data_dir.join("backup").exists());
    }

    #[tokio::test]
    async fn overwrites_unreadable_file() {
        let config = AppConfig {
            core: CoreConfig {
                profile: Some("work".into()),
                ..CoreConfig::default()
            },
            ..AppConfig::default()
        };

        let saved = save_and_read(&config, Some("not = [valid")).await;

        assert_eq!(
            saved,
            r#"
schema_version = 2

[core]
profile = "work"
"#
            .parse()
            .unwrap()
        );
    }
}
