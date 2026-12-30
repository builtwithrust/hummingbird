use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Result};
use chrono::Utc;
use parking_lot::RwLock;
use hummingbird_core::services::HostLiveStatsSnapshot;
use hummingbird_core::{
    AppSettings, HostLiveStats, MonitorHost, ProbeSample, StatusClassifier, ThresholdSettings,
};
use hummingbird_storage::{BufferedSampleWriter, HostRepository, JsonAppConfigStore};
use tokio::sync::{Notify, Semaphore};
use tracing::warn;

use crate::ping::ping_host;

pub struct IcmpMonitorEngine {
    hosts_repo: Arc<HostRepository>,
    config_store: Arc<JsonAppConfigStore>,
    sample_writer: Arc<BufferedSampleWriter>,
    host_map: RwLock<HashMap<i64, MonitorHost>>,
    stats: RwLock<HashMap<i64, Arc<HostLiveStats>>>,
    next_due: RwLock<HashMap<i64, chrono::DateTime<Utc>>>,
    in_flight: RwLock<HashSet<i64>>,
    thresholds: RwLock<ThresholdSettings>,
    settings: RwLock<AppSettings>,
    /// `None` = probe all enabled hosts. `Some(ids)` = only those host ids.
    probe_scope: RwLock<Option<HashSet<i64>>>,
    concurrency: RwLock<Arc<Semaphore>>,
    running: AtomicBool,
    stop: Notify,
    changed: Notify,
}

impl IcmpMonitorEngine {
    pub fn new(
        hosts_repo: Arc<HostRepository>,
        config_store: Arc<JsonAppConfigStore>,
        sample_writer: Arc<BufferedSampleWriter>,
    ) -> Arc<Self> {
        Arc::new(Self {
            hosts_repo,
            config_store,
            sample_writer,
            host_map: RwLock::new(HashMap::new()),
            stats: RwLock::new(HashMap::new()),
            next_due: RwLock::new(HashMap::new()),
            in_flight: RwLock::new(HashSet::new()),
            thresholds: RwLock::new(ThresholdSettings::default()),
            settings: RwLock::new(AppSettings::default()),
            probe_scope: RwLock::new(None),
            concurrency: RwLock::new(Arc::new(Semaphore::new(256))),
            running: AtomicBool::new(false),
            stop: Notify::new(),
            changed: Notify::new(),
        })
    }

    pub fn changed_notify(&self) -> &Notify {
        &self.changed
    }

    pub fn hosts_snapshot(&self) -> Vec<MonitorHost> {
        let mut hosts: Vec<_> = self.host_map.read().values().cloned().collect();
        hosts.sort_by_key(|h| h.id);
        hosts
    }

    pub fn stats_snapshot(&self) -> HashMap<i64, HostLiveStatsSnapshot> {
        self.stats
            .read()
            .iter()
            .map(|(id, s)| (*id, s.snapshot()))
            .collect()
    }

    pub fn live_stats(&self, host_id: i64) -> Option<Arc<HostLiveStats>> {
        self.stats.read().get(&host_id).cloned()
    }

    pub fn thresholds(&self) -> ThresholdSettings {
        self.thresholds.read().clone()
    }

    pub fn settings(&self) -> AppSettings {
        self.settings.read().clone()
    }

    pub async fn start(self: &Arc<Self>) -> Result<()> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Ok(());
        }

        let settings = self.config_store.load().monitoring;
        *self.settings.write() = settings.clone();
        *self.thresholds.write() = settings.thresholds.clone();
        let permits = settings.max_concurrent_probes.max(8) as usize;
        *self.concurrency.write() = Arc::new(Semaphore::new(permits));

        self.reload_hosts()?;

        let engine = Arc::clone(self);
        tokio::spawn(async move {
            engine.run_loop().await;
        });
        Ok(())
    }

    pub async fn stop(&self) {
        if !self.running.swap(false, Ordering::SeqCst) {
            return;
        }
        self.stop.notify_waiters();
        self.sample_writer.flush().await;
    }

    pub fn reload_hosts(&self) -> Result<()> {
        let hosts = self.hosts_repo.get_all()?;
        let ids: HashSet<i64> = hosts.iter().map(|h| h.id).collect();
        let now = Utc::now();

        {
            let mut map = self.host_map.write();
            let mut stats = self.stats.write();
            let mut next = self.next_due.write();

            map.retain(|id, _| ids.contains(id));
            stats.retain(|id, _| ids.contains(id));
            next.retain(|id, _| ids.contains(id));

            for host in hosts {
                map.insert(host.id, host.clone());
                stats
                    .entry(host.id)
                    .or_insert_with(|| Arc::new(HostLiveStats::new(host.id)));
                next.entry(host.id).or_insert(now);
            }
        }

        self.raise_changed();
        Ok(())
    }

    /// Apply monitoring settings in memory. Persistence belongs in `hummingbird.json` via `JsonAppConfigStore`.
    pub fn apply_monitoring_settings(&self, settings: AppSettings) {
        *self.thresholds.write() = settings.thresholds.clone();
        let permits = settings.max_concurrent_probes.max(8) as usize;
        *self.concurrency.write() = Arc::new(Semaphore::new(permits));
        *self.settings.write() = settings;
        // Do not raise_changed here — callers may sync probe scope next; UI refresh is separate.
    }

    /// Restrict which enabled hosts are probed. `None` = all enabled hosts.
    pub fn set_probe_scope(&self, ids: Option<HashSet<i64>>) {
        let mut scope = self.probe_scope.write();
        if *scope == ids {
            return;
        }
        *scope = ids;
    }

    pub fn add_host(
        &self,
        address: &str,
        display_name: Option<&str>,
        group: Option<&str>,
    ) -> Result<MonitorHost> {
        let address = address.trim();
        if address.is_empty() {
            bail!("Address is required.");
        }
        if let Some(existing) = self.hosts_repo.find_by_address(address, None)? {
            bail!(
                "Host “{}” is already monitored ({}).",
                existing.display_name,
                existing.address
            );
        }

        let settings = self.settings.read().clone();
        let host = MonitorHost {
            id: 0,
            address: address.to_string(),
            display_name: display_name
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(address)
                .to_string(),
            enabled: true,
            interval_ms: settings.default_interval_ms,
            timeout_ms: settings.default_timeout_ms,
            tag: group
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            created_utc: Utc::now(),
        };

        let host = self.hosts_repo.add(host)?;
        self.host_map.write().insert(host.id, host.clone());
        self.stats
            .write()
            .insert(host.id, Arc::new(HostLiveStats::new(host.id)));
        self.next_due.write().insert(host.id, Utc::now());
        self.raise_changed();
        Ok(host)
    }

    pub fn update_host(&self, mut host: MonitorHost) -> Result<()> {
        host.address = host.address.trim().to_string();
        if host.address.is_empty() {
            bail!("Address is required.");
        }
        if let Some(existing) = self.hosts_repo.find_by_address(&host.address, Some(host.id))? {
            bail!(
                "Host “{}” is already monitored ({}).",
                existing.display_name,
                existing.address
            );
        }
        host.display_name = if host.display_name.trim().is_empty() {
            host.address.clone()
        } else {
            host.display_name.trim().to_string()
        };
        host.tag = host
            .tag
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        host.interval_ms = host.interval_ms.max(100);
        host.timeout_ms = host.timeout_ms.max(100);

        let previous_address = self
            .host_map
            .read()
            .get(&host.id)
            .map(|h| h.address.clone());
        if let Some(prev) = previous_address.as_deref() {
            if prev != host.address {
                crate::ping::invalidate_dns_cache(prev);
            }
        }
        crate::ping::invalidate_dns_cache(&host.address);
        self.hosts_repo.update(&host)?;
        let enabled = host.enabled;
        let id = host.id;
        self.host_map.write().insert(id, host);
        if enabled {
            self.next_due.write().insert(id, Utc::now());
        }
        self.raise_changed();
        Ok(())
    }

    pub fn remove_host(&self, host_id: i64) -> Result<()> {
        let address = self
            .host_map
            .read()
            .get(&host_id)
            .map(|h| h.address.clone());
        self.hosts_repo.delete(host_id)?;
        self.host_map.write().remove(&host_id);
        self.stats.write().remove(&host_id);
        self.next_due.write().remove(&host_id);
        // Leave in_flight to InFlightGuard — clearing here can race a reused host id.
        if let Some(addr) = address {
            crate::ping::invalidate_dns_cache(&addr);
        }
        self.raise_changed();
        Ok(())
    }

    pub fn set_host_enabled(&self, host_id: i64, enabled: bool) -> Result<()> {
        let Some(mut host) = self.host_map.read().get(&host_id).cloned() else {
            return Ok(());
        };
        host.enabled = enabled;
        self.hosts_repo.update(&host)?;
        self.host_map.write().insert(host_id, host);
        if enabled {
            self.next_due.write().insert(host_id, Utc::now());
        }
        self.raise_changed();
        Ok(())
    }

    async fn run_loop(self: Arc<Self>) {
        loop {
            if !self.running.load(Ordering::SeqCst) {
                break;
            }

            let now = Utc::now();
            let (due, sleep_for) = {
                let map = self.host_map.read();
                let next = self.next_due.read();
                let in_flight = self.in_flight.read();
                let scope = self.probe_scope.read();

                let mut due = Vec::new();
                let mut earliest: Option<chrono::DateTime<Utc>> = None;
                for host in map.values() {
                    if !host.enabled {
                        continue;
                    }
                    if let Some(ids) = scope.as_ref() {
                        if !ids.contains(&host.id) {
                            continue;
                        }
                    }
                    if in_flight.contains(&host.id) {
                        continue;
                    }
                    let Some(due_at) = next.get(&host.id).copied() else {
                        continue;
                    };
                    if due_at <= now {
                        due.push(host.clone());
                    } else {
                        earliest = Some(match earliest {
                            Some(e) => e.min(due_at),
                            None => due_at,
                        });
                    }
                }
                let sleep_for = if due.is_empty() {
                    earliest
                        .map(|t| {
                            let ms = (t - now).num_milliseconds().max(10) as u64;
                            Duration::from_millis(ms.min(1_000))
                        })
                        .unwrap_or(Duration::from_millis(250))
                } else {
                    // Re-check soon while work is in flight.
                    Duration::from_millis(25)
                };
                (due, sleep_for)
            };

            for host in due {
                if !self.in_flight.write().insert(host.id) {
                    continue;
                }
                let engine = Arc::clone(&self);
                tokio::spawn(async move {
                    engine.probe_one(host).await;
                });
            }

            tokio::select! {
                _ = self.stop.notified() => break,
                _ = tokio::time::sleep(sleep_for) => {}
            }
        }
    }

    async fn probe_one(self: Arc<Self>, host: MonitorHost) {
        // Always clear in-flight, even if this task is cancelled / returns early.
        let _in_flight = InFlightGuard {
            engine: Arc::clone(&self),
            host_id: host.id,
        };

        let sem = self.concurrency.read().clone();
        let permit = match sem.acquire().await {
            Ok(p) => p,
            Err(_) => return,
        };

        let sample = match self.ping_async(&host).await {
            Ok(sample) => sample,
            Err(err) => {
                warn!(address = %host.address, error = %err, "Probe failed");
                ProbeSample::offline(host.id)
            }
        };

        // Host may have been deleted while the ICMP wait was in flight.
        if !self.host_map.read().contains_key(&host.id) {
            return;
        }

        if let Some(stats) = self.stats.read().get(&host.id).cloned() {
            stats.apply(&sample);
        }
        if self.settings.read().persist_probe_history {
            self.sample_writer.enqueue(sample);
        }

        let delay_ms = host.interval_ms.max(200) as i64;
        self.next_due.write().insert(
            host.id,
            Utc::now() + chrono::Duration::milliseconds(delay_ms),
        );
        self.raise_changed();
        drop(permit);
    }

    async fn ping_async(&self, host: &MonitorHost) -> Result<ProbeSample> {
        let timeout = Duration::from_millis(host.timeout_ms.max(100) as u64);
        let linked_timeout = timeout + Duration::from_millis(200);

        let result = tokio::time::timeout(linked_timeout, ping_host(&host.address, timeout)).await;

        let (success, rtt) = match result {
            Ok(Ok(r)) => (r.success, r.round_trip_ms),
            Ok(Err(_)) | Err(_) => (false, None),
        };

        let thresholds = self.thresholds.read().clone();
        Ok(ProbeSample {
            id: 0,
            host_id: host.id,
            timestamp_utc: Utc::now(),
            success,
            round_trip_ms: rtt,
            status: StatusClassifier::classify(success, rtt, &thresholds),
        })
    }

    fn raise_changed(&self) {
        // notify_one stores a permit if the UI bridge is between awaits, so dirty
        // signals are not lost (notify_waiters only wakes current waiters).
        self.changed.notify_one();
    }
}

/// Ensures `in_flight` cannot retain a host id if a probe task exits early.
struct InFlightGuard {
    engine: Arc<IcmpMonitorEngine>,
    host_id: i64,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.engine.in_flight.write().remove(&self.host_id);
    }
}
