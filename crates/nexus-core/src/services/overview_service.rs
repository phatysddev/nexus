use super::{AgenticChatRequest, NexusRuntime, err_str};
use crate::config::ScheduledJobConfig;
use crate::governance::approvals::{ApprovalRecord, list_approvals as db_list_approvals};
use crate::mcp::{NativeSyntheticTestRequest, run_native_synthetic_test};
use crate::providers::router::{ChatMessage, Tier};
use crate::scheduler::{
    ActivityRecord, JobRunRecord, NotificationEventKind, RuntimeEvent, ScheduledJobView,
    collect_scheduled_jobs, list_scheduled_job_views, recent_activity, record_activity,
    record_job_run, tasks_today_count,
};
use crate::storage::agent_store::{Agent, AgentRegistry};
use crate::storage::sqlite::now_unix;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewSummary {
    pub tasks_today: usize,
    pub agents_working: usize,
    pub pending_approvals: usize,
    pub scheduled_jobs: Vec<ScheduledJobView>,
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

        if let Some(ref ag) = agent {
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
                let mcp = snapshot.mcp.clone();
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
                match router
                    .chat_with_mcp(
                        AgenticChatRequest {
                            agent_id: Some(ag.name.clone()),
                            run_id: Some(format!("Cron #{}", started_at % 10000)),
                            project_name: Some("Scheduled Jobs".into()),
                            tier,
                            model: ag.meta.model.clone(),
                            temperature: ag.meta.temperature,
                            messages,
                            mcp_servers: ag.meta.mcp_servers.clone(),
                            tool_permissions: ag.meta.tool_permissions.clone(),
                            max_tool_calls: ag.meta.max_tool_calls.unwrap_or(8),
                            execution_budget_usd: ag.meta.execution_budget_usd,
                            background: true,
                            local_only: false,
                        },
                        &mcp,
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

    pub fn get_overview_summary(&self) -> Result<OverviewSummary, crate::NexusError> {
        let cfg = self.reload();
        let (reg, _) = AgentRegistry::load_dir(&cfg.paths.agents_dir())?;
        let agents: Vec<Agent> = reg.list().cloned().collect();

        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let tasks_today = tasks_today_count(&db)? + db.tasks_created_today_count()?;
        let pending_items = db_list_approvals(&db, Some("pending"))?;
        let pending_approvals = pending_items.len();
        let scheduled_jobs = list_scheduled_job_views(&db, &cfg.config, &agents)?;
        let recent = recent_activity(&db, 12)?;
        let active_tasks = db.active_tasks_count()?;
        let agents_working = agents.iter().filter(|a| a.is_enabled()).count().max(active_tasks);

        Ok(OverviewSummary {
            tasks_today,
            agents_working,
            pending_approvals,
            scheduled_jobs,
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
