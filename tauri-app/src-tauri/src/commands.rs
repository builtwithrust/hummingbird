use std::collections::HashSet;

use chrono::{Duration, Utc};
use hummingbird_core::{BackupFrequency, HostStatus, MonitorHost};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::state::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardDto {
    pub product: String,
    pub database_path: String,
    pub tiles: Vec<TileDto>,
    pub groups: Vec<String>,
    pub monitor_all_hosts: bool,
    pub ok_max_ms: f64,
    pub warning_max_ms: f64,
    pub critical_max_ms: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileDto {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub group: String,
    pub enabled: bool,
    pub interval_ms: i32,
    pub timeout_ms: i32,
    pub status: String,
    pub accent: String,
    pub uptime_text: String,
    pub last_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub loss_percent: f64,
    /// `[age_x_seconds_from_left, latency_ms, success_flag]` where success_flag is 1.0 or 0.0.
    pub points: Vec<[f64; 3]>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub ok_max_ms: f64,
    pub warning_max_ms: f64,
    pub critical_max_ms: f64,
    pub default_interval_ms: i32,
    pub default_timeout_ms: i32,
    pub max_concurrent_probes: i32,
    pub monitor_all_hosts: bool,
    pub persist_probe_history: bool,
    pub retention_days: Option<i32>,
    pub backup_frequency: String,
    pub backup_keep_count: i32,
    pub backup_folder: String,
    pub last_backup_text: String,
    pub database_path: String,
    pub ui_theme: String,
}

/// Writable settings payload from the UI (read-only path fields are omitted on purpose).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSettingsDto {
    pub ok_max_ms: f64,
    pub warning_max_ms: f64,
    pub critical_max_ms: f64,
    pub default_interval_ms: i32,
    pub default_timeout_ms: i32,
    pub max_concurrent_probes: i32,
    pub monitor_all_hosts: bool,
    pub persist_probe_history: bool,
    pub retention_days: Option<i32>,
    pub backup_frequency: String,
    pub backup_keep_count: i32,
    pub backup_folder: String,
    pub ui_theme: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSettingsResult {
    pub restart_required: bool,
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostDto {
    pub id: i64,
    pub display_name: String,
    pub address: String,
    pub tag: String,
    pub enabled: bool,
    pub interval_ms: i32,
    pub timeout_ms: i32,
}

fn group_name(tag: &Option<String>) -> String {
    tag.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Ungrouped")
        .to_string()
}

fn host_to_dto(host: &MonitorHost) -> HostDto {
    HostDto {
        id: host.id,
        display_name: host.display_name.clone(),
        address: host.address.clone(),
        tag: host.tag.clone().unwrap_or_default(),
        enabled: host.enabled,
        interval_ms: host.interval_ms,
        timeout_ms: host.timeout_ms,
    }
}

fn sync_probe_scope(state: &AppState, group_filter: &str) {
    let settings = state.services.engine.settings();
    if settings.monitor_all_hosts || group_filter.is_empty() || group_filter == "All groups" {
        state.services.engine.set_probe_scope(None);
        return;
    }

    let ids: HashSet<i64> = state
        .services
        .engine
        .hosts_snapshot()
        .into_iter()
        .filter(|h| group_name(&h.tag).eq_ignore_ascii_case(group_filter))
        .map(|h| h.id)
        .collect();
    state.services.engine.set_probe_scope(Some(ids));
}

fn samples_to_points(
    samples: &[hummingbird_core::ProbeSample],
    host_timeout_ms: i32,
    now: chrono::DateTime<Utc>,
    window_secs: f64,
) -> Vec<[f64; 3]> {
    let mut points = Vec::with_capacity(samples.len());
    for sample in samples {
        let age = (now - sample.timestamp_utc).num_milliseconds() as f64 / 1000.0;
        if !(0.0..=window_secs).contains(&age) {
            continue;
        }
        let x = window_secs - age;
        let (y, ok) = if sample.success {
            (
                sample
                    .round_trip_ms
                    .unwrap_or(host_timeout_ms as f64),
                1.0,
            )
        } else {
            (host_timeout_ms as f64, 0.0)
        };
        points.push([x, y, ok]);
    }
    points
}

fn load_chart_samples(
    state: &AppState,
    host_id: i64,
    from: chrono::DateTime<Utc>,
    now: chrono::DateTime<Utc>,
    range_minutes: i32,
    max_points: usize,
) -> Vec<hummingbird_core::ProbeSample> {
    let persist = state.services.engine.settings().persist_probe_history;
    let live = state.services.engine.live_stats(host_id);

    // Live RAM holds ~1h @ 1Hz. Longer windows hydrate from SQLite when history is persisted.
    let need_db = persist
        && (range_minutes > 60
            || live
                .as_ref()
                .and_then(|l| l.oldest_recent_utc())
                .map_or(true, |oldest| oldest > from));

    if need_db {
        match state.services.samples.get_range(host_id, from, now, max_points) {
            Ok(samples) if !samples.is_empty() => return samples,
            _ => {}
        }
    }

    live.map(|l| l.get_recent_downsampled(from, max_points))
        .unwrap_or_default()
}

#[tauri::command]
pub fn get_dashboard(
    state: State<'_, AppState>,
    range_minutes: i32,
    group_filter: Option<String>,
    selected_host_id: Option<i64>,
    include_all_points: Option<bool>,
) -> Result<DashboardDto, String> {
    let filter = group_filter.unwrap_or_else(|| "All groups".into());
    // Probe scope is updated via set_group_filter / save_settings — not every poll.

    let range_minutes = range_minutes.max(1);
    let window = Duration::minutes(range_minutes as i64);
    let now = Utc::now();
    let from = now - window;
    let window_secs = window.num_seconds().max(1) as f64;
    let include_all_points = include_all_points.unwrap_or(false);

    let all_hosts = state.services.engine.hosts_snapshot();
    let monitor_all = state.services.engine.settings().monitor_all_hosts;

    let mut groups: Vec<String> = all_hosts.iter().map(|h| group_name(&h.tag)).collect();
    groups.sort();
    groups.dedup();
    let mut group_options = vec!["All groups".to_string()];
    group_options.extend(groups);

    let hosts: Vec<_> = if filter.is_empty() || filter == "All groups" {
        all_hosts
    } else {
        all_hosts
            .into_iter()
            .filter(|h| group_name(&h.tag).eq_ignore_ascii_case(&filter))
            .collect()
    };

    let mut tiles = Vec::with_capacity(hosts.len());
    for host in hosts {
        let live = state.services.engine.live_stats(host.id);
        let window_snap = live
            .as_ref()
            .map(|l| l.window_snapshot(from))
            .unwrap_or_else(|| {
                hummingbird_core::HostLiveStats::snapshot_from_samples(
                    host.id,
                    &[],
                    HostStatus::Unknown,
                    None,
                )
            });

        let status = window_snap.status;
        let (status_text, accent) = match status {
            HostStatus::Ok => ("OK", "ok"),
            HostStatus::Warning => ("WARNING", "warn"),
            HostStatus::Critical => ("CRITICAL", "crit"),
            HostStatus::Offline => ("REQ_TIMED_OUT", "off"),
            HostStatus::Unknown => ("Unknown", "unknown"),
        };

        let want_points =
            include_all_points || selected_host_id.is_some_and(|id| id == host.id);
        // Long ranges (or thin live buffers) need SQLite; short ranges use RAM window_snapshot.
        let need_series_stats = range_minutes > 60
            || live.as_ref().map_or(true, |l| {
                l.oldest_recent_utc().map_or(true, |o| o > from)
            });
        let persist = state.services.engine.settings().persist_probe_history;

        let (snap_for_tile, points) = if want_points {
            let max_points = hummingbird_core::max_points_for_minutes(range_minutes);
            let samples =
                load_chart_samples(&state, host.id, from, now, range_minutes, max_points);
            let snap = if !samples.is_empty() && need_series_stats {
                hummingbird_core::HostLiveStats::snapshot_from_samples(
                    host.id,
                    &samples,
                    status,
                    window_snap.last_probe_utc,
                )
            } else {
                window_snap
            };
            (
                snap,
                samples_to_points(&samples, host.timeout_ms, now, window_secs),
            )
        } else if need_series_stats && persist {
            // Stats-only aggregate — avoid bucketing full series for every tile.
            match state.services.samples.get_window_stats(host.id, from, now) {
                Ok(Some(snap)) => (snap, Vec::new()),
                _ => (window_snap, Vec::new()),
            }
        } else {
            (window_snap, Vec::new())
        };

        let uptime_text = if snap_for_tile.sent > 0 {
            format!("Uptime: {:.1}%", 100.0 - snap_for_tile.loss_percent)
        } else {
            "Uptime: —".to_string()
        };

        tiles.push(TileDto {
            id: host.id,
            name: if host.display_name.trim().is_empty() {
                host.address.clone()
            } else {
                host.display_name.clone()
            },
            address: host.address.clone(),
            group: group_name(&host.tag),
            enabled: host.enabled,
            interval_ms: host.interval_ms,
            timeout_ms: host.timeout_ms,
            status: status_text.to_string(),
            accent: accent.to_string(),
            uptime_text,
            last_ms: snap_for_tile.last_ms,
            min_ms: snap_for_tile.min_ms,
            max_ms: snap_for_tile.max_ms,
            avg_ms: snap_for_tile.avg_ms,
            loss_percent: snap_for_tile.loss_percent,
            points,
        });
    }

    let thresholds = state.services.engine.settings().thresholds;
    Ok(DashboardDto {
        product: hummingbird_storage::SqlitePaths::DISPLAY_NAME.to_string(),
        database_path: state
            .services
            .factory
            .database_path()
            .display()
            .to_string(),
        tiles,
        groups: group_options,
        monitor_all_hosts: monitor_all,
        ok_max_ms: thresholds.ok_max_ms,
        warning_max_ms: thresholds.warning_max_ms,
        critical_max_ms: thresholds.critical_max_ms,
    })
}

#[tauri::command]
pub fn add_host(state: State<'_, AppState>, address: String) -> Result<i64, String> {
    let host = state
        .services
        .engine
        .add_host(&address, None, None)
        .map_err(|e| e.to_string())?;
    Ok(host.id)
}

#[tauri::command]
pub fn get_host(state: State<'_, AppState>, id: i64) -> Result<HostDto, String> {
    let host = state
        .services
        .hosts
        .get(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Host not found".to_string())?;
    Ok(host_to_dto(&host))
}

#[tauri::command]
pub fn update_host(state: State<'_, AppState>, host: HostDto) -> Result<(), String> {
    let existing = state
        .services
        .hosts
        .get(host.id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Host not found".to_string())?;

    let updated = MonitorHost {
        id: host.id,
        display_name: host.display_name,
        address: host.address,
        enabled: host.enabled,
        interval_ms: host.interval_ms,
        timeout_ms: host.timeout_ms,
        tag: if host.tag.trim().is_empty() {
            None
        } else {
            Some(host.tag.trim().to_string())
        },
        created_utc: existing.created_utc,
    };
    state
        .services
        .engine
        .update_host(updated)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_host(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state
        .services
        .engine
        .remove_host(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<SettingsDto, String> {
    let config = state.services.config_store.load();
    let settings = &config.monitoring;
    let backup_folder = state.services.backups.resolve_backup_folder(Some(&config));
    let last_backup_text = match config.last_backup_utc {
        Some(ts) => format!("Last backup: {}", ts.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")),
        None => "Last backup: never".to_string(),
    };

    Ok(SettingsDto {
        ok_max_ms: settings.thresholds.ok_max_ms,
        warning_max_ms: settings.thresholds.warning_max_ms,
        critical_max_ms: settings.thresholds.critical_max_ms,
        default_interval_ms: settings.default_interval_ms,
        default_timeout_ms: settings.default_timeout_ms,
        max_concurrent_probes: settings.max_concurrent_probes,
        monitor_all_hosts: settings.monitor_all_hosts,
        persist_probe_history: settings.persist_probe_history,
        retention_days: settings.retention_days,
        backup_frequency: config.backup_frequency.display().to_string(),
        backup_keep_count: config.backup_keep_count.clamp(1, 365),
        backup_folder: backup_folder.display().to_string(),
        last_backup_text,
        database_path: state
            .services
            .factory
            .database_path()
            .display()
            .to_string(),
        ui_theme: config.ui_theme.as_str().to_string(),
    })
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    dto: SaveSettingsDto,
) -> Result<SaveSettingsResult, String> {
    use hummingbird_storage::SqlitePaths;
    use std::path::PathBuf;

    let mut config = state.services.config_store.load();
    config.ui_theme = hummingbird_core::UiTheme::parse(&dto.ui_theme);
    config.monitoring.thresholds.ok_max_ms = dto.ok_max_ms;
    config.monitoring.thresholds.warning_max_ms = dto.warning_max_ms;
    config.monitoring.thresholds.critical_max_ms = dto.critical_max_ms;
    config.monitoring.default_interval_ms = dto.default_interval_ms.max(100);
    config.monitoring.default_timeout_ms = dto.default_timeout_ms.max(100);
    config.monitoring.max_concurrent_probes = dto.max_concurrent_probes.max(8);
    config.monitoring.monitor_all_hosts = dto.monitor_all_hosts;
    config.monitoring.persist_probe_history = dto.persist_probe_history;
    config.monitoring.retention_days = dto
        .retention_days
        .map(|d| d.clamp(1, 3650))
        .filter(|d| *d > 0);
    config.backup_frequency = match dto.backup_frequency.as_str() {
        "Daily" => BackupFrequency::Daily,
        "Weekly" => BackupFrequency::Weekly,
        _ => BackupFrequency::Off,
    };
    config.backup_keep_count = dto.backup_keep_count.clamp(1, 365);

    let folder = dto.backup_folder.trim();
    if folder.is_empty() {
        config.backup_folder = None;
    } else {
        let default_folder = SqlitePaths::get_default_backup_folder();
        if PathBuf::from(folder) == default_folder {
            config.backup_folder = None;
        } else {
            config.backup_folder = Some(folder.to_string());
        }
    }
    config.clamp_keep_count();
    state
        .services
        .config_store
        .save(config.clone())
        .map_err(|e| e.to_string())?;

    // Live engine picks up monitoring prefs from the saved config (DB is not used for settings).
    state
        .services
        .engine
        .apply_monitoring_settings(config.monitoring.clone());

    Ok(SaveSettingsResult {
        restart_required: false,
        message: String::new(),
    })
}

#[tauri::command]
pub fn set_group_filter(state: State<'_, AppState>, group_filter: String) -> Result<(), String> {
    sync_probe_scope(&state, &group_filter);
    Ok(())
}

#[tauri::command]
pub fn set_ui_theme(state: State<'_, AppState>, ui_theme: String) -> Result<String, String> {
    let mut config = state.services.config_store.load();
    config.ui_theme = hummingbird_core::UiTheme::parse(&ui_theme);
    state
        .services
        .config_store
        .save(config.clone())
        .map_err(|e| e.to_string())?;
    Ok(config.ui_theme.as_str().to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfoDto {
    pub name: String,
    pub version: String,
    pub author: &'static str,
    pub repository: &'static str,
}

/// What can be opened from About. Nothing else leaves the program from there.
pub const AUTHOR: &str = env!("CARGO_PKG_AUTHORS");
pub const AUTHOR_LINK: &str = concat!("mailto:", env!("CARGO_PKG_AUTHORS"));
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// For About in the title bar: name and version from the build (tauri.conf.json), author and GitHub from Cargo.toml, so they never drift.
#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfoDto {
    let info = app.package_info();
    AppInfoDto {
        name: info.name.clone(),
        version: info.version.to_string(),
        author: AUTHOR,
        repository: REPOSITORY,
    }
}

/// Hard allowlist: avoids turning a compromised webview into an open-redirect / handler abuse.
fn may_open(url: &str) -> bool {
    [AUTHOR_LINK, REPOSITORY, "https://developer.microsoft.com/microsoft-edge/webview2/"].contains(&url)
}

#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("URL is empty.".into());
    }
    if !may_open(url) {
        return Err("URL is not on the allowlist.".into());
    }
    open::that(url).map_err(|e| format!("Could not open URL: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_names_the_author_and_the_repository() {
        assert_eq!(AUTHOR, "builtwithrust@gmail.com");
        assert_eq!(REPOSITORY, "https://github.com/builtwithrust/hummingbird");
    }

    #[test]
    fn only_the_links_of_about_and_help_leave_the_program() {
        assert!(may_open("mailto:builtwithrust@gmail.com") && may_open(REPOSITORY));
        assert!(!may_open("https://example.com/") && !may_open("file:///C:/Windows/") && !may_open(""));
    }
}
