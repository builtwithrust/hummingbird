use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::Result;
use hummingbird_core::AppConfig;

use crate::paths::SqlitePaths;

pub struct JsonAppConfigStore {
    path: PathBuf,
    gate: Mutex<()>,
}

impl JsonAppConfigStore {
    pub fn new(config_path: Option<PathBuf>) -> Self {
        Self {
            path: config_path.unwrap_or_else(SqlitePaths::get_app_config_path),
            gate: Mutex::new(()),
        }
    }

    pub fn load(&self) -> AppConfig {
        let _lock = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        match fs::read_to_string(&self.path) {
            Ok(json) => serde_json::from_str(&json).unwrap_or_default(),
            Err(_) => AppConfig::default(),
        }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn save(&self, mut config: AppConfig) -> Result<()> {
        config.clamp_keep_count();
        let _lock = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        Self::write_to(&self.path, &config)?;
        Ok(())
    }

    pub fn write_to(path: &std::path::Path, config: &AppConfig) -> Result<()> {
        let mut config = config.clone();
        config.clamp_keep_count();
        SqlitePaths::ensure_parent(path);
        let json = serde_json::to_string_pretty(&config)?;
        fs::write(path, json)?;
        Ok(())
    }
}
