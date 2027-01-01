use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};

use super::NexusRuntime;
use crate::bridge::{
    RemoteDiffResponse, RemoteRuntimeClient, RemoteRuntimeTestResult, remove_bridge_info,
    start_bridge_server_with_stop, write_bridge_info,
};
use crate::config::{
    AuthStore, BackupConfig, BudgetConfig, GovernanceConfig, PreferencesConfig, ProfileConfig,
    RemoteRuntimeConfig, RuntimeConfig, SandboxConfig, normalize_ui_scale,
    update_backup_settings_in_file, update_preferences_in_file, update_privacy_settings_in_file,
    update_profile_in_file, update_remote_servers_in_file, update_runtime_settings_in_file,
    update_sandbox_settings_in_file, validate_remote_token_ref,
};
use crate::domain::approval::ApprovalRecord;
use crate::domain::task::TaskStatus;
use crate::governance::limits::EmergencyStopReport;
use crate::orchestrator::sandbox::{ContainerEngineStatus, detect_container_engine};
use crate::redact::mask_key_prefix;
use crate::scheduler::{RuntimeEvent, record_activity};
use crate::storage::backup::{
    BackupInfo, BackupInspection, ExportPersonalDataResult, RestoreResult, create_verified_backup,
    export_personal_data as run_export_personal_data, inspect_backup as run_inspect_backup,
    list_backups as run_list_backups, prune_old_backups, resolve_backups_dir,
    restore_backup as run_restore_backup,
};
use crate::storage::cleanup::{
    DELETE_ALL_CONFIRM_PHRASE, DeleteLocalDataResult,
    delete_all_local_data as run_delete_all_local_data,
};
use crate::storage::maintenance::{
    BackupResult, CacheClearResult, StorageBreakdown, clear_temporary_cache,
    compute_storage_breakdown,
};
use crate::storage::sqlite::now_unix;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacySettings {
    pub governance: GovernanceConfig,
    pub budget: BudgetConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLogEntry {
    pub ts: i64,
    pub level: String,
    pub target: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub running: bool,
    pub uptime_secs: u64,
    pub active_tasks: usize,
    pub bridge_enabled: bool,
    pub bridge_addr: Option<String>,
    pub bridge_token: Option<String>,
    pub masked_bridge_token: Option<String>,
    pub config: RuntimeConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub app_version: String,
    pub core_version: String,
    pub os: String,
    pub arch: String,
    pub tauri_version: String,
    pub bridge_enabled: bool,
    pub bridge_addr: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxStatusResponse {
    pub config: SandboxConfig,
    pub status: ContainerEngineStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRuntimeSummary {
    pub id: String,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub tls_verify: bool,
    pub auth_token_ref: Option<String>,
    pub allow_local_lan: bool,
    pub has_token: bool,
    pub masked_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveRemoteRuntimeInput {
    pub id: Option<String>,
    pub name: String,
    pub url: String,
    pub enabled: Option<bool>,
    pub tls_verify: Option<bool>,
    pub auth_token: Option<String>,
    pub auth_token_ref: Option<String>,
    pub clear_auth_token: Option<bool>,
    pub allow_local_lan: Option<bool>,
}

fn slugify_remote_id(raw: &str) -> String {
    let trimmed = crate::domain::ascii_slug(raw);
    if trimmed.is_empty() {
        format!("remote-{}", now_unix())
    } else {
        trimmed
    }
}

fn summarize_remote_server(
    cfg: &crate::config::Config,
    server: &RemoteRuntimeConfig,
) -> RemoteRuntimeSummary {
    let resolved = cfg.resolve_remote_token(server);
    let has_token = resolved.is_some();
    let masked_token = resolved.as_deref().map(mask_key_prefix);
    RemoteRuntimeSummary {
        id: server.id.clone(),
        name: server.name.clone(),
        url: server.url.clone(),
        enabled: server.enabled,
        tls_verify: server.tls_verify,
        auth_token_ref: server.auth_token_ref.clone(),
        allow_local_lan: server.allow_local_lan,
        has_token,
        masked_token,
    }
}

impl NexusRuntime {
    pub async fn start_bridge(
        self: &std::sync::Arc<Self>,
    ) -> Result<Option<String>, crate::NexusError> {
        let cfg = self.current_config();
        if !cfg.runtime.bridge_enabled {
            if let Some(old) = self.bridge.lock().unwrap_or_else(|e| e.into_inner()).take() {
                old.shutdown();
            }
            remove_bridge_info(self.config.paths.root());
            self.push_runtime_log(
                "INFO",
                "nexus_core::bridge",
                "Local Axum bridge disabled by runtime settings",
            );
            return Ok(None);
        }

        if let Some(old) = self.bridge.lock().unwrap_or_else(|e| e.into_inner()).take() {
            old.shutdown();
        }

        let weak = std::sync::Arc::downgrade(self);
        let stop_handler = std::sync::Arc::new(move || {
            if let Some(rt) = weak.upgrade() {
                rt.emergency_stop_all()
            } else {
                Err("NEXUS runtime is no longer active".into())
            }
        });

        let handle = start_bridge_server_with_stop(
            cfg.runtime.bridge_port,
            self.db.clone(),
            self.config.paths.artifacts_dir(),
            self.events.clone(),
            Some(stop_handler),
        )
        .await?;
        let addr_str = handle.addr.to_string();
        write_bridge_info(self.config.paths.root(), &addr_str, &handle.token);
        self.push_runtime_log(
            "INFO",
            "nexus_core::bridge",
            &format!(
                "Local Axum bridge listening on http://{addr_str} (token={})",
                handle.masked_token()
            ),
        );
        *self.bridge.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
        Ok(Some(addr_str))
    }

    pub async fn restart_bridge(
        self: &std::sync::Arc<Self>,
    ) -> Result<RuntimeStatus, crate::NexusError> {
        let _ = self.reload();
        let _ = self.start_bridge().await?;
        self.get_runtime_status()
    }

    pub fn get_runtime_status(&self) -> Result<RuntimeStatus, crate::NexusError> {
        let cfg = self.reload().config;
        let active_tasks = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.active_tasks_count()?
        };
        let bridge_guard = self.bridge.lock().unwrap_or_else(|e| e.into_inner());
        let (bridge_addr, bridge_token, masked_bridge_token) = match bridge_guard.as_ref() {
            Some(h) => (
                Some(h.addr.to_string()),
                Some(h.token.clone()),
                Some(h.masked_token()),
            ),
            None => (None, None, None),
        };
        let now = now_unix();
        let uptime_secs = now.saturating_sub(self.started_at) as u64;

        Ok(RuntimeStatus {
            running: true,
            uptime_secs,
            active_tasks,
            bridge_enabled: cfg.runtime.bridge_enabled,
            bridge_addr,
            bridge_token,
            masked_bridge_token,
            config: cfg.runtime,
        })
    }

    pub fn get_runtime_logs(
        &self,
        filter: Option<String>,
    ) -> Result<Vec<RuntimeLogEntry>, crate::NexusError> {
        let needle = filter
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);
        let guard = self.runtime_logs.lock().unwrap_or_else(|e| e.into_inner());
        let logs = guard
            .iter()
            .filter(|entry| {
                let Some(ref q) = needle else {
                    return true;
                };
                entry.level.to_ascii_lowercase().contains(q)
                    || entry.target.to_ascii_lowercase().contains(q)
                    || entry.message.to_ascii_lowercase().contains(q)
            })
            .cloned()
            .collect();
        Ok(logs)
    }

    pub fn emergency_stop_all(&self) -> Result<EmergencyStopReport, crate::NexusError> {
        {
            let mut flags = self
                .active_task_cancels
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for (flag, token) in flags.values() {
                flag.store(true, Ordering::Relaxed);
                token.cancel();
            }
            flags.clear();
        }

        let (killed_processes, stop_generation) = self
            .stop_controller
            .trigger_emergency_stop_with_generation();
        let now = now_unix();
        let mut cancelled_tasks = 0usize;
        let mut updated_tasks = Vec::new();

        {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let cancelled_runs = db.cancel_in_progress_runs_for_emergency_stop(now)?;
            let cancelled_approvals =
                crate::approvals::cancel_executing_approvals_for_emergency_stop(&db, now)?;
            db.interrupt_trees()?;
            let tasks = db.list_tasks()?;
            for task in tasks {
                if task.status == TaskStatus::InProgress
                    && let Some(updated) = db.update_task_status(
                        &task.id,
                        TaskStatus::Cancelled,
                        Some(now),
                        Some("Interrupted by Global Emergency Stop."),
                    )?
                {
                    cancelled_tasks += 1;
                    updated_tasks.push(updated);
                }
            }
            let detail = format!(
                "Emergency Stop triggered (gen={stop_generation}): cancelled {cancelled_tasks} task(s), {cancelled_runs} run(s), {cancelled_approvals} executing approval(s), terminated {killed_processes} process(es)."
            );
            let _ = record_activity(
                &db,
                "emergency_stop",
                "nexus-runtime",
                "Global Emergency Stop",
                &detail,
                "cancelled",
            );
            let _ = crate::storage::audit_repo::insert_structured_audit_log(
                &db,
                crate::storage::audit_repo::NewAuditLogEntry {
                    approval_id: None,
                    actor: "owner".into(),
                    action: "emergency_stop_all".into(),
                    tool_name: None,
                    destination: None,
                    project_id: None,
                    run_id: None,
                    risk_level: "high".into(),
                    outcome: "emergency_stopped".into(),
                    details_json: serde_json::json!({
                        "stopGeneration": stop_generation,
                        "cancelledTasks": cancelled_tasks,
                        "cancelledRuns": cancelled_runs,
                        "cancelledApprovals": cancelled_approvals,
                        "killedProcesses": killed_processes,
                    })
                    .to_string(),
                },
            );
        }

        for t in &updated_tasks {
            self.events.emit(RuntimeEvent::TaskUpdated(t));
        }

        let report = EmergencyStopReport {
            cancelled_tasks,
            killed_processes,
            ts: now,
            message: format!(
                "Emergency Stop executed: cancelled {cancelled_tasks} active task(s) and terminated {killed_processes} child process(es)."
            ),
        };
        self.push_runtime_log("WARN", "nexus_core::governance", &report.message);
        self.events.emit(RuntimeEvent::EmergencyStopped(&report));
        self.events.emit(RuntimeEvent::ActivityUpdated);
        Ok(report)
    }

    pub fn get_privacy_settings(&self) -> Result<PrivacySettings, crate::NexusError> {
        let cfg = self.reload().config;
        Ok(PrivacySettings {
            governance: cfg.governance,
            budget: cfg.budget,
        })
    }

    pub fn update_privacy_settings(
        &self,
        input: PrivacySettings,
    ) -> Result<PrivacySettings, crate::NexusError> {
        let cfg = update_privacy_settings_in_file(
            &self.config.paths.config_file(),
            &input.governance,
            &input.budget,
        )?;
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::governance",
            &format!(
                "Updated privacy & autonomy policy (level={})",
                cfg.governance.autonomy_level.as_str()
            ),
        );
        Ok(PrivacySettings {
            governance: cfg.governance,
            budget: cfg.budget,
        })
    }

    pub async fn update_runtime_settings(
        self: &std::sync::Arc<Self>,
        input: RuntimeConfig,
    ) -> Result<RuntimeConfig, crate::NexusError> {
        let mut normalized = input;
        normalized.max_concurrent_runs = normalized.max_concurrent_runs.clamp(1, 8);
        let cfg = update_runtime_settings_in_file(&self.config.paths.config_file(), &normalized)?;
        let _ = self.refresh();
        let _ = self.start_bridge().await?;
        self.push_runtime_log(
            "INFO",
            "nexus_core::runtime",
            &format!(
                "Updated runtime settings (tray={}, startAtLogin={}, maxConcurrent={})",
                cfg.runtime.continue_in_tray,
                cfg.runtime.start_at_login,
                cfg.runtime.max_concurrent_runs
            ),
        );
        Ok(cfg.runtime)
    }

    pub fn get_storage_breakdown(&self) -> Result<StorageBreakdown, crate::NexusError> {
        Ok(compute_storage_breakdown(&self.config.paths))
    }

    pub fn get_backup_settings(&self) -> BackupConfig {
        self.reload().config.backup
    }

    pub fn update_backup_settings(
        &self,
        input: BackupConfig,
    ) -> Result<BackupConfig, crate::NexusError> {
        let mut normalized = input;
        normalized.retention_count = normalized.retention_count.clamp(1, 30);
        normalized.directory = normalized
            .directory
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        let cfg = update_backup_settings_in_file(&self.config.paths.config_file(), &normalized)?;
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::storage",
            &format!(
                "Updated backup settings (auto={}, frequency={}, retention={})",
                cfg.backup.auto_enabled,
                cfg.backup.frequency.as_str(),
                cfg.backup.retention_count
            ),
        );
        Ok(cfg.backup)
    }

    pub fn get_profile(&self) -> ProfileConfig {
        self.reload().config.profile
    }

    pub fn update_profile(&self, input: ProfileConfig) -> Result<ProfileConfig, crate::NexusError> {
        let profile = ProfileConfig {
            display_name: input.display_name.trim().to_owned(),
            workspace_subtitle: input.workspace_subtitle.trim().to_owned(),
            timezone: input.timezone.trim().to_owned(),
            display_currency: input.display_currency.trim().to_ascii_uppercase(),
        };
        if profile.display_name.is_empty() || profile.display_name.chars().count() > 80 {
            return Err("Display name must contain between 1 and 80 characters.".into());
        }
        if profile.workspace_subtitle.chars().count() > 120 {
            return Err("Workspace subtitle must contain at most 120 characters.".into());
        }
        if profile.timezone.is_empty()
            || profile.timezone.len() > 80
            || !profile
                .timezone
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/_+-".contains(&c))
        {
            return Err("Enter a timezone such as system, UTC, or Asia/Bangkok.".into());
        }
        if profile.display_currency.len() != 3
            || !profile
                .display_currency
                .bytes()
                .all(|c| c.is_ascii_uppercase())
        {
            return Err("Enter a three-letter currency code.".into());
        }
        let cfg = update_profile_in_file(&self.config.paths.config_file(), &profile)?;
        let _ = self.refresh();
        Ok(cfg.profile)
    }

    pub fn get_preferences(&self) -> PreferencesConfig {
        self.reload().config.preferences
    }

    pub fn update_preferences(
        &self,
        input: PreferencesConfig,
    ) -> Result<PreferencesConfig, crate::NexusError> {
        let mut normalized = input;
        normalized.scale = normalize_ui_scale(normalized.scale);
        let trimmed_shortcut = normalized.quick_bar_shortcut.trim().to_string();
        normalized.quick_bar_shortcut = if trimmed_shortcut.is_empty() {
            "CommandOrControl+Shift+Space".into()
        } else {
            trimmed_shortcut
        };
        let cfg = update_preferences_in_file(&self.config.paths.config_file(), &normalized)?;
        let _ = self.refresh();
        Ok(cfg.preferences)
    }

    pub fn list_backups(&self) -> Result<Vec<BackupInfo>, crate::NexusError> {
        let backup_cfg = self.reload().config.backup;
        run_list_backups(&self.config.paths, &backup_cfg).map_err(Into::into)
    }

    pub fn create_backup(&self) -> Result<BackupResult, crate::NexusError> {
        self.create_backup_at(None)
    }

    pub fn create_backup_at(
        &self,
        dest: Option<std::path::PathBuf>,
    ) -> Result<BackupResult, crate::NexusError> {
        let backup_cfg = self.reload().config.backup;
        let res = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            create_verified_backup(&self.config.paths, &db, dest.as_deref(), &backup_cfg)?
        };
        if dest.is_none() {
            let backups_dir = resolve_backups_dir(&self.config.paths, &backup_cfg);
            let _ = prune_old_backups(&backups_dir, backup_cfg.retention_count);
        }
        self.push_runtime_log(
            "INFO",
            "nexus_core::storage",
            &format!(
                "Created verified backup {} ({} files; auth.json excluded)",
                res.archive_path, res.files_included
            ),
        );
        Ok(res)
    }

    pub fn create_scheduled_backup(&self) -> Result<(BackupResult, usize), crate::NexusError> {
        let backup_cfg = self.reload().config.backup;
        let res = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let backup = create_verified_backup(&self.config.paths, &db, None, &backup_cfg)?;
            let _ = crate::storage::audit_repo::insert_structured_audit_log(
                &db,
                crate::storage::audit_repo::NewAuditLogEntry {
                    approval_id: None,
                    actor: "scheduler".into(),
                    action: "scheduled_backup".into(),
                    tool_name: None,
                    destination: Some(backup.archive_path.clone()),
                    project_id: None,
                    run_id: None,
                    risk_level: "low".into(),
                    outcome: "allowed".into(),
                    details_json: serde_json::json!({
                        "filesIncluded": backup.files_included,
                        "bytes": backup.bytes,
                        "excludedAuthJson": true,
                    })
                    .to_string(),
                },
            );
            backup
        };
        let backups_dir = resolve_backups_dir(&self.config.paths, &backup_cfg);
        let pruned = prune_old_backups(&backups_dir, backup_cfg.retention_count)?;
        self.push_runtime_log(
            "INFO",
            "nexus_core::storage",
            &format!(
                "Scheduled backup complete: {} (pruned {pruned} old archive(s))",
                res.archive_path
            ),
        );
        Ok((res, pruned))
    }

    pub fn inspect_backup(
        &self,
        archive_path: String,
    ) -> Result<BackupInspection, crate::NexusError> {
        run_inspect_backup(std::path::Path::new(archive_path.trim())).map_err(Into::into)
    }

    pub async fn restore_backup(
        &self,
        archive_path: String,
    ) -> Result<RestoreResult, crate::NexusError> {
        let backup_cfg = self.reload().config.backup;
        let mut res = {
            let mut db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            run_restore_backup(
                &self.config.paths,
                &mut db,
                &backup_cfg,
                std::path::Path::new(archive_path.trim()),
            )?
        };
        let _ = self.refresh();
        if let Ok(report) = self.reindex_brain().await {
            res.reindexed_chunks = report.chunks_indexed;
        }
        {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let _ = crate::storage::audit_repo::insert_structured_audit_log(
                &db,
                crate::storage::audit_repo::NewAuditLogEntry {
                    approval_id: None,
                    actor: "owner".into(),
                    action: "restore_backup".into(),
                    tool_name: None,
                    destination: Some(res.archive_path.clone()),
                    project_id: None,
                    run_id: None,
                    risk_level: "high".into(),
                    outcome: "allowed".into(),
                    details_json: serde_json::json!({
                        "filesRestored": res.files_restored,
                        "safetySnapshot": res.safety_snapshot_path,
                        "preservedAuthJson": res.preserved_auth_json,
                        "reindexedChunks": res.reindexed_chunks,
                    })
                    .to_string(),
                },
            );
            let _ = record_activity(
                &db,
                "backup_restored",
                "owner",
                "Restored local backup",
                &format!(
                    "Restored {} item(s); auth.json preserved",
                    res.files_restored
                ),
                "done",
            );
        }
        self.events.emit(RuntimeEvent::ActivityUpdated);
        Ok(res)
    }

    pub fn export_personal_data(
        &self,
        dest_path: Option<String>,
    ) -> Result<ExportPersonalDataResult, crate::NexusError> {
        let backup_cfg = self.reload().config.backup;
        let target = match dest_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(p) => std::path::PathBuf::from(p),
            None => {
                let dir = resolve_backups_dir(&self.config.paths, &backup_cfg);
                dir.join(format!("nexus-export-{}.zip", now_unix()))
            }
        };
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        run_export_personal_data(&self.config.paths, &db, &target).map_err(Into::into)
    }

    pub fn delete_all_local_data(
        &self,
        confirm_phrase: String,
    ) -> Result<DeleteLocalDataResult, crate::NexusError> {
        if confirm_phrase != DELETE_ALL_CONFIRM_PHRASE {
            return Err(format!(
                "confirmation phrase mismatch; type `{DELETE_ALL_CONFIRM_PHRASE}` exactly to proceed"
            )
            .into());
        }
        crate::config::ownership::verify(self.paths().root())?;
        let _ = self.emergency_stop_all();
        let res = {
            let mut db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            run_delete_all_local_data(&self.config.paths, &mut db, &confirm_phrase)?
        };
        let _ = self.refresh();
        self.events.emit(RuntimeEvent::ActivityUpdated);
        Ok(res)
    }

    pub fn clear_cache(&self) -> Result<CacheClearResult, crate::NexusError> {
        let res = clear_temporary_cache(&self.config.paths)?;
        self.push_runtime_log(
            "INFO",
            "nexus_core::storage",
            &format!(
                "Cleared {} temporary cache file(s) ({} bytes)",
                res.removed_files, res.freed_bytes
            ),
        );
        Ok(res)
    }

    pub fn get_system_info(&self) -> Result<SystemInfo, crate::NexusError> {
        let status = self.get_runtime_status()?;
        Ok(SystemInfo {
            app_version: crate::VERSION.to_string(),
            core_version: crate::VERSION.to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            tauri_version: "2".to_string(),
            bridge_enabled: status.bridge_enabled,
            bridge_addr: status.bridge_addr,
        })
    }

    pub async fn get_sandbox_status(&self) -> Result<SandboxStatusResponse, crate::NexusError> {
        let cfg = self.reload().config;
        let status = detect_container_engine(cfg.runtime.sandbox.engine).await;
        Ok(SandboxStatusResponse {
            config: cfg.runtime.sandbox,
            status,
        })
    }

    pub fn update_sandbox_settings(
        &self,
        input: SandboxConfig,
    ) -> Result<SandboxConfig, crate::NexusError> {
        let mut normalized = input;
        normalized.default_image = {
            let trimmed = normalized.default_image.trim();
            if trimmed.is_empty() {
                "ubuntu:24.04".into()
            } else {
                trimmed.to_string()
            }
        };
        normalized.memory_limit_mb = normalized.memory_limit_mb.clamp(256, 65536);
        normalized.cpu_limit = normalized.cpu_limit.clamp(0.25, 32.0);

        let cfg = update_sandbox_settings_in_file(&self.config.paths.config_file(), &normalized)?;
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::sandbox",
            &format!(
                "Updated container sandbox (enabled={}, engine={}, network={})",
                cfg.runtime.sandbox.enabled,
                cfg.runtime.sandbox.engine.as_str(),
                cfg.runtime.sandbox.network_mode.as_str()
            ),
        );
        Ok(cfg.runtime.sandbox)
    }

    pub fn list_remote_runtimes(&self) -> Result<Vec<RemoteRuntimeSummary>, crate::NexusError> {
        let cfg = self.reload();
        Ok(cfg
            .config
            .runtime
            .remote_servers
            .iter()
            .map(|s| summarize_remote_server(&cfg, s))
            .collect())
    }

    pub fn save_remote_runtime(
        &self,
        input: SaveRemoteRuntimeInput,
    ) -> Result<RemoteRuntimeSummary, crate::NexusError> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err("remote server name is required".into());
        }
        let url = input.url.trim().trim_end_matches('/').to_string();
        if !crate::config::locality::permitted(&url, false, false) {
            return Err("Use an HTTP(S) server URL without embedded credentials".into());
        }
        let id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(slugify_remote_id)
            .unwrap_or_else(|| slugify_remote_id(&name));

        let auth_key = format!("remote:{id}");
        let mut auth_store = AuthStore::load(&self.config.paths.auth_file())?;
        let raw_token = input
            .auth_token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let mut token_ref = input
            .auth_token_ref
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        if let Some(ref r) = token_ref {
            validate_remote_token_ref(r)?;
        }

        if input.clear_auth_token.unwrap_or(false) {
            auth_store.remove_api_key(&auth_key);
            auth_store.save(&self.config.paths.auth_file())?;
            if token_ref.as_deref() == Some(&format!("auth:{auth_key}")) {
                token_ref = None;
            }
        }

        if let Some(tok) = raw_token {
            auth_store.set_api_key(&auth_key, tok);
            auth_store.save(&self.config.paths.auth_file())?;
            token_ref = Some(format!("auth:{auth_key}"));
        }

        let cfg = self.reload();
        let existing = cfg
            .config
            .runtime
            .remote_servers
            .iter()
            .find(|s| s.id == id);

        if token_ref.is_none() && !input.clear_auth_token.unwrap_or(false) {
            token_ref = existing.and_then(|e| e.auth_token_ref.clone());
        }

        let entry = RemoteRuntimeConfig {
            id: id.clone(),
            name,
            url,
            enabled: input
                .enabled
                .unwrap_or_else(|| existing.is_none_or(|e| e.enabled)),
            tls_verify: input
                .tls_verify
                .unwrap_or_else(|| existing.is_none_or(|e| e.tls_verify)),
            auth_token_ref: token_ref,
            allow_local_lan: input
                .allow_local_lan
                .unwrap_or_else(|| existing.is_some_and(|e| e.allow_local_lan)),
        };

        let mut servers = cfg.config.runtime.remote_servers;
        if let Some(pos) = servers.iter().position(|s| s.id == id) {
            servers[pos] = entry.clone();
        } else {
            servers.push(entry.clone());
        }

        update_remote_servers_in_file(&self.config.paths.config_file(), &servers)?;
        let refreshed = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::remote",
            &format!("Saved remote runtime `{}` ({})", entry.name, entry.url),
        );
        Ok(summarize_remote_server(&refreshed.config, &entry))
    }

    pub fn delete_remote_runtime(&self, id: String) -> Result<(), crate::NexusError> {
        let trimmed = id.trim();
        let cfg = self.reload();
        let mut servers = cfg.config.runtime.remote_servers;
        let before = servers.len();
        servers.retain(|s| s.id != trimmed);
        if servers.len() == before {
            return Err(format!("remote runtime `{trimmed}` not found").into());
        }
        update_remote_servers_in_file(&self.config.paths.config_file(), &servers)?;

        let mut auth_store = AuthStore::load(&self.config.paths.auth_file())?;
        let auth_key = format!("remote:{trimmed}");
        if auth_store.api_key(&auth_key).is_some() {
            auth_store.remove_api_key(&auth_key);
            auth_store.save(&self.config.paths.auth_file())?;
        }
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::remote",
            &format!("Removed remote runtime `{trimmed}`"),
        );
        Ok(())
    }

    pub async fn test_remote_runtime(
        &self,
        id: String,
    ) -> Result<RemoteRuntimeTestResult, crate::NexusError> {
        let trimmed = id.trim();
        let cfg = self.reload();
        let server = cfg
            .config
            .runtime
            .remote_servers
            .iter()
            .find(|s| s.id == trimmed)
            .cloned()
            .ok_or_else(|| format!("remote runtime `{trimmed}` not found"))?;
        let token = cfg.resolve_remote_token(&server);
        let client = RemoteRuntimeClient::new(server, token, cfg.config.privacy)?;
        Ok(client.test_connection().await)
    }

    pub fn queue_remote_diff_approval(
        &self,
        server: &RemoteRuntimeConfig,
        diff: &RemoteDiffResponse,
    ) -> Result<ApprovalRecord, crate::NexusError> {
        let rec = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            crate::bridge::remote::queue_remote_diff_approval_in_generation(
                &db,
                server,
                diff,
                self.stop_controller.current_generation(),
            )?
        };
        self.events.emit(RuntimeEvent::ApprovalCreated(&rec));
        self.events.emit(RuntimeEvent::ActivityUpdated);
        Ok(rec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NexusPaths;
    use crate::domain::task::{TaskPriority, TaskRecord};
    use crate::scheduler::EventEmitter;
    use std::sync::Arc;

    #[derive(Default)]
    struct CaptureStop(std::sync::Mutex<Vec<String>>);
    impl EventEmitter for CaptureStop {
        fn emit(&self, event: RuntimeEvent<'_>) {
            if let RuntimeEvent::EmergencyStopped(r) = event {
                self.0.lock().unwrap().push(r.message.clone());
            }
        }
        fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn profile_defaults_and_saved_values_survive_runtime_reload() {
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let runtime = NexusRuntime::at(paths.clone(), Arc::new(CaptureStop::default())).unwrap();
        assert_eq!(runtime.get_profile(), ProfileConfig::default());
        let saved = runtime
            .update_profile(ProfileConfig {
                display_name: "  NEXUS Tester  ".into(),
                workspace_subtitle: "Verification Workspace".into(),
                timezone: "Asia/Bangkok".into(),
                display_currency: " thb ".into(),
            })
            .unwrap();
        assert_eq!(saved.display_name, "NEXUS Tester");
        assert_eq!(saved.display_currency, "THB");
        drop(runtime);
        let reopened = NexusRuntime::at(paths, Arc::new(CaptureStop::default())).unwrap();
        assert_eq!(reopened.get_profile(), saved);
    }

    #[tokio::test]
    async fn emergency_stop_cancels_active_token_and_sqlite_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let events = Arc::new(CaptureStop::default());
        let runtime = NexusRuntime::at(paths, events.clone()).unwrap();

        let child = runtime.stop_controller.child_token();
        assert!(!child.is_cancelled());

        {
            let db = runtime.db.lock().unwrap();
            db.upsert_task(&TaskRecord {
                id: "task-active".into(),
                title: "Active audit".into(),
                project_id: None,
                goal_prompt: "Audit".into(),
                assigned_agent_id: None,
                participating_agents: vec![],
                status: TaskStatus::InProgress,
                priority: TaskPriority::High,
                scheduled_at: None,
                started_at: Some(now_unix()),
                completed_at: None,
                output_artifact_path: None,
                approval_id: None,
                summary: None,
                created_at: now_unix(),
                updated_at: now_unix(),
                sprint_id: None,
                due_date: None,
                assignee_type: crate::domain::task::AssigneeType::Owner,
                assignee_id: None,
                acceptance_status: crate::domain::task::AcceptanceStatus::Pending,
                position: 0,
            })
            .unwrap();
        }

        let report = runtime.emergency_stop_all().unwrap();
        assert!(child.is_cancelled());
        assert_eq!(report.cancelled_tasks, 1);
        assert_eq!(events.0.lock().unwrap().len(), 1);

        let tasks = runtime.list_tasks().unwrap();
        assert_eq!(tasks[0].status, TaskStatus::Cancelled);

        // Fresh token issued after emergency stop is active and not pre-cancelled.
        let next_child = runtime.stop_controller.child_token();
        assert!(!next_child.is_cancelled());
    }

    #[tokio::test]
    async fn emergency_stop_fences_approvals_reconciles_sqlite_and_stops_local_and_remote_registries()
     {
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let runtime = Arc::new(NexusRuntime::at(paths, Arc::new(CaptureStop::default())).unwrap());
        assert_eq!(runtime.current_stop_generation(), 0);

        // 1. Seed active task_run (in_progress), pending approval (gen 0), and executing approval (gen 0).
        let (pending_id, executing_id) = {
            let db = runtime.db.lock().unwrap();
            db.upsert_task(&TaskRecord {
                id: "task-s14".into(),
                title: "S14 Audit".into(),
                project_id: None,
                goal_prompt: "Audit".into(),
                assigned_agent_id: None,
                participating_agents: vec![],
                status: TaskStatus::InProgress,
                priority: TaskPriority::High,
                scheduled_at: None,
                started_at: Some(now_unix()),
                completed_at: None,
                output_artifact_path: None,
                approval_id: None,
                summary: None,
                created_at: now_unix(),
                updated_at: now_unix(),
                sprint_id: None,
                due_date: None,
                assignee_type: crate::domain::task::AssigneeType::Owner,
                assignee_id: None,
                acceptance_status: crate::domain::task::AcceptanceStatus::Pending,
                position: 0,
            })
            .unwrap();
            db.upsert_task_run(&crate::domain::task::TaskRunRecord {
                id: "run-s14-active".into(),
                task_id: "task-s14".into(),
                agent_id: "sec-audit-codex".into(),
                adapter: None,
                status: TaskStatus::InProgress,
                focus_area: "security".into(),
                started_at: now_unix(),
                completed_at: None,
                exit_code: None,
                log_lines: vec!["running".into()],
                log_path: None,
                parse_warning: None,
            })
            .unwrap();

            let pending = crate::governance::approvals::queue_mcp_approval_in_generation(
                &db,
                crate::domain::approval::NewApproval {
                    origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                    source_label: None,
                    run_id: "run-s14-active".into(),
                    agent_id: "my-subscription".into(),
                    project_name: "Test".into(),
                    server_id: "google-sheets".into(),
                    tool_name: "append_rows".into(),
                    action_label: "Append rows".into(),
                    destination: "Sheet1".into(),
                    risk_level: crate::domain::approval::RiskLevel::High,
                    payload_json: "{}".into(),
                },
                serde_json::json!({"spreadsheetId":"s1","range":"A1","values":[["x"]]}),
                None,
                false,
                0,
            )
            .unwrap();

            let exec_rec = crate::governance::approvals::queue_mcp_approval_in_generation(
                &db,
                crate::domain::approval::NewApproval {
                    origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                    source_label: None,
                    run_id: "run-s14-active".into(),
                    agent_id: "my-subscription".into(),
                    project_name: "Test".into(),
                    server_id: "google-sheets".into(),
                    tool_name: "append_rows".into(),
                    action_label: "Append rows executing".into(),
                    destination: "Sheet2".into(),
                    risk_level: crate::domain::approval::RiskLevel::High,
                    payload_json: "{}".into(),
                },
                serde_json::json!({"spreadsheetId":"s2","range":"A1","values":[["y"]]}),
                None,
                false,
                0,
            )
            .unwrap();
            // Simulate claimed/executing approval in flight.
            let _claim = crate::governance::approvals::ClaimedApproval::claim(
                &db,
                exec_rec.id,
                crate::domain::approval::ApprovalDecision::ApproveOnce,
                None,
            )
            .unwrap();
            (pending.id, exec_rec.id)
        };

        // 2. Attach both a local/extra ContainerRegistry and a RemoteWorkerState unified on the same controller.
        let extra_reg = Arc::new(crate::orchestrator::sandbox::ContainerRegistry::new());
        runtime
            .stop_controller()
            .register_container_registry(&extra_reg);
        let worker_state = crate::bridge::RemoteWorkerState::new(
            crate::bridge::generate_remote_token(),
            Arc::clone(&runtime),
        );
        assert!(Arc::ptr_eq(
            &worker_state.container_registry,
            runtime.stop_controller().container_registry()
        ));

        // 3. Trigger global emergency_stop_all().
        let _report = runtime.emergency_stop_all().unwrap();
        assert_eq!(runtime.current_stop_generation(), 1);

        // 4. Verify SQLite reconciliation of in_progress task_run & executing approval.
        {
            let db = runtime.db.lock().unwrap();
            let raw_run_status: String = db
                .conn()
                .query_row(
                    "SELECT status FROM task_runs WHERE id = 'run-s14-active'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(raw_run_status, "emergency_stopped");

            let exec_row = crate::approvals::get_approval(&db, executing_id)
                .unwrap()
                .unwrap();
            assert_eq!(
                exec_row.status,
                crate::domain::approval::ApprovalStatus::EmergencyStopped
            );
        }

        // 5. Resolving the pending approval created in generation 0 must be rejected with EmergencyStopped
        // and recorded in audit_log with outcome = "emergency_stopped".
        let err = runtime
            .resolve_approval(pending_id, "approve_once".into())
            .await
            .unwrap_err();
        assert!(
            matches!(err, crate::NexusError::EmergencyStopped(_)),
            "expected EmergencyStopped, got {err:?}"
        );
        assert!(err.to_string().contains("emergency_stopped"), "{err}");

        {
            let db = runtime.db.lock().unwrap();
            let ap = crate::approvals::get_approval(&db, pending_id)
                .unwrap()
                .unwrap();
            assert_eq!(
                ap.status,
                crate::domain::approval::ApprovalStatus::EmergencyStopped
            );
            let logs = crate::approvals::recent_audit_logs(&db, 20).unwrap();
            assert!(
                logs.iter()
                    .any(|e| e.approval_id == Some(pending_id) && e.outcome == "emergency_stopped"),
                "expected emergency_stopped audit entry: {logs:?}"
            );
        }

        // 6. Service-level S-27 check: update_mcp_server_config rejects literal secret in env.
        let mcp_err = runtime
            .update_mcp_server_config(crate::services::UpdateMcpServerInput {
                server_id: "custom-s27".into(),
                label: Some("Custom".into()),
                description: None,
                enabled: true,
                mode: Some(crate::config::McpServerMode::Stdio),
                synthetic: false,
                command: Some("node".into()),
                args: vec![],
                env: std::collections::BTreeMap::from([(
                    "SERVICE_API_KEY".into(),
                    "raw-literal-secret-value".into(),
                )]),
                permissions: Default::default(),
                default_permission: crate::config::ToolPermission::Ask,
            })
            .unwrap_err();
        assert!(
            mcp_err.to_string().contains("auth.json")
                || mcp_err.to_string().contains("raw literal secret"),
            "{mcp_err}"
        );
    }
}
