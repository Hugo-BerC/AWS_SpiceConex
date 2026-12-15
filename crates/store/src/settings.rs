//! `settings.toml`: schema version, atomic writes, corrupt file moved aside.
use crate::fsutil::atomic_write;
use core::error::AppError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 1;

/// User settings. Unknown keys are rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    pub schema_version: u32,
    /// Patterns on profile name or account ID that mark a context as production. Empty by default.
    pub production_patterns: Vec<String>,
    /// Patterns that mark a context as read-only.
    pub read_only_patterns: Vec<String>,
    /// Use `aws sso login --use-device-code`.
    pub device_code: bool,
    /// Explicit AWS CLI path. `None` searches `PATH`.
    pub aws_cli_path: Option<String>,
    /// Explicit Session Manager plugin path.
    pub plugin_path: Option<String>,
    /// Refresh credentials when fewer than this many minutes remain.
    pub refresh_minutes: u32,
    /// Show an opt-in notice when a new version exists.
    pub update_notice: bool,
    /// Sidebar groups the user collapsed (display preference only).
    pub collapsed_groups: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            production_patterns: Vec::new(),
            read_only_patterns: Vec::new(),
            device_code: false,
            aws_cli_path: None,
            plugin_path: None,
            refresh_minutes: 5,
            update_notice: false,
            collapsed_groups: Vec::new(),
        }
    }
}

/// Result of loading settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSettings {
    pub settings: Settings,
    /// True when the file was unreadable as settings and moved to `*.bad`; defaults are in use.
    pub recovered_from_corrupt: bool,
}

pub struct FileSettingsStore {
    path: PathBuf,
}

impl FileSettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Missing file gives defaults. A corrupt file (invalid TOML, unknown keys) is renamed
    /// `settings.toml.bad` and defaults are returned.
    pub fn load(&self) -> Result<LoadedSettings, AppError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LoadedSettings {
                    settings: Settings::default(),
                    recovered_from_corrupt: false,
                })
            }
            Err(e) => return Err(AppError::store(&format!("cannot read settings: {e}"))),
        };
        match toml::from_str::<Settings>(&text) {
            Ok(s) if s.schema_version == SCHEMA_VERSION => Ok(LoadedSettings {
                settings: s,
                recovered_from_corrupt: false,
            }),
            Ok(s) => Err(AppError::store(&format!(
                "unsupported settings schema version {}",
                s.schema_version
            ))),
            Err(_) => {
                let mut bad = self.path.as_os_str().to_owned();
                bad.push(".bad");
                fs::rename(&self.path, &bad)
                    .map_err(|e| AppError::store(&format!("cannot move corrupt settings: {e}")))?;
                Ok(LoadedSettings {
                    settings: Settings::default(),
                    recovered_from_corrupt: true,
                })
            }
        }
    }

    /// Atomic replace: the previous file is untouched if anything fails.
    pub fn save(&self, settings: &Settings) -> Result<(), AppError> {
        let text = toml::to_string_pretty(settings)
            .map_err(|e| AppError::store(&format!("cannot encode settings: {e}")))?;
        atomic_write(&self.path, text.as_bytes())
            .map_err(|e| AppError::store(&format!("cannot write settings: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("spiceconex-settings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        assert!(fs::create_dir_all(&p).is_ok());
        p
    }

    #[test]
    fn settings_atomic_write() {
        let d = dir("atomic");
        let store = FileSettingsStore::new(d.join("settings.toml"));
        assert_eq!(store.load().map(|l| l.settings), Ok(Settings::default()));
        let s = Settings {
            production_patterns: vec!["prod-*".to_owned()],
            device_code: true,
            ..Settings::default()
        };
        assert!(store.save(&s).is_ok());
        assert_eq!(store.load().map(|l| l.settings), Ok(s));
        assert!(
            !d.join("settings.toml.tmp").exists(),
            "temp file is renamed away"
        );
        // A second write replaces the first.
        let s2 = Settings {
            refresh_minutes: 9,
            ..Settings::default()
        };
        assert!(store.save(&s2).is_ok());
        assert_eq!(store.load().map(|l| l.settings.refresh_minutes), Ok(9));
    }

    #[test]
    fn save_failure_leaves_previous_file() {
        let d = dir("failsave");
        let store = FileSettingsStore::new(d.join("settings.toml"));
        let first = Settings {
            refresh_minutes: 7,
            ..Settings::default()
        };
        assert!(store.save(&first).is_ok());
        // A directory where the temp file must go makes the write fail before the rename.
        assert!(fs::create_dir(d.join("settings.toml.tmp")).is_ok());
        assert!(store.save(&Settings::default()).is_err());
        assert_eq!(store.load().map(|l| l.settings), Ok(first));
    }

    #[test]
    fn corrupt_settings_renamed_bad() {
        let d = dir("corrupt");
        let path = d.join("settings.toml");
        assert!(fs::write(&path, "this is = [not toml").is_ok());
        let loaded = FileSettingsStore::new(&path).load();
        assert_eq!(
            loaded,
            Ok(LoadedSettings {
                settings: Settings::default(),
                recovered_from_corrupt: true
            })
        );
        assert!(d.join("settings.toml.bad").exists());
        assert!(!path.exists());
    }

    #[test]
    fn unknown_keys_are_rejected_as_corrupt() {
        let d = dir("unknown");
        let path = d.join("settings.toml");
        assert!(fs::write(&path, "schema_version = 1\nsurprise = true\n").is_ok());
        let loaded = FileSettingsStore::new(&path).load();
        assert_eq!(loaded.map(|l| l.recovered_from_corrupt), Ok(true));
    }

    #[test]
    fn unsupported_schema_version_is_an_error() {
        let d = dir("schema");
        let path = d.join("settings.toml");
        assert!(fs::write(&path, "schema_version = 99\n").is_ok());
        assert!(FileSettingsStore::new(&path).load().is_err());
        assert!(path.exists());
    }
}
