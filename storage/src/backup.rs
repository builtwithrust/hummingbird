use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use chrono::Utc;
use hummingbird_core::{AppConfig, BackupFrequency};
use rusqlite::Connection;

use crate::app_config_store::JsonAppConfigStore;
use crate::db::SqliteConnectionFactory;
use crate::paths::SqlitePaths;

pub struct DatabaseBackupService {
    factory: SqliteConnectionFactory,
    config_store: Arc<JsonAppConfigStore>,
}

impl DatabaseBackupService {
    pub fn new(factory: SqliteConnectionFactory, config_store: Arc<JsonAppConfigStore>) -> Self {
        Self {
            factory,
            config_store,
        }
    }

    pub fn resolve_backup_folder(&self, config: Option<&AppConfig>) -> PathBuf {
        let owned;
        let config = match config {
            Some(c) => c,
            None => {
                owned = self.config_store.load();
                &owned
            }
        };

        if let Some(folder) = config
            .backup_folder
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let path = PathBuf::from(folder);
            let _ = fs::create_dir_all(&path);
            path
        } else {
            SqlitePaths::get_default_backup_folder()
        }
    }

    pub fn backup_now(&self) -> Result<PathBuf> {
        let mut config = self.config_store.load();
        let folder = self.resolve_backup_folder(Some(&config));
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
        let dest_path = folder.join(format!("{BACKUP_PREFIX}{stamp}.db"));

        backup_database(self.factory.database_path(), &dest_path)?;

        config.last_backup_utc = Some(Utc::now());
        self.config_store.save(config.clone())?;
        prune_backups(&folder, config.backup_keep_count);

        Ok(dest_path)
    }

    pub fn run_if_due(&self) -> Result<bool> {
        let config = self.config_store.load();
        let due_after = match config.backup_frequency {
            BackupFrequency::Off => return Ok(false),
            BackupFrequency::Daily => Duration::from_secs(24 * 60 * 60),
            BackupFrequency::Weekly => Duration::from_secs(7 * 24 * 60 * 60),
        };

        if let Some(last) = config.last_backup_utc {
            let elapsed = (Utc::now() - last)
                .to_std()
                .unwrap_or(Duration::from_secs(0));
            if elapsed < due_after {
                return Ok(false);
            }
        }

        self.backup_now()?;
        Ok(true)
    }

    pub fn copy_database_to(&self, new_database_path: &Path) -> Result<()> {
        if new_database_path
            .to_string_lossy()
            .trim()
            .is_empty()
        {
            bail!("database path is required");
        }

        SqlitePaths::ensure_parent(new_database_path);

        let current = fs::canonicalize(self.factory.database_path()).ok();
        let target = fs::canonicalize(new_database_path).ok();
        if current.is_some() && current == target {
            return Ok(());
        }

        backup_database(self.factory.database_path(), new_database_path)
    }
}

fn backup_database(source_path: &Path, dest_path: &Path) -> Result<()> {
    SqlitePaths::ensure_parent(dest_path);
    let source = Connection::open(source_path)
        .with_context(|| format!("open source {}", source_path.display()))?;
    let mut dest = Connection::open(dest_path)
        .with_context(|| format!("open dest {}", dest_path.display()))?;
    let backup = rusqlite::backup::Backup::new(&source, &mut dest)?;
    backup
        .run_to_completion(100, Duration::from_millis(10), None)
        .context("sqlite backup")?;
    Ok(())
}

/// Backup file names: `hummingbird_<stamp>.db`.
const BACKUP_PREFIX: &str = "hummingbird_";

fn prune_backups(folder: &Path, keep_count: i32) {
    let keep = keep_count.max(1) as usize;
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };

    let mut files: Vec<_> = entries
        .flatten()
        .filter(|e| {
            // The backup folder is user-chosen; only ever delete files this app named.
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(BACKUP_PREFIX)
                && e.path().extension().and_then(|x| x.to_str()) == Some("db")
                && e.file_type().is_ok_and(|t| t.is_file())
        })
        .collect();

    files.sort_by_key(|e| {
        std::cmp::Reverse(
            e.metadata()
                .and_then(|m| m.created().or_else(|_| m.modified()))
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH),
        )
    });

    for stale in files.into_iter().skip(keep) {
        let _ = fs::remove_file(stale.path());
    }
}
