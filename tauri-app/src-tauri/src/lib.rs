mod bootstrap;
mod commands;
mod state;
mod updates;

use std::sync::Arc;
use std::time::Duration;

use state::AppState;
use tauri::Emitter;

const DASHBOARD_DIRTY_EVENT: &str = "dashboard-dirty";
/// Coalesce window: emit at least this often while probes keep completing.
/// (Pure trailing debounce never fires if notifies arrive faster than the delay.)
const DASHBOARD_DIRTY_COALESCE: Duration = Duration::from_millis(180);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Before the database opens: after an update the old version may still be closing.
    app_update::finish_update();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let rt_handle = runtime.handle().clone();
    let services = runtime
        .block_on(async {
            let services = bootstrap::build_services()?;
            bootstrap::initialize(&services).await?;
            Ok::<_, anyhow::Error>(services)
        })
        .expect("startup failed");
    let services = Arc::new(services);
    let engine = Arc::clone(&services.engine);

    tauri::Builder::default()
        .manage(AppState {
            services,
            // Keep Tokio alive for ICMP probe tasks + dirty-event bridge.
            _runtime: runtime,
        })
        .setup(move |app| {
            updates::start(app.handle(), Arc::clone(&engine), rt_handle.clone());
            let app_handle = app.handle().clone();
            rt_handle.spawn(async move {
                bridge_dashboard_dirty(engine, app_handle).await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard,
            commands::add_host,
            commands::get_host,
            commands::update_host,
            commands::delete_host,
            commands::get_settings,
            commands::save_settings,
            commands::set_group_filter,
            commands::set_ui_theme,
            commands::open_url,
            commands::app_info,
            updates::update_status,
            updates::update_choose,
            updates::update_action,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Coalesce probe/host change notifications into a single UI event.
async fn bridge_dashboard_dirty(
    engine: Arc<hummingbird_probing::IcmpMonitorEngine>,
    app: tauri::AppHandle,
) {
    loop {
        // Consumes a stored notify_one permit if raise_changed ran while we were emitting.
        engine.changed_notify().notified().await;

        // Fixed coalesce window: drain further notifies, then always emit.
        // Unlike trailing debounce, continuous probing cannot postpone forever.
        let deadline = tokio::time::Instant::now() + DASHBOARD_DIRTY_COALESCE;
        loop {
            let remain = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remain.is_zero() {
                break;
            }
            tokio::select! {
                biased;
                _ = engine.changed_notify().notified() => {}
                _ = tokio::time::sleep(remain) => break,
            }
        }

        if let Err(err) = app.emit(DASHBOARD_DIRTY_EVENT, ()) {
            tracing::warn!(error = %err, "failed to emit {DASHBOARD_DIRTY_EVENT}");
        }
    }
}
