use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{AppSettings, BackupFrequency, UiTheme};

/// App prefs in `hummingbird.json` (paths, backups, monitoring). Probe history stays in SQLite.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// Full path to hummingbird.db. None/empty = next to the exe.
    pub database_path: Option<String>,
    /// Folder for dated backup copies. None/empty = `{app root}\backups`.
    pub backup_folder: Option<String>,
    #[serde(default)]
    pub backup_frequency: BackupFrequency,
    #[serde(default = "default_keep_count")]
    pub backup_keep_count: i32,
    pub last_backup_utc: Option<DateTime<Utc>>,
    #[serde(default)]
    pub monitoring: AppSettings,
    /// UI appearance: dark (default), light, or follow OS.
    #[serde(default)]
    pub ui_theme: UiTheme,
}

fn default_keep_count() -> i32 {
    14
}

impl AppConfig {
    pub fn clamp_keep_count(&mut self) {
        if self.backup_keep_count < 1 {
            self.backup_keep_count = 1;
        }
        if self.backup_keep_count > 365 {
            self.backup_keep_count = 365;
        }
    }
}
