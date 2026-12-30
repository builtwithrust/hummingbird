use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};

use crate::paths::SqlitePaths;

#[derive(Clone)]
pub struct SqliteConnectionFactory {
    database_path: PathBuf,
}

impl SqliteConnectionFactory {
    pub fn new(database_path: impl Into<PathBuf>) -> Self {
        let database_path = database_path.into();
        SqlitePaths::ensure_parent(&database_path);
        Self { database_path }
    }

    pub fn database_path(&self) -> &Path {
        &self.database_path
    }

    pub fn open(&self) -> Result<Connection> {
        let conn = Connection::open_with_flags(
            &self.database_path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_FULL_MUTEX,
        )
        .with_context(|| format!("open database {}", self.database_path.display()))?;
        // Avoid indefinite waits if a writer (sample flush) holds the DB briefly.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(conn)
    }
}
