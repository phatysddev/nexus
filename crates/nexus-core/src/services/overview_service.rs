use super::{AgenticChatRequest, NexusRuntime, err_str};
use crate::config::ScheduledJobConfig;
use crate::governance::approvals::ApprovalRecord;
use crate::mcp::{NativeSyntheticTestRequest, run_native_synthetic_test};
use crate::providers::router::{ChatMessage, Tier};
use crate::scheduler::{
    ActivityRecord, CalendarEventView, JobRunRecord, NotificationEventKind, RuntimeEvent,
    ScheduledJobView, collect_scheduled_jobs, dispatch_calendar_reminder_if_allowed,
    list_scheduled_job_views, recent_activity, record_activity, record_job_run, tasks_today_count,
};
use crate::storage::agent_store::{Agent, AgentRegistry};
use crate::storage::sqlite::now_unix;
use chrono::Timelike;
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewSummary {
    pub tasks_today: usize,
    pub agents_working: usize,
    pub pending_approvals: usize,
    pub scheduled_jobs: Vec<ScheduledJobView>,
    pub upcoming_events: Vec<CalendarEventView>,
    pub recent_activity: Vec<ActivityRecord>,
    pub pending_approval_items: Vec<ApprovalRecord>,
}

impl NexusRuntime {
    pub async fn execute_scheduled_job(
        &self,
        job: ScheduledJobConfig,
    ) -> Result<JobRunRecord, crate::NexusError> {
        let started_at = now_unix();
        let snapshot = self.refresh();
        let cfg = &snapshot.config;
        let (reg, _errs) = AgentRegistry::load_dir(&cfg.paths.agents_dir())?;
        let agent = reg.get(&job.agent_id).ok().cloned();

        let mut status = "ok".to_string();
        let summary: String;
        let mut pending_created: Vec<ApprovalRecord> = Vec::new();

        if job.id == "nexus-auto-backup" {
            match self.create_scheduled_backup() {
                Ok((backup, pruned)) => {
                    summary = format!(
                        "Scheduled backup saved ({} files, {} bytes; pruned {} old archive(s))",
                        backup.files_included, backup.bytes, pruned
                    );
                }
                Err(err) => {
                    status = "failed".into();
                    summary = err_str(err);
                }
            }
        } else if let Some(ref ag) = agent {
            let provider = ag
                .meta
                .provider
                .as_deref()
                .or_else(|| {
                    ag.meta
                        .model
                        .as_deref()
                        .and_then(|m| m.split_once('/').map(|(p, _)| p))
                })
                .unwrap_or("openai");
            let has_key = cfg.resolve_api_key(provider).is_some();

            if has_key && !ag.meta.mcp_servers.is_empty() {
                let mcp = snapshot.mcp.for_agent(ag.meta.autonomy);
                let tier = ag
                    .meta
                    .tier
                    .as_deref()
                    .and_then(Tier::parse)
                    .unwrap_or(Tier::Primary);
                let messages = vec![
                    ChatMessage::system(ag.system_prompt.clone()),
                    ChatMessage::user(job.prompt.clone()),
                ];
                let router = self.router();
                match crate::governance::origin::scope(
                    crate::governance::origin::ApprovalContext::autonomous("Scheduled job"),
                    router.chat_with_controls_in_generation(
                        AgenticChatRequest {
                            agent_id: Some(ag.name.clone()),
                            run_id: Some(format!("Cron #{}", started_at % 10000)),
                            project_name: Some("Scheduled Jobs".into()),
                            project_id: ag.meta.project_id.clone(),
                            tier,
                            model: ag.meta.model.clone(),
                            temperature: ag.meta.temperature,
                            messages,
                            mcp_servers: ag.meta.mcp_servers.clone(),
                            tool_permissions: ag.meta.tool_permissions.clone(),
                            enable_builtin_tools: false,
                            builtin_tool_policies: std::collections::BTreeMap::new(),
                            temporary: false,
                            max_tool_calls: ag.meta.max_tool_calls.unwrap_or(8),
                            execution_budget_usd: ag.meta.execution_budget_usd,
                            background: true,
                            local_only: false,
                        },
                        &mcp,
                        ag.meta.max_duration_mins,
                        &crate::governance::limits::StopSignal::default(),
                        self.stop_controller.current_generation(),
                    ),
                )
                .await
                {
                    Ok(resp) => {
                        pending_created = resp.pending_approvals;
                        summary = resp
                            .status_message
                            .unwrap_or_else(|| "Completed scheduled MCP run".into());
                        if !pending_created.is_empty() {
                            status = "awaiting_approval".into();
                        }
                    }
                    Err(err) => {
                        status = "failed".into();
                        summary = err_str(err);
                    }
                }
            } else {
                let synth = run_native_synthetic_test(NativeSyntheticTestRequest {
                    agent_name: ag.name.clone(),
                    prompt: job.prompt.clone(),
                    preferred_currency: ag.meta.preferred_currency.clone(),
                    mcp_servers: ag.meta.mcp_servers.clone(),
                    tool_permissions: ag.meta.tool_permissions.clone(),
                    max_tool_calls: ag.meta.max_tool_calls,
                    execution_budget_usd: ag.meta.execution_budget_usd,
                })
                .await;
                if synth.passed {
                    summary = format!(
                        "{} ({:.2} {}/mo)",
                        synth.status_message, synth.total_monthly_thb, synth.currency
                    );
                } else {
                    status = "failed".into();
                    summary = synth.status_message;
                }
            }
        } else {
            status = "failed".into();
            summary = format!("Agent `{}` not found in registry", job.agent_id);
        }

        let finished_at = now_unix();
        let run = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let r = record_job_run(
                &db,
                &job.id,
                &job.agent_id,
                &job.cron,
                &status,
                &summary,
                started_at,
                finished_at,
            )?;
            let _ = record_activity(
                &db,
                "scheduled_run",
                &job.agent_id,
                &job.label,
                &summary,
                &status,
            );
            r
        };

        for approval in &pending_created {
            self.events.emit(RuntimeEvent::ApprovalCreated(approval));
        }
        self.events.emit(RuntimeEvent::ActivityUpdated);

        if status == "failed" {
            self.dispatch_os_notification(
                &cfg.config.notifications,
                NotificationEventKind::AgentFailed,
                true,
                &format!("Scheduled job failed · {}", job.label),
                &summary,
            );
        } else if !pending_created.is_empty() {
            self.dispatch_os_notification(
                &cfg.config.notifications,
                NotificationEventKind::ApprovalRequired,
                true,
                &format!("Approval required · {}", job.label),
                &summary,
            );
        } else {
            self.dispatch_os_notification(
                &cfg.config.notifications,
                NotificationEventKind::AgentCompleted,
                false,
                &format!("Completed · {}", job.label),
                &summary,
            );
        }

        self.events.emit(RuntimeEvent::JobCompleted(&run));
        Ok(run)
    }

    pub async fn fetch_upcoming_calendar_events(&self) -> Vec<CalendarEventView> {
        let snapshot = self.refresh();
        let Some(cal_cfg) = snapshot.config.config.mcp_servers.get("google-calendar") else {
            return Vec::new();
        };
        let local_only = snapshot.config.config.privacy.is_local_only_enforced();
        let ready = cal_cfg.enabled
            && match cal_cfg.effective_mode() {
                crate::config::McpServerMode::Mock => true,
                crate::config::McpServerMode::LiveNative => {
                    !local_only
                        && self
                            .google_auth
                            .status()
                            .is_ok_and(|s| s.connected && !s.reauth_required)
                }
                crate::config::McpServerMode::Stdio => {
                    !local_only
                        && cal_cfg
                            .command
                            .as_deref()
                            .is_some_and(|c| !c.trim().is_empty())
                }
            };
        if !ready {
            return Vec::new();
        }
        let Ok(res) = snapshot
            .mcp
            .call_tool("google-calendar", "list_events", json!({ "maxResults": 5 }))
            .await
        else {
            return Vec::new();
        };
        let is_mock = res
            .structured
            .as_ref()
            .and_then(|s| s.get("synthetic"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let Some(events_val) = res.structured.as_ref().and_then(|s| s.get("events")) else {
            return Vec::new();
        };
        let mut events = serde_json::from_value::<Vec<CalendarEventView>>(events_val.clone())
            .unwrap_or_default();
        if is_mock {
            for ev in &mut events {
                ev.is_mock = true;
            }
        }
        events
    }

    pub async fn sync_calendar_reminders(&self) -> usize {
        let cfg = self.reload();
        let events = self.fetch_upcoming_calendar_events().await;
        if events.is_empty() {
            return 0;
        }
        let now = chrono::Local::now();
        let mut dispatched = 0usize;
        for event in &events {
            if dispatch_calendar_reminder_if_allowed(
                self.events.as_ref(),
                &cfg.config.notifications,
                event,
                now.hour(),
                now.minute(),
            ) {
                dispatched += 1;
            }
        }
        dispatched
    }

    pub async fn get_overview_summary(&self) -> Result<OverviewSummary, crate::NexusError> {
        let cfg = self.reload();
        let (reg, _) = AgentRegistry::load_dir(&cfg.paths.agents_dir())?;
        let agents: Vec<Agent> = reg.list().cloned().collect();

        let (tasks_today, pending_items, scheduled_jobs, recent, active_tasks) = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let tasks_today = tasks_today_count(&db)? + db.tasks_created_today_count()?;
            let pending_items = crate::storage::approval_repo::list_approvals_by_origin(
                &db,
                Some("pending"),
                Some(crate::domain::approval::ApprovalOrigin::Autonomous),
            )?;
            let scheduled_jobs = list_scheduled_job_views(&db, &cfg.config, &agents)?;
            let recent = recent_activity(&db, 12)?;
            let active_tasks = db.active_tasks_count()?;
            (
                tasks_today,
                pending_items,
                scheduled_jobs,
                recent,
                active_tasks,
            )
        };

        let pending_approvals = pending_items.len();
        let mut recent = recent;
        for act in &mut recent {
            if act.status == "pending" || act.status == "awaiting_approval" {
                let has_live_match = pending_items.iter().any(|p| p.agent_id == act.agent_id);
                if pending_approvals == 0 || (act.kind == "approval_required" && !has_live_match) {
                    act.status = "requested".into();
                }
            }
        }
        let agents_working = agents
            .iter()
            .filter(|a| a.is_enabled())
            .count()
            .max(active_tasks);
        let upcoming_events = self.fetch_upcoming_calendar_events().await;

        Ok(OverviewSummary {
            tasks_today,
            agents_working,
            pending_approvals,
            scheduled_jobs,
            upcoming_events,
            recent_activity: recent,
            pending_approval_items: pending_items,
        })
    }

    pub async fn run_scheduled_job_now(
        &self,
        job_id: String,
    ) -> Result<JobRunRecord, crate::NexusError> {
        let cfg = self.reload();
        let (reg, _) = AgentRegistry::load_dir(&cfg.paths.agents_dir())?;
        let agents: Vec<Agent> = reg.list().cloned().collect();
        let jobs = collect_scheduled_jobs(&cfg.config, &agents);
        let job = jobs
            .into_iter()
            .find(|j| j.id == job_id.trim())
            .ok_or_else(|| format!("scheduled job `{job_id}` not found"))?;
        self.execute_scheduled_job(job).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{NexusPaths, update_mcp_server_in_file};
    use crate::scheduler::EventEmitter;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct TestEvents(Mutex<Vec<(String, String)>>);

    impl EventEmitter for TestEvents {
        fn emit(&self, _event: RuntimeEvent<'_>) {}
        fn notify(&self, title: &str, body: &str) -> Result<(), String> {
            self.0
                .lock()
                .unwrap()
                .push((title.to_string(), body.to_string()));
            Ok(())
        }
    }

    #[tokio::test]
    async fn overview_summary_includes_upcoming_calendar_events_when_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let events = Arc::new(TestEvents::default());
        let runtime = NexusRuntime::at(paths.clone(), events).unwrap();

        // Fresh default profile uses live_native (unauthenticated -> no fake events).
        let unauth_summary = runtime.get_overview_summary().await.unwrap();
        assert!(unauth_summary.upcoming_events.is_empty());

        let mut cal = runtime
            .current_config()
            .mcp_servers
            .get("google-calendar")
            .cloned()
            .unwrap();
        cal.mode = Some(crate::config::McpServerMode::Mock);
        cal.synthetic = true;
        update_mcp_server_in_file(&paths.config_file(), "google-calendar", &cal).unwrap();

        let summary = runtime.get_overview_summary().await.unwrap();
        assert!(!summary.upcoming_events.is_empty());
        assert_eq!(summary.upcoming_events[0].source, "google-calendar");

        cal.enabled = false;
        update_mcp_server_in_file(&paths.config_file(), "google-calendar", &cal).unwrap();

        let disabled_summary = runtime.get_overview_summary().await.unwrap();
        assert!(disabled_summary.upcoming_events.is_empty());
    }
}
