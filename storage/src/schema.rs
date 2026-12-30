use anyhow::Result;

use crate::db::SqliteConnectionFactory;

pub struct SchemaInitializer {
    factory: SqliteConnectionFactory,
}

impl SchemaInitializer {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn initialize(&self) -> Result<()> {
        let conn = self.factory.open()?;
        // Settings live in hummingbird.json. SQLite is hosts + probe history only.
        conn.execute_batch(
            r#"
            -- Must run before first table create on a new file; ignored until VACUUM on legacy DBs.
            PRAGMA auto_vacuum=INCREMENTAL;
            PRAGMA journal_mode=WAL;
            PRAGMA synchronous=NORMAL;
            PRAGMA foreign_keys=ON;

            CREATE TABLE IF NOT EXISTS hosts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                display_name TEXT NOT NULL,
                address TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                interval_ms INTEGER NOT NULL DEFAULT 1000,
                timeout_ms INTEGER NOT NULL DEFAULT 1000,
                tag TEXT NULL,
                created_utc TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS probe_samples (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                host_id INTEGER NOT NULL,
                timestamp_utc TEXT NOT NULL,
                success INTEGER NOT NULL,
                round_trip_ms REAL NULL,
                status INTEGER NOT NULL,
                FOREIGN KEY(host_id) REFERENCES hosts(id) ON DELETE CASCADE
            );

            CREATE INDEX IF NOT EXISTS ix_probe_samples_host_time
            ON probe_samples(host_id, timestamp_utc);
            "#,
        )?;

        Ok(())
    }
}
