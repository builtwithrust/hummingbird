use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::HostStatus;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProbeSample {
    pub id: i64,
    pub host_id: i64,
    pub timestamp_utc: DateTime<Utc>,
    pub success: bool,
    pub round_trip_ms: Option<f64>,
    pub status: HostStatus,
}

impl ProbeSample {
    pub fn offline(host_id: i64) -> Self {
        Self {
            id: 0,
            host_id,
            timestamp_utc: Utc::now(),
            success: false,
            round_trip_ms: None,
            status: HostStatus::Offline,
        }
    }
}
