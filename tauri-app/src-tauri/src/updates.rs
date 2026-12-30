//! Updates from inside the app: the commands the window calls, and how Hummingbird restarts.
use std::sync::Arc;
use std::time::Duration;

use app_update::{Check, Host, Install, Status, Tool, Updater};
use tauri::{AppHandle, Emitter, Manager, State};

use hummingbird_probing::IcmpMonitorEngine;

struct Hummingbird {
    app: AppHandle,
    engine: Arc<IcmpMonitorEngine>,
    runtime: tokio::runtime::Handle,
}

impl Host for Hummingbird {
    fn changed(&self, status: &Status) {
        let _ = self.app.emit("update-status", status);
    }

    /// Stopping the monitor also stores the samples that are still in memory.
    fn close(&self) {
        let _ = self.runtime.block_on(async { tokio::time::timeout(Duration::from_secs(3), self.engine.stop()).await });
        self.app.exit(0);
    }
}

pub fn start(app: &AppHandle, engine: Arc<IcmpMonitorEngine>, runtime: tokio::runtime::Handle) {
    // The version About and the file details show (tauri.conf.json).
    let version = app.package_info().version.to_string();
    let tool = Tool { id: "hummingbird", name: "Hummingbird", version: Box::leak(version.into_boxed_str()) };
    app.manage(app_update::start(tool, Hummingbird { app: app.clone(), engine, runtime }));
    app_update::clean_up();
}

#[tauri::command]
pub fn update_status(updater: State<Updater>) -> Status {
    updater.status()
}

#[tauri::command]
pub fn update_choose(updater: State<Updater>, check: Check, install: Install) {
    updater.choose(check, install);
}

#[tauri::command]
pub fn update_action(updater: State<Updater>, action: &str) {
    match action {
        "check" => updater.check_now(),
        "install" => updater.install(),
        _ => {}
    }
}
