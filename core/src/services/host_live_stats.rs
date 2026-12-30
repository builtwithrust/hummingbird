use std::collections::VecDeque;

use chrono::{DateTime, Utc};
use parking_lot::Mutex;

use crate::models::{HostStatus, ProbeSample};

/// ~1h at 1 Hz. Longer chart ranges should hydrate from SQLite (`get_range`).
const MAX_RECENT: usize = 3_600;

#[derive(Debug)]
pub struct HostLiveStats {
    host_id: i64,
    inner: Mutex<Inner>,
}

#[derive(Debug)]
struct Inner {
    last_ms: Option<f64>,
    min_ms: Option<f64>,
    max_ms: Option<f64>,
    avg_ms: Option<f64>,
    loss_percent: f64,
    sent: u64,
    received: u64,
    status: HostStatus,
    last_probe_utc: Option<DateTime<Utc>>,
    /// Ring-style buffer: O(1) push / eviction (no mid-vec drain).
    recent: VecDeque<ProbeSample>,
}

#[derive(Debug, Clone)]
pub struct HostLiveStatsSnapshot {
    pub host_id: i64,
    pub last_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub loss_percent: f64,
    pub sent: u64,
    pub received: u64,
    pub status: HostStatus,
    pub last_probe_utc: Option<DateTime<Utc>>,
}

impl HostLiveStats {
    pub fn new(host_id: i64) -> Self {
        Self {
            host_id,
            inner: Mutex::new(Inner {
                last_ms: None,
                min_ms: None,
                max_ms: None,
                avg_ms: None,
                loss_percent: 0.0,
                sent: 0,
                received: 0,
                status: HostStatus::Unknown,
                last_probe_utc: None,
                recent: VecDeque::with_capacity(MAX_RECENT),
            }),
        }
    }

    pub fn host_id(&self) -> i64 {
        self.host_id
    }

    pub fn apply(&self, sample: &ProbeSample) {
        let mut g = self.inner.lock();
        g.sent += 1;
        if sample.success {
            if let Some(ms) = sample.round_trip_ms {
                g.received += 1;
                g.last_ms = Some(ms);
                g.min_ms = Some(g.min_ms.map_or(ms, |m| m.min(ms)));
                g.max_ms = Some(g.max_ms.map_or(ms, |m| m.max(ms)));
                let prev_avg = g.avg_ms.unwrap_or(ms);
                g.avg_ms = Some((prev_avg * (g.received - 1) as f64 + ms) / g.received as f64);
            } else {
                g.last_ms = None;
            }
        } else {
            g.last_ms = None;
        }

        g.status = sample.status;
        g.last_probe_utc = Some(sample.timestamp_utc);

        g.loss_percent = if g.sent == 0 {
            0.0
        } else {
            (g.sent - g.received) as f64 * 100.0 / g.sent as f64
        };

        if g.recent.len() == MAX_RECENT {
            g.recent.pop_front();
        }
        g.recent.push_back(sample.clone());
    }

    /// Lifetime counters (process start → now). Prefer `window_snapshot` for UI ranges.
    pub fn snapshot(&self) -> HostLiveStatsSnapshot {
        let g = self.inner.lock();
        HostLiveStatsSnapshot {
            host_id: self.host_id,
            last_ms: g.last_ms,
            min_ms: g.min_ms,
            max_ms: g.max_ms,
            avg_ms: g.avg_ms,
            loss_percent: g.loss_percent,
            sent: g.sent,
            received: g.received,
            status: g.status,
            last_probe_utc: g.last_probe_utc,
        }
    }

    /// Stats computed only from in-memory samples at/after `from_utc`.
    pub fn window_snapshot(&self, from_utc: DateTime<Utc>) -> HostLiveStatsSnapshot {
        let mut g = self.inner.lock();
        let status = g.status;
        let last_probe = g.last_probe_utc;
        let slice = g.recent_slice();
        let start = slice.partition_point(|s| s.timestamp_utc < from_utc);
        Self::snapshot_from_samples(self.host_id, &slice[start..], status, last_probe)
    }

    pub fn snapshot_from_samples(
        host_id: i64,
        samples: &[ProbeSample],
        fallback_status: HostStatus,
        fallback_last_probe: Option<DateTime<Utc>>,
    ) -> HostLiveStatsSnapshot {
        let mut sent = 0u64;
        let mut received = 0u64;
        let mut sum = 0.0;
        let mut min_ms = None;
        let mut max_ms = None;
        let mut last_ms = None;
        let mut status = fallback_status;
        let mut last_probe_utc = fallback_last_probe;

        for s in samples {
            sent += 1;
            status = s.status;
            last_probe_utc = Some(s.timestamp_utc);
            if s.success {
                if let Some(ms) = s.round_trip_ms {
                    received += 1;
                    sum += ms;
                    last_ms = Some(ms);
                    min_ms = Some(min_ms.map_or(ms, |m: f64| m.min(ms)));
                    max_ms = Some(max_ms.map_or(ms, |m: f64| m.max(ms)));
                } else {
                    last_ms = None;
                }
            } else {
                last_ms = None;
            }
        }

        let avg_ms = if received > 0 {
            Some(sum / received as f64)
        } else {
            None
        };
        let loss_percent = if sent == 0 {
            0.0
        } else {
            (sent - received) as f64 * 100.0 / sent as f64
        };

        HostLiveStatsSnapshot {
            host_id,
            last_ms,
            min_ms,
            max_ms,
            avg_ms,
            loss_percent,
            sent,
            received,
            status,
            last_probe_utc,
        }
    }

    pub fn get_recent(&self, from_utc: DateTime<Utc>) -> Vec<ProbeSample> {
        self.get_recent_downsampled(from_utc, usize::MAX)
    }

    /// Samples at/after `from_utc`, optionally downsampled under the lock.
    ///
    /// Uses absolute time buckets (not index stride) so the same second keeps the
    /// same representative as the live window slides — avoids morphing peaks.
    pub fn get_recent_downsampled(
        &self,
        from_utc: DateTime<Utc>,
        max_points: usize,
    ) -> Vec<ProbeSample> {
        let mut g = self.inner.lock();
        let slice = g.recent_slice();
        let start = slice.partition_point(|s| s.timestamp_utc < from_utc);
        let slice = &slice[start..];
        if slice.is_empty() {
            return Vec::new();
        }
        if max_points == 0 || slice.len() <= max_points {
            return slice.to_vec();
        }

        let end = slice[slice.len() - 1].timestamp_utc;
        let span_secs = (end - from_utc).num_milliseconds().max(1_000) as f64 / 1000.0;
        let bucket_secs = (span_secs / max_points as f64).max(1.0);
        let bucket_ms = (bucket_secs * 1000.0).round().max(1.0) as i64;

        let mut out = Vec::with_capacity(max_points.min(slice.len()));
        let mut cur_bucket: Option<i64> = None;
        let mut best: Option<&ProbeSample> = None;

        for s in slice {
            let ms = s.timestamp_utc.timestamp_millis();
            let b = ms.div_euclid(bucket_ms);
            if cur_bucket != Some(b) {
                if let Some(prev) = best {
                    out.push(prev.clone());
                }
                cur_bucket = Some(b);
                best = Some(s);
            } else {
                // Prefer newest (and prefer failures) within a bucket so outages stay visible.
                best = Some(pick_bucket_sample(best.unwrap_or(s), s));
            }
        }
        if let Some(prev) = best {
            out.push(prev.clone());
        }

        let last = &slice[slice.len() - 1];
        if out
            .last()
            .map(|s| s.timestamp_utc != last.timestamp_utc)
            .unwrap_or(true)
        {
            out.push(last.clone());
        }
        out
    }

    /// Earliest in-memory sample time, if any.
    pub fn oldest_recent_utc(&self) -> Option<DateTime<Utc>> {
        let g = self.inner.lock();
        g.recent.front().map(|s| s.timestamp_utc)
    }
}

impl Inner {
    /// Contiguous view of the ring (may rotate once).
    fn recent_slice(&mut self) -> &[ProbeSample] {
        self.recent.make_contiguous()
    }
}

/// Prefer failures, else the newer sample, so sparse buckets still show outages.
fn pick_bucket_sample<'a>(a: &'a ProbeSample, b: &'a ProbeSample) -> &'a ProbeSample {
    match (a.success, b.success) {
        (true, false) => b,
        (false, true) => a,
        _ => {
            if b.timestamp_utc >= a.timestamp_utc {
                b
            } else {
                a
            }
        }
    }
}
