use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};

use super::NexusRuntime;
use crate::bridge::{
    remove_bridge_info, start_bridge_server_with_stop, write_bridge_info,
};
use crate::config::{
    BudgetConfig, GovernanceConfig, RuntimeConfig, update_privacy_settings_in_file,
    update_runtime_settings_in_file,
};
use crate::domain::task::TaskStatus;
use crate::governance::limits::EmergencyStopReport;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
