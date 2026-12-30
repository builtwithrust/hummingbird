use std::fs;
use std::path::{Path, PathBuf};

pub struct SqlitePaths;

impl SqlitePaths {
    pub const DISPLAY_NAME: &'static str = "Hummingbird";

    const CONFIG_FILE_NAME: &'static str = "hummingbird.json";
    const DATABASE_FILE_NAME: &'static str = "hummingbird.db";

    /// Directory containing the running executable.
    pub fn get_exe_directory() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn get_app_root() -> PathBuf {
        let root = Self::get_exe_directory();
        let _ = fs::create_dir_all(&root);
        root
    }

    pub fn get_app_config_path() -> PathBuf {
        Self::get_app_root().join(Self::CONFIG_FILE_NAME)
    }

    pub fn get_default_database_path() -> PathBuf {
        Self::get_app_root().join(Self::DATABASE_FILE_NAME)
    }

    pub fn get_default_backup_folder() -> PathBuf {
        let folder = Self::get_app_root().join("backups");
        let _ = fs::create_dir_all(&folder);
        folder
    }

    pub fn ensure_parent(path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
    }
}
