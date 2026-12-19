use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};

use super::NexusRuntime;
use crate::bridge::{
    RemoteDiffResponse, RemoteRuntimeClient, RemoteRuntimeTestResult, remove_bridge_info,
    start_bridge_server_with_stop, write_bridge_info,
};
use crate::config::{
    AuthStore, BudgetConfig, GovernanceConfig, RemoteRuntimeConfig, RuntimeConfig, SandboxConfig,
    update_privacy_settings_in_file, update_remote_servers_in_file,
    update_runtime_settings_in_file, update_sandbox_settings_in_file, validate_remote_token_ref,
};
use crate::domain::approval::ApprovalRecord;
use crate::domain::task::TaskStatus;
use crate::governance::limits::EmergencyStopReport;
use crate::orchestrator::sandbox::{ContainerEngineStatus, detect_container_engine};
use crate::redact::mask_key_prefix;
use crate::scheduler::{RuntimeEvent, record_activity};
use crate::storage::maintenance::{
    BackupResult, CacheClearResult, StorageBreakdown, clear_temporary_cache,
    compute_storage_breakdown, create_backup_zip,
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
    pub allow_in_local_only: bool,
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
    pub allow_in_local_only: Option<bool>,
}

fn slugify_remote_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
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
        allow_in_local_only: server.allow_in_local_only,
        has_token,
        masked_token,
    }
}

impl NexusRuntime {
    pub async fn start_bridge(self: &std::sync::Arc<Self>) -> Result<Option<String>, crate::NexusError> {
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

    pub async fn restart_bridge(self: &std::sync::Arc<Self>) -> Result<RuntimeStatus, crate::NexusError> {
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

        let killed_processes = self.stop_controller.trigger_emergency_stop();
        let now = now_unix();
        let mut cancelled_tasks = 0usize;
        let mut updated_tasks = Vec::new();

        {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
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
                "Emergency Stop triggered: cancelled {cancelled_tasks} task(s), terminated {killed_processes} process(es)."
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
                        "cancelledTasks": cancelled_tasks,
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

    pub fn create_backup(&self) -> Result<BackupResult, crate::NexusError> {
        let res = create_backup_zip(&self.config.paths)?;
        self.push_runtime_log(
            "INFO",
            "nexus_core::storage",
            &format!(
                "Created local backup {} ({} files; auth.json excluded)",
                res.archive_path, res.files_included
            ),
        );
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

        let cfg = update_sandbox_settings_in_file(
            &self.config.paths.config_file(),
            &normalized,
        )?;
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
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return Err("remote server URL must start with http:// or https://".into());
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
            enabled: input.enabled.unwrap_or_else(|| existing.is_none_or(|e| e.enabled)),
            tls_verify: input
                .tls_verify
                .unwrap_or_else(|| existing.is_none_or(|e| e.tls_verify)),
            auth_token_ref: token_ref,
            allow_in_local_only: input
                .allow_in_local_only
                .unwrap_or_else(|| existing.is_some_and(|e| e.allow_in_local_only)),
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
            crate::bridge::queue_remote_diff_approval(&db, server, diff)?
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
}
