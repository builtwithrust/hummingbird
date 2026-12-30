//! Domain models and pure logic shared by storage, probing, and UI.

pub mod models;
pub mod services;

pub use models::*;
pub use services::{HostLiveStats, HostLiveStatsSnapshot, StatusClassifier};
