use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use hummingbird_core::MonitorHost;
use rusqlite::{params, OptionalExtension};

use crate::db::SqliteConnectionFactory;

pub struct HostRepository {
    factory: SqliteConnectionFactory,
}

impl HostRepository {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn get_all(&self) -> Result<Vec<MonitorHost>> {
        let conn = self.factory.open()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, display_name, address, enabled, interval_ms, timeout_ms, tag, created_utc
            FROM hosts
            ORDER BY id;
            "#,
        )?;

        let rows = stmt.query_map([], read_host)?;
        let mut list = Vec::new();
        for row in rows {
            list.push(row?);
        }
        Ok(list)
    }

    pub fn get(&self, id: i64) -> Result<Option<MonitorHost>> {
        let conn = self.factory.open()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, display_name, address, enabled, interval_ms, timeout_ms, tag, created_utc
            FROM hosts WHERE id = ?1;
            "#,
        )?;
        let host = stmt.query_row(params![id], read_host).optional()?;
        Ok(host)
    }

    /// Case-insensitive address match. When `exclude_id` is set, that host is ignored (for updates).
    pub fn find_by_address(
        &self,
        address: &str,
        exclude_id: Option<i64>,
    ) -> Result<Option<MonitorHost>> {
        let address = address.trim();
        if address.is_empty() {
            return Ok(None);
        }
        let conn = self.factory.open()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, display_name, address, enabled, interval_ms, timeout_ms, tag, created_utc
            FROM hosts
            WHERE lower(address) = lower(?1)
              AND (?2 IS NULL OR id != ?2)
            LIMIT 1;
            "#,
        )?;
        let host = stmt
            .query_row(params![address, exclude_id], read_host)
            .optional()?;
        Ok(host)
    }

    pub fn add(&self, mut host: MonitorHost) -> Result<MonitorHost> {
        let conn = self.factory.open()?;
        conn.execute(
            r#"
            INSERT INTO hosts(display_name, address, enabled, interval_ms, timeout_ms, tag, created_utc)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7);
            "#,
            params![
                host.display_name,
                host.address,
                host.enabled as i32,
                host.interval_ms,
                host.timeout_ms,
                host.tag,
                host.created_utc.to_rfc3339(),
            ],
        )?;
        host.id = conn.last_insert_rowid();
        Ok(host)
    }

    pub fn update(&self, host: &MonitorHost) -> Result<()> {
        let conn = self.factory.open()?;
        conn.execute(
            r#"
            UPDATE hosts
            SET display_name = ?1,
                address = ?2,
                enabled = ?3,
                interval_ms = ?4,
                timeout_ms = ?5,
                tag = ?6
            WHERE id = ?7;
            "#,
            params![
                host.display_name,
                host.address,
                host.enabled as i32,
                host.interval_ms,
                host.timeout_ms,
                host.tag,
                host.id,
            ],
        )?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        let mut conn = self.factory.open()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM probe_samples WHERE host_id = ?1;", params![id])?;
        tx.execute("DELETE FROM hosts WHERE id = ?1;", params![id])?;
        tx.commit()?;
        Ok(())
    }
}

fn read_host(row: &rusqlite::Row<'_>) -> rusqlite::Result<MonitorHost> {
    let created: String = row.get(7)?;
    let created_utc = DateTime::parse_from_rfc3339(&created)
        .or_else(|_| DateTime::parse_from_str(&created, "%+"))
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(
                7,
                rusqlite::types::Type::Text,
                Box::new(e),
            )
        })?;

    Ok(MonitorHost {
        id: row.get(0)?,
        display_name: row.get(1)?,
        address: row.get(2)?,
        enabled: row.get::<_, i64>(3)? != 0,
        interval_ms: row.get(4)?,
        timeout_ms: row.get(5)?,
        tag: row.get(6)?,
        created_utc,
    })
}

pub fn parse_datetime(text: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .map(|dt| dt.with_timezone(&Utc))
        .with_context(|| format!("parse datetime {text}"))
}
