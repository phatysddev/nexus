use super::*;
use crate::state::PendingUpdate;
use nexus_core::config::{
    BackupConfig, PreferencesConfig, ProfileConfig, UpdateChannel, UpdateConfig,
};
use nexus_core::services::doctor::{DiagnosticCheck, DiagnosticStatus, DoctorReport};
use nexus_core::storage::backup::{
    BackupInfo, BackupInspection, ExportPersonalDataResult, RestoreResult,
};
use nexus_core::storage::cleanup::DeleteLocalDataResult;
use nexus_core::storage::maintenance::{BackupResult, CacheClearResult, StorageBreakdown};
use serde::Serialize;
use tauri::{Emitter, Manager};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use tauri_plugin_autostart::ManagerExt as AutostartExt;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct QuickBarHandoffPayload {
    route: String,
    prompt: Option<String>,
    agent: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub available: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub blocked_by_local_only: bool,
    pub message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
    pub finished: bool,
}

fn endpoint_for_channel(cfg: &UpdateConfig) -> Result<tauri::Url, String> {
    if let Some(raw) = cfg
        .endpoint_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return tauri::Url::parse(raw).map_err(err_str);
    }
    let url = match cfg.channel {
        UpdateChannel::Stable => {
            "https://github.com/phatysddev/nexus/releases/latest/download/latest.json"
        }
        UpdateChannel::Beta => {
            "https://github.com/phatysddev/nexus/releases/download/beta/latest.json"
        }
        UpdateChannel::Development => {
            "https://github.com/phatysddev/nexus/releases/download/nightly/latest.json"
        }
    };
    tauri::Url::parse(url).map_err(err_str)
}

#[tauri::command]
pub fn core_version() -> String {
    nexus_core::version().to_string()
}

#[tauri::command]
pub fn open_config_dir(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.0.paths().root().to_string_lossy().into_owned();
    app.opener()
        .open_path(&dir, None::<&str>)
        .map_err(err_str)?;
    Ok(dir)
}

#[tauri::command]
pub fn reveal_artifact(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let target = state.0.artifact_path(path).map_err(ipc_error)?;
    app.opener().reveal_item_in_dir(&target).map_err(err_str)
}

#[tauri::command]
pub fn hide_quickbar(app: AppHandle) -> Result<(), String> {
    if let Some(qb) = app.get_webview_window("quickbar") {
        qb.hide().map_err(err_str)?;
    }
    Ok(())
}

#[tauri::command]
pub fn handoff_to_main(
    app: AppHandle,
    route: String,
    prompt: Option<String>,
    agent: Option<String>,
) -> Result<(), String> {
    if let Some(qb) = app.get_webview_window("quickbar") {
        let _ = qb.hide();
    }
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.unminimize();
        let _ = main_win.show();
        let _ = main_win.set_focus();
    }
    app.emit(
        "quickbar:handoff",
        QuickBarHandoffPayload {
            route,
            prompt,
            agent,
        },
    )
    .map_err(err_str)
}

#[tauri::command]
pub fn get_storage_breakdown(state: State<'_, AppState>) -> Result<StorageBreakdown, String> {
    state.0.get_storage_breakdown().map_err(ipc_error)
}

#[tauri::command]
pub fn create_backup(
    state: State<'_, AppState>,
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    dest_path: Option<String>,
    selection_token: Option<String>,
) -> Result<BackupResult, String> {
    let dest = match dest_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            let allowed = [state.0.backups_dir(), state.0.exports_dir()];
            Some(crate::fs_auth::authorize_path(
                &state.0,
                &auth,
                raw,
                &allowed,
                selection_token.as_deref(),
                crate::fs_auth::SelectionKind::Save,
            )?)
        }
        None => None,
    };
    state.0.create_backup_at(dest).map_err(ipc_error)
}

#[tauri::command]
pub fn list_backups(state: State<'_, AppState>) -> Result<Vec<BackupInfo>, String> {
    state.0.list_backups().map_err(ipc_error)
}

#[tauri::command]
pub fn inspect_backup(
    state: State<'_, AppState>,
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    archive_path: String,
    selection_token: Option<String>,
) -> Result<BackupInspection, String> {
    let allowed = [state.0.backups_dir()];
    let verified = crate::fs_auth::authorize_path(
        &state.0,
        &auth,
        &archive_path,
        &allowed,
        selection_token.as_deref(),
        crate::fs_auth::SelectionKind::Backup,
    )?;
    state
        .0
        .inspect_backup(verified.display().to_string())
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn restore_backup(
    state: State<'_, AppState>,
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    archive_path: String,
    selection_token: Option<String>,
) -> Result<RestoreResult, String> {
    let allowed = [state.0.backups_dir()];
    let verified = crate::fs_auth::authorize_path(
        &state.0,
        &auth,
        &archive_path,
        &allowed,
        selection_token.as_deref(),
        crate::fs_auth::SelectionKind::Backup,
    )?;
    state
        .0
        .restore_backup(verified.display().to_string())
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub fn export_personal_data(
    state: State<'_, AppState>,
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    dest_path: Option<String>,
    selection_token: Option<String>,
) -> Result<ExportPersonalDataResult, String> {
    let verified_dest = match dest_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            let allowed = [state.0.backups_dir(), state.0.exports_dir()];
            Some(
                crate::fs_auth::authorize_path(
                    &state.0,
                    &auth,
                    raw,
                    &allowed,
                    selection_token.as_deref(),
                    crate::fs_auth::SelectionKind::Save,
                )?
                .display()
                .to_string(),
            )
        }
        None => None,
    };
    state
        .0
        .export_personal_data(verified_dest)
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn pick_open_file(
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    kind: crate::fs_auth::SelectionKind,
) -> Result<Option<crate::fs_auth::PathSelection>, String> {
    if kind == crate::fs_auth::SelectionKind::Save {
        return Err("invalid file selection kind for open dialog".into());
    }
    let picked =
        tauri::async_runtime::spawn_blocking(move || crate::fs_auth::pick_open_file_blocking(kind))
            .await
            .map_err(err_str)??;
    match picked {
        Some(path) => auth.issue(path, kind).map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn pick_save_path(
    auth: State<'_, crate::fs_auth::AuthorizedPaths>,
    default_name: Option<String>,
) -> Result<Option<crate::fs_auth::PathSelection>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        crate::fs_auth::pick_save_path_blocking(default_name.as_deref())
    })
    .await
    .map_err(err_str)??;
    match picked {
        Some(path) => auth
            .issue(path, crate::fs_auth::SelectionKind::Save)
            .map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
pub fn get_backup_settings(state: State<'_, AppState>) -> BackupConfig {
    state.0.get_backup_settings()
}

#[tauri::command]
pub fn update_backup_settings(
    state: State<'_, AppState>,
    input: BackupConfig,
) -> Result<BackupConfig, String> {
    state.0.update_backup_settings(input).map_err(ipc_error)
}

#[tauri::command]
pub fn get_preferences(state: State<'_, AppState>) -> PreferencesConfig {
    state.0.get_preferences()
}

#[tauri::command]
pub fn get_profile(state: State<'_, AppState>) -> Result<ProfileConfig, String> {
    Ok(state.0.get_profile())
}

#[tauri::command]
pub fn update_profile(
    state: State<'_, AppState>,
    input: ProfileConfig,
) -> Result<ProfileConfig, String> {
    state.0.update_profile(input).map_err(ipc_error)
}

#[tauri::command]
pub fn update_preferences(
    state: State<'_, AppState>,
    input: PreferencesConfig,
) -> Result<PreferencesConfig, String> {
    state.0.update_preferences(input).map_err(ipc_error)
}

#[tauri::command]
pub fn update_quickbar_shortcut(
    app: AppHandle,
    state: State<'_, AppState>,
    shortcut: String,
) -> Result<PreferencesConfig, String> {
    let trimmed = shortcut.trim().to_string();
    if trimmed.is_empty() {
        return Err("shortcut cannot be empty".into());
    }
    let mut prefs = state.0.get_preferences();
    let old = prefs.quick_bar_shortcut.clone();

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    {
        if old != trimmed {
            let _ = app.global_shortcut().unregister(old.as_str());
            if let Err(reg_err) = app.global_shortcut().register(trimmed.as_str()) {
                // Roll back to previous shortcut so Global Quick Bar keeps working.
                let _ = app.global_shortcut().register(old.as_str());
                return Err(format!(
                    "could not register shortcut `{trimmed}` (may conflict with another app): {reg_err}"
                ));
            }
        }
    }

    prefs.quick_bar_shortcut = trimmed;
    state.0.update_preferences(prefs).map_err(ipc_error)
}

#[tauri::command]
pub fn delete_all_local_data(
    state: State<'_, AppState>,
    confirm_phrase: String,
) -> Result<DeleteLocalDataResult, String> {
    state
        .0
        .delete_all_local_data(confirm_phrase)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn clear_cache(state: State<'_, AppState>) -> Result<CacheClearResult, String> {
    state.0.clear_cache().map_err(ipc_error)
}

#[tauri::command]
pub fn get_system_info(state: State<'_, AppState>) -> Result<SystemInfo, String> {
    state.0.get_system_info().map_err(ipc_error)
}

#[tauri::command]
pub fn get_update_settings(state: State<'_, AppState>) -> Result<UpdateConfig, String> {
    state.0.get_update_settings().map_err(ipc_error)
}

#[tauri::command]
pub fn update_update_settings(
    state: State<'_, AppState>,
    input: UpdateConfig,
) -> Result<UpdateConfig, String> {
    state.0.update_update_settings(input).map_err(ipc_error)
}

// The manual flag remains part of the IPC contract and grants no authority.
fn blocked_check(local_only: bool, _manual: Option<bool>) -> bool {
    local_only
}

fn guard_download(local_only: bool) -> Result<(), String> {
    if local_only {
        return Err("blockedByLocalOnly".into());
    }
    Ok(())
}

#[test]
fn local_only_blocks_automatic_manual_and_previously_pending_updates() {
    for manual in [None, Some(false), Some(true)] {
        assert!(blocked_check(true, manual));
        assert!(!blocked_check(false, manual));
    }
    assert_eq!(guard_download(true).unwrap_err(), "blockedByLocalOnly");
    assert!(guard_download(false).is_ok());
}

#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    pending: State<'_, PendingUpdate>,
    manual: Option<bool>,
) -> Result<UpdateCheckResult, String> {
    let cfg = state.0.current_config();
    let current_version = nexus_core::VERSION.to_string();
    if blocked_check(state.0.updates_blocked().map_err(ipc_error)?, manual) {
        return Ok(UpdateCheckResult {
            available: false,
            current_version,
            latest_version: None,
            release_notes: None,
            published_at: None,
            blocked_by_local_only: true,
            message: "Paused (Local-only mode)".into(),
        });
    }

    let endpoint = endpoint_for_channel(&cfg.updates)?;
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(err_str)?
        .build()
        .map_err(err_str)?;

    let maybe_update = updater.check().await.map_err(err_str)?;
    let result = match &maybe_update {
        Some(update) => UpdateCheckResult {
            available: true,
            current_version: update.current_version.clone(),
            latest_version: Some(update.version.clone()),
            release_notes: update.body.clone(),
            published_at: update.date.map(|d| d.to_string()),
            blocked_by_local_only: false,
            message: format!("Update available: v{}", update.version),
        },
        None => UpdateCheckResult {
            available: false,
            current_version,
            latest_version: None,
            release_notes: None,
            published_at: None,
            blocked_by_local_only: false,
            message: "Up to date".into(),
        },
    };

    *pending.0.lock().unwrap_or_else(|e| e.into_inner()) = maybe_update;
    Ok(result)
}

#[tauri::command]
pub async fn download_and_install_update(
    state: State<'_, AppState>,
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<(), String> {
    guard_download(state.0.updates_blocked().map_err(ipc_error)?)?;
    let update = {
        let mut guard = pending.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    }
    .ok_or_else(|| "No pending update available. Run Check for updates first.".to_string())?;

    let mut downloaded_bytes = 0u64;
    let app_progress = app.clone();
    let app_finish = app.clone();

    update
        .download_and_install(
            move |chunk_length, content_length| {
                downloaded_bytes = downloaded_bytes.saturating_add(chunk_length as u64);
                let percent = content_length
                    .filter(|t| *t > 0)
                    .map(|total| ((downloaded_bytes.saturating_mul(100)) / total).min(99) as u8)
                    .unwrap_or(0);
                let _ = app_progress.emit(
                    "updater:progress",
                    UpdateProgressEvent {
                        downloaded_bytes,
                        total_bytes: content_length,
                        percent,
                        finished: false,
                    },
                );
            },
            move || {
                let _ = app_finish.emit(
                    "updater:progress",
                    UpdateProgressEvent {
                        downloaded_bytes,
                        total_bytes: Some(downloaded_bytes),
                        percent: 100,
                        finished: true,
                    },
                );
            },
        )
        .await
        .map_err(err_str)?;

    Ok(())
}

#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.restart();
}

#[tauri::command]
pub async fn run_system_doctor(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DoctorReport, String> {
    let mut checks = state.0.run_core_diagnostics().await.checks;
    let cfg = state.0.current_config();

    #[cfg(target_os = "macos")]
    {
        let shortcut = cfg.preferences.quick_bar_shortcut.clone();
        let registered = app.global_shortcut().is_registered(shortcut.as_str());
        checks.push(DiagnosticCheck {
            id: "macos_accessibility_shortcut".into(),
            category: "os".into(),
            label: "macOS Global Shortcut & Accessibility".into(),
            status: if registered {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            detail: if registered {
                format!("Global Quick Bar shortcut `{shortcut}` registered")
            } else {
                format!(
                    "Shortcut `{shortcut}` is not active; check macOS Accessibility permissions"
                )
            },
            remediation_hint: (!registered).then(|| {
                "Allow NEXUS in System Settings > Privacy & Security > Accessibility.".into()
            }),
            os_settings_target: Some("macos_accessibility".into()),
        });
        checks.push(DiagnosticCheck {
            id: "macos_notifications".into(),
            category: "os".into(),
            label: "macOS Notification Center".into(),
            status: if cfg.notifications.desktop_enabled {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            detail: if cfg.notifications.desktop_enabled {
                "Desktop notifications enabled via macOS Notification Center".into()
            } else {
                "Desktop OS notifications are disabled in NEXUS Notifications settings".into()
            },
            remediation_hint: Some(
                "Verify NEXUS alerts are allowed in System Settings > Notifications.".into(),
            ),
            os_settings_target: Some("macos_notifications".into()),
        });
    }

    #[cfg(target_os = "linux")]
    {
        let autostart_ok = app.autolaunch().is_enabled().unwrap_or(false);
        let display_srv = std::env::var("WAYLAND_DISPLAY")
            .map(|w| format!("Wayland ({w})"))
            .or_else(|_| std::env::var("DISPLAY").map(|x| format!("X11 ({x})")))
            .unwrap_or_else(|_| "Headless / unknown display server".into());
        let shortcut = cfg.preferences.quick_bar_shortcut.clone();
        let registered = app.global_shortcut().is_registered(shortcut.as_str());
        checks.push(DiagnosticCheck {
            id: "linux_desktop_env".into(),
            category: "os".into(),
            label: "Linux Display, Autostart & Notifications".into(),
            status: if registered {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            detail: format!(
                "Display: {display_srv} · autostart={} · shortcut_registered={registered}",
                autostart_ok
            ),
            remediation_hint: (!registered).then(|| {
                "On Wayland, global shortcuts may require desktop portal permissions.".into()
            }),
            os_settings_target: None,
        });
    }

    #[cfg(target_os = "windows")]
    {
        let autostart_ok = app.autolaunch().is_enabled().unwrap_or(false);
        let shortcut = cfg.preferences.quick_bar_shortcut.clone();
        let registered = app.global_shortcut().is_registered(shortcut.as_str());
        checks.push(DiagnosticCheck {
            id: "windows_shell".into(),
            category: "os".into(),
            label: "Windows Autostart, WebView2 & Notifications".into(),
            status: if registered {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            detail: format!(
                "WebView2 active · autostart={} · shortcut_registered={registered}",
                autostart_ok
            ),
            remediation_hint: (!registered).then(|| {
                "Verify shortcut conflicts or Windows Startup & Notification settings.".into()
            }),
            os_settings_target: Some("windows_notifications".into()),
        });
    }

    Ok(DoctorReport::from_checks(checks))
}

#[tauri::command]
pub fn open_os_settings(app: AppHandle, target: String) -> Result<(), String> {
    let uri = match target.trim() {
        "macos_accessibility" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        }
        "macos_notifications" => {
            "x-apple.systempreferences:com.apple.Notifications-Settings.extension"
        }
        "windows_notifications" => "ms-settings:notifications",
        "windows_startup" => "ms-settings:startupapps",
        other => return Err(format!("unsupported OS settings target: {other}")),
    };
    app.opener().open_url(uri, None::<&str>).map_err(err_str)
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err("only https:// URLs can be opened externally".into());
    }
    app.opener()
        .open_url(trimmed, None::<&str>)
        .map_err(err_str)
}
