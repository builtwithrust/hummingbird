use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorHost {
    pub id: i64,
    pub display_name: String,
    pub address: String,
    pub enabled: bool,
    pub interval_ms: i32,
    pub timeout_ms: i32,
    pub tag: Option<String>,
    pub created_utc: DateTime<Utc>,
}

impl Default for MonitorHost {
    fn default() -> Self {
        Self {
            id: 0,
            display_name: String::new(),
            address: String::new(),
            enabled: true,
            interval_ms: 1000,
            timeout_ms: 1000,
            tag: None,
            created_utc: Utc::now(),
        }
    }
}
