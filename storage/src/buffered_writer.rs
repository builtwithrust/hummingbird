use std::sync::Arc;
use std::time::Duration;

use chrono::{Duration as ChronoDuration, Utc};
use hummingbird_core::ProbeSample;
use rusqlite::Connection;
use tokio::sync::{mpsc, oneshot};
use tracing::{error, warn};

use crate::app_config_store::JsonAppConfigStore;
use crate::sample_repository::SampleRepository;

const BATCH_SIZE: usize = 500;
const FLUSH_INTERVAL: Duration = Duration::from_secs(1);
/// Soft cap so a slow disk cannot grow RAM without bound.
const QUEUE_CAPACITY: usize = 8_192;

pub struct BufferedSampleWriter {
    tx: mpsc::Sender<WriterMsg>,
}

enum WriterMsg {
    Sample(ProbeSample),
    Flush(oneshot::Sender<()>),
}

impl BufferedSampleWriter {
    pub fn start(
        repository: Arc<SampleRepository>,
        config_store: Arc<JsonAppConfigStore>,
    ) -> Self {
        let (tx, rx) = mpsc::channel(QUEUE_CAPACITY);
        tokio::spawn(process_loop(repository, config_store, rx));
        Self { tx }
    }

    pub fn enqueue(&self, sample: ProbeSample) {
        if let Err(err) = self.tx.try_send(WriterMsg::Sample(sample)) {
            // Drop under backpressure rather than blocking the probe loop.
            warn!(error = %err, "sample queue full; dropping probe sample");
        }
    }

    pub async fn flush(&self) {
        let (ack_tx, ack_rx) = oneshot::channel();
        if self.tx.send(WriterMsg::Flush(ack_tx)).await.is_ok() {
            let _ = ack_rx.await;
        }
    }
}

async fn process_loop(
    repository: Arc<SampleRepository>,
    config_store: Arc<JsonAppConfigStore>,
    mut rx: mpsc::Receiver<WriterMsg>,
) {
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    let mut flush_deadline = tokio::time::Instant::now() + FLUSH_INTERVAL;
    let mut last_prune = tokio::time::Instant::now() - Duration::from_secs(3600);
    // One long-lived connection for this writer task (reopened on error).
    let mut writer_conn: Option<Connection> = None;

    loop {
        tokio::select! {
            biased;
            msg = rx.recv() => {
                match msg {
                    Some(WriterMsg::Sample(sample)) => {
                        batch.push(sample);
                        if batch.len() >= BATCH_SIZE {
                            flush_batch(&repository, &mut writer_conn, &mut batch).await;
                            maybe_prune(
                                &repository,
                                &mut writer_conn,
                                &config_store,
                                &mut last_prune,
                            )
                            .await;
                            flush_deadline = tokio::time::Instant::now() + FLUSH_INTERVAL;
                        }
                    }
                    Some(WriterMsg::Flush(ack)) => {
                        flush_batch(&repository, &mut writer_conn, &mut batch).await;
                        maybe_prune(
                            &repository,
                            &mut writer_conn,
                            &config_store,
                            &mut last_prune,
                        )
                        .await;
                        let _ = ack.send(());
                        flush_deadline = tokio::time::Instant::now() + FLUSH_INTERVAL;
                    }
                    None => {
                        flush_batch(&repository, &mut writer_conn, &mut batch).await;
                        break;
                    }
                }
            }
            _ = tokio::time::sleep_until(flush_deadline) => {
                flush_batch(&repository, &mut writer_conn, &mut batch).await;
                maybe_prune(
                    &repository,
                    &mut writer_conn,
                    &config_store,
                    &mut last_prune,
                )
                .await;
                flush_deadline = tokio::time::Instant::now() + FLUSH_INTERVAL;
            }
        }
    }
}

async fn with_writer_conn<T, F>(
    repository: &Arc<SampleRepository>,
    writer_conn: &mut Option<Connection>,
    work: F,
) -> Result<T, anyhow::Error>
where
    T: Send + 'static,
    F: FnOnce(&mut Connection) -> Result<T, anyhow::Error> + Send + 'static,
{
    let factory = repository.factory().clone();
    let existing = writer_conn.take();
    let outcome = tokio::task::spawn_blocking(move || {
        let mut conn = match existing {
            Some(c) => c,
            None => factory.open()?,
        };
        match work(&mut conn) {
            Ok(value) => Ok((conn, value)),
            Err(err) => {
                // Drop the connection so the next pass opens fresh.
                drop(conn);
                Err(err)
            }
        }
    })
    .await
    .map_err(|e| anyhow::anyhow!("writer join: {e}"))?;

    match outcome {
        Ok((conn, value)) => {
            *writer_conn = Some(conn);
            Ok(value)
        }
        Err(err) => {
            *writer_conn = None;
            Err(err)
        }
    }
}

async fn flush_batch(
    repository: &Arc<SampleRepository>,
    writer_conn: &mut Option<Connection>,
    batch: &mut Vec<ProbeSample>,
) {
    if batch.is_empty() {
        return;
    }
    let to_write = std::mem::take(batch);
    match with_writer_conn(repository, writer_conn, move |conn| {
        SampleRepository::insert_many_on(conn, &to_write)
    })
    .await
    {
        Ok(()) => {}
        Err(err) => error!(error = %err, "Failed to persist probe samples"),
    }
}

async fn maybe_prune(
    repository: &Arc<SampleRepository>,
    writer_conn: &mut Option<Connection>,
    config_store: &Arc<JsonAppConfigStore>,
    last_prune: &mut tokio::time::Instant,
) {
    // At most once per hour.
    if last_prune.elapsed() < Duration::from_secs(3600) {
        return;
    }
    let retention_days = config_store.load().monitoring.retention_days;
    let Some(days) = retention_days.filter(|d| *d > 0) else {
        return;
    };
    *last_prune = tokio::time::Instant::now();
    let cutoff = Utc::now() - ChronoDuration::days(days as i64);
    match with_writer_conn(repository, writer_conn, move |conn| {
        SampleRepository::prune_older_than_on(conn, cutoff)
    })
    .await
    {
        Ok(_) => {}
        Err(err) => error!(error = %err, "Failed to prune probe history"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HostRepository, SchemaInitializer, SqliteConnectionFactory};

    /// The updater closes the tool right after this: nothing may still be in memory.
    #[tokio::test]
    async fn flush_stores_what_is_queued() {
        let dir = std::env::temp_dir().join(format!("hummingbird-test-flush-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let factory = SqliteConnectionFactory::new(dir.join("test.db"));
        SchemaInitializer::new(factory.clone()).initialize().unwrap();
        let host = HostRepository::new(factory.clone())
            .add(hummingbird_core::MonitorHost { address: "192.0.2.1".into(), ..Default::default() })
            .unwrap();
        let samples = Arc::new(SampleRepository::new(factory.clone()));
        let config = Arc::new(JsonAppConfigStore::new(Some(dir.join("test.json"))));
        let writer = BufferedSampleWriter::start(samples, config);

        writer.enqueue(ProbeSample::offline(host.id));
        writer.flush().await;

        let stored: i64 = factory.open().unwrap().query_row("SELECT COUNT(*) FROM probe_samples", [], |r| r.get(0)).unwrap();
        assert_eq!(stored, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
