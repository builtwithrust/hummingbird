use std::sync::Arc;

use crate::bootstrap::AppServices;

pub struct AppState {
    pub services: Arc<AppServices>,
    pub _runtime: tokio::runtime::Runtime,
}
