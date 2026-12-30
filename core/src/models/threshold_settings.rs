use serde::{Deserialize, Serialize};

/// Latency thresholds (milliseconds).
/// OK <= OkMaxMs < Warning <= WarningMaxMs < Critical <= CriticalMaxMs;
/// above CriticalMaxMs or timeout = Offline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThresholdSettings {
    pub ok_max_ms: f64,
    pub warning_max_ms: f64,
    pub critical_max_ms: f64,
}

impl Default for ThresholdSettings {
    fn default() -> Self {
        Self {
            ok_max_ms: 50.0,
            warning_max_ms: 100.0,
            critical_max_ms: 250.0,
        }
    }
}
