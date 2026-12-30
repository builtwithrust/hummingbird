use anyhow::Result;
use chrono::{DateTime, Utc};
use hummingbird_core::{HostLiveStatsSnapshot, HostStatus, ProbeSample};
use rusqlite::{params, Connection};

use crate::db::SqliteConnectionFactory;
use crate::host_repository::parse_datetime;

pub struct SampleRepository {
    factory: SqliteConnectionFactory,
}

impl SampleRepository {
    pub fn new(factory: SqliteConnectionFactory) -> Self {
        Self { factory }
    }

    pub fn factory(&self) -> &SqliteConnectionFactory {
        &self.factory
    }

    pub fn insert_many(&self, samples: &[ProbeSample]) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }
        let mut conn = self.factory.open()?;
        Self::insert_many_on(&mut conn, samples)
    }

    pub fn insert_many_on(conn: &mut Connection, samples: &[ProbeSample]) -> Result<()> {
        if samples.is_empty() {
            return Ok(());
        }

        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO probe_samples(host_id, timestamp_utc, success, round_trip_ms, status)
                VALUES (?1, ?2, ?3, ?4, ?5);
                "#,
            )?;
            for s in samples {
                stmt.execute(params![
                    s.host_id,
                    s.timestamp_utc.to_rfc3339(),
                    s.success as i32,
                    s.round_trip_ms,
                    s.status as i32,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_range(
        &self,
        host_id: i64,
        from_utc: DateTime<Utc>,
        to_utc: DateTime<Utc>,
        max_points: usize,
    ) -> Result<Vec<ProbeSample>> {
        let conn = self.factory.open()?;
        let from_text = from_utc.to_rfc3339();
        let to_text = to_utc.to_rfc3339();

        if max_points > 0 {
            let span_seconds = (to_utc - from_utc).num_milliseconds().max(1000) as f64 / 1000.0;
            let bucket_seconds = (span_seconds / max_points as f64).max(1.0);
            let mut stmt = conn.prepare(
                r#"
                SELECT
                    MIN(id) AS id,
                    host_id,
                    MAX(timestamp_utc) AS timestamp_utc,
                    MIN(success) AS success,
                    MAX(CASE WHEN success = 1 THEN round_trip_ms END) AS round_trip_ms,
                    MAX(status) AS status
                FROM probe_samples
                WHERE host_id = ?1
                  AND timestamp_utc >= ?2
                  AND timestamp_utc <= ?3
                GROUP BY CAST((julianday(timestamp_utc) - julianday(?2)) * 86400.0 / ?4 AS INTEGER)
                ORDER BY timestamp_utc;
                "#,
            )?;
            let rows = stmt.query_map(
                params![host_id, from_text, to_text, bucket_seconds],
                read_sample,
            )?;
            collect_samples(rows, max_points + 8)
        } else {
            let mut stmt = conn.prepare(
                r#"
                SELECT id, host_id, timestamp_utc, success, round_trip_ms, status
                FROM probe_samples
                WHERE host_id = ?1
                  AND timestamp_utc >= ?2
                  AND timestamp_utc <= ?3
                ORDER BY timestamp_utc;
                "#,
            )?;
            let rows = stmt.query_map(params![host_id, from_text, to_text], read_sample)?;
            collect_samples(rows, 256)
        }
    }

    /// Cheap window aggregates for dashboard tiles that do not need chart points.
    pub fn get_window_stats(
        &self,
        host_id: i64,
        from_utc: DateTime<Utc>,
        to_utc: DateTime<Utc>,
    ) -> Result<Option<HostLiveStatsSnapshot>> {
        let conn = self.factory.open()?;
        let from_text = from_utc.to_rfc3339();
        let to_text = to_utc.to_rfc3339();

        let mut stmt = conn.prepare(
            r#"
            SELECT
                COUNT(*) AS sent,
                COALESCE(SUM(CASE WHEN success = 1 AND round_trip_ms IS NOT NULL THEN 1 ELSE 0 END), 0) AS received,
                MIN(CASE WHEN success = 1 THEN round_trip_ms END) AS min_ms,
                MAX(CASE WHEN success = 1 THEN round_trip_ms END) AS max_ms,
                AVG(CASE WHEN success = 1 THEN round_trip_ms END) AS avg_ms
            FROM probe_samples
            WHERE host_id = ?1
              AND timestamp_utc >= ?2
              AND timestamp_utc <= ?3;
            "#,
        )?;
        let (sent, received, min_ms, max_ms, avg_ms): (i64, i64, Option<f64>, Option<f64>, Option<f64>) =
            stmt.query_row(params![host_id, from_text, to_text], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })?;

        if sent == 0 {
            return Ok(None);
        }

        let mut last_stmt = conn.prepare(
            r#"
            SELECT success, round_trip_ms, status, timestamp_utc
            FROM probe_samples
            WHERE host_id = ?1
              AND timestamp_utc >= ?2
              AND timestamp_utc <= ?3
            ORDER BY timestamp_utc DESC
            LIMIT 1;
            "#,
        )?;
        let (success, last_rtt, status_i, ts_text): (i64, Option<f64>, i32, String) =
            last_stmt.query_row(params![host_id, from_text, to_text], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?;
        let last_probe_utc = parse_datetime(&ts_text).ok();
        let last_ms = if success != 0 { last_rtt } else { None };
        let loss_percent = (sent - received) as f64 * 100.0 / sent as f64;

        Ok(Some(HostLiveStatsSnapshot {
            host_id,
            last_ms,
            min_ms,
            max_ms,
            avg_ms,
            loss_percent,
            sent: sent as u64,
            received: received as u64,
            status: HostStatus::from_i32(status_i),
            last_probe_utc,
        }))
    }

    pub fn prune_older_than(&self, cutoff_utc: DateTime<Utc>) -> Result<u64> {
        let mut conn = self.factory.open()?;
        Self::prune_older_than_on(&mut conn, cutoff_utc)
    }

    pub fn prune_older_than_on(
        conn: &mut Connection,
        cutoff_utc: DateTime<Utc>,
    ) -> Result<u64> {
        let deleted = conn.execute(
            "DELETE FROM probe_samples WHERE timestamp_utc < ?1;",
            params![cutoff_utc.to_rfc3339()],
        )? as u64;
        if deleted > 0 {
            Self::reclaim_space(conn, deleted)?;
        }
        Ok(deleted)
    }

    /// Free pages after large deletes. Prefers incremental vacuum when enabled.
    pub fn reclaim_space(conn: &Connection, deleted_rows: u64) -> Result<()> {
        let mode: i64 = conn.query_row("PRAGMA auto_vacuum", [], |row| row.get(0))?;
        if mode == 2 {
            // INCREMENTAL — free up to 512 pages per prune pass.
            conn.execute_batch("PRAGMA incremental_vacuum(512);")?;
        } else if deleted_rows >= 1_000 {
            // Legacy NONE databases: full VACUUM is rare (hourly prune at most).
            conn.execute_batch("VACUUM;")?;
        }
        Ok(())
    }
}

fn read_sample(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProbeSample> {
    let ts: String = row.get(2)?;
    let timestamp_utc = parse_datetime(&ts).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, e.into())
    })?;
    let success = row.get::<_, i64>(3)? != 0;
    let rtt: Option<f64> = row.get(4)?;
    Ok(ProbeSample {
        id: row.get(0)?,
        host_id: row.get(1)?,
        timestamp_utc,
        success,
        round_trip_ms: if success { rtt } else { None },
        status: HostStatus::from_i32(row.get(5)?),
    })
}

fn collect_samples(
    rows: rusqlite::MappedRows<'_, impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<ProbeSample>>,
    capacity: usize,
) -> Result<Vec<ProbeSample>> {
    let mut list = Vec::with_capacity(capacity);
    for row in rows {
        list.push(row?);
    }
    Ok(list)
}
