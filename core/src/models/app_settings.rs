use serde::{Deserialize, Serialize};

use super::{ChartTimeMode, ThresholdSettings};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub default_interval_ms: i32,
    pub default_timeout_ms: i32,
    /// `None` = keep samples forever.
    pub retention_days: Option<i32>,
    pub max_concurrent_probes: i32,
    pub chart_time_mode: ChartTimeMode,
    pub thresholds: ThresholdSettings,
    /// When true, probe every enabled host even if the UI group filter hides some.
    #[serde(default)]
    pub monitor_all_hosts: bool,
    /// When false, probe results stay in memory only (not written to SQLite).
    #[serde(default = "default_true")]
    pub persist_probe_history: bool,
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            default_interval_ms: 1000,
            default_timeout_ms: 1000,
            retention_days: None,
            max_concurrent_probes: 256,
            chart_time_mode: ChartTimeMode::FollowLive,
            thresholds: ThresholdSettings::default(),
            monitor_all_hosts: false,
            persist_probe_history: true,
        }
    }
}
