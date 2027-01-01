use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::NexusRuntime;
use crate::domain::task::{
    AcceptanceStatus, AssigneeType, CreateTaskInput, GoalDispatchResult, PlanAndDispatchInput,
    SaveSprintInput, SprintRecord, TaskPriority, TaskRecord, TaskRunRecord, TaskStatus,
    UpdateTaskInput,
};
use crate::orchestrator::{
    PlanContext, build_execution_plan, deduplicate_and_sort_findings, default_adapter_factory,
    dispatcher::dispatch_supervised_with_config, save_audit_report,
    synthesizer::queue_sheets_export_in_generation,
};
use crate::scheduler::{NotificationEventKind, RuntimeEvent, record_activity};
use crate::storage::agent_store::AgentRegistry;
use crate::storage::sqlite::now_unix;

fn new_task_id(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{nanos}")
}

struct ActiveTask<'a> {
    runtime: &'a NexusRuntime,
    id: &'a str,
}

impl Drop for ActiveTask<'_> {
    fn drop(&mut self) {
        self.runtime
            .active_task_cancels
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(self.id);
    }
}

impl NexusRuntime {
    pub fn list_tasks(&self) -> Result<Vec<TaskRecord>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.list_tasks().map_err(Into::into)
    }

    pub fn list_tasks_filtered(
        &self,
        project_id: Option<String>,
        sprint_id: Option<String>,
        status: Option<String>,
    ) -> Result<Vec<TaskRecord>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.list_tasks_filtered(
            project_id.as_deref(),
            sprint_id.as_deref(),
            status.as_deref(),
        )
        .map_err(Into::into)
    }

    pub fn update_task(
        &self,
        id: String,
        input: UpdateTaskInput,
    ) -> Result<TaskRecord, crate::NexusError> {
        let updated = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.update_task_fields(id.trim(), &input)?
                .ok_or_else(|| format!("task `{id}` not found"))?
        };
        self.events.emit(RuntimeEvent::TaskUpdated(&updated));
        Ok(updated)
    }

    pub fn delete_task(&self, id: String) -> Result<(), crate::NexusError> {
        use crate::domain::approval::ApprovalStatus;

        let id = id.trim();
        {
            let active = self
                .active_task_cancels
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if active.contains_key(id) {
                return Err("Wait for the task run to finish or stop it before deleting.".into());
            }
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let task = db.get_task(id)?.ok_or("Task no longer exists.")?;
            if let Some(approval_id) = task.approval_id
                && let Some(approval) =
                    crate::storage::approval_repo::get_approval(&db, approval_id)?
                && matches!(
                    approval.status,
                    ApprovalStatus::Pending | ApprovalStatus::Executing
                )
            {
                return Err("Resolve the task's approval before deleting the task.".into());
            }
            if !db.delete_task(id)? {
                return Err("Task no longer exists.".into());
            }
        }
        self.events.emit(RuntimeEvent::TaskDeleted(id));
        Ok(())
    }

    pub fn move_task_status(
        &self,
        id: String,
        status: String,
        position: Option<i64>,
    ) -> Result<TaskRecord, crate::NexusError> {
        let parsed = TaskStatus::parse(&status);
        let updated = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.move_task_status(id.trim(), parsed, position)?
                .ok_or_else(|| format!("task `{id}` not found"))?
        };
        self.events.emit(RuntimeEvent::TaskUpdated(&updated));
        Ok(updated)
    }

    pub fn accept_task(&self, id: String) -> Result<TaskRecord, crate::NexusError> {
        let updated = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let rec = db
                .accept_task(id.trim())?
                .ok_or_else(|| format!("task `{id}` not found"))?;
            let _ = record_activity(
                &db,
                "task_accepted",
                "owner",
                &rec.title,
                "Owner accepted task deliverable",
                "done",
            );
            rec
        };
        self.events.emit(RuntimeEvent::TaskUpdated(&updated));
        self.events.emit(RuntimeEvent::ActivityUpdated);
        Ok(updated)
    }

    pub fn list_sprints(
        &self,
        project_id: Option<String>,
    ) -> Result<Vec<SprintRecord>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.list_sprints(project_id.as_deref()).map_err(Into::into)
    }

    pub fn save_sprint(&self, input: SaveSprintInput) -> Result<SprintRecord, crate::NexusError> {
        if input.name.trim().is_empty() {
            return Err("sprint name is required".into());
        }
        if input.project_id.trim().is_empty() {
            return Err("project_id is required".into());
        }
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.save_sprint(&input).map_err(Into::into)
    }

    pub fn create_task(&self, input: CreateTaskInput) -> Result<TaskRecord, crate::NexusError> {
        let title = input.title.trim().to_string();
        if title.is_empty() {
            return Err("task title is required".into());
        }
        let goal_prompt = if input.goal_prompt.trim().is_empty() {
            title.clone()
        } else {
            input.goal_prompt.trim().to_string()
        };
        let now = now_unix();
        let participating = input
            .assigned_agent_id
            .clone()
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .collect();

        let assigned_clean = input.assigned_agent_id.filter(|s| !s.trim().is_empty());
        let assignee_id = input
            .assignee_id
            .filter(|s| !s.trim().is_empty())
            .or_else(|| assigned_clean.clone());
        let assignee_type = input.assignee_type.unwrap_or(if assigned_clean.is_some() {
            AssigneeType::Agent
        } else {
            AssigneeType::Owner
        });

        let task = TaskRecord {
            id: new_task_id("task"),
            title,
            project_id: input.project_id.filter(|s| !s.trim().is_empty()),
            goal_prompt,
            assigned_agent_id: assigned_clean,
            participating_agents: participating,
            status: TaskStatus::Todo,
            priority: input.priority.unwrap_or(TaskPriority::Normal),
            scheduled_at: input.scheduled_at,
            started_at: None,
            completed_at: None,
            output_artifact_path: None,
            approval_id: None,
            summary: None,
            created_at: now,
            updated_at: now,
            sprint_id: input.sprint_id.filter(|s| !s.trim().is_empty()),
            due_date: input.due_date.filter(|s| !s.trim().is_empty()),
            assignee_type,
            assignee_id,
            acceptance_status: AcceptanceStatus::Pending,
            position: 0,
        };

        let saved = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let record = db.upsert_task(&task)?;
            let _ = record_activity(
                &db,
                "task_created",
                record.assigned_agent_id.as_deref().unwrap_or("nexus"),
                &record.title,
                "Queued in To Do",
                "todo",
            );
            record
        };
        self.events.emit(RuntimeEvent::TaskUpdated(&saved));
        self.events.emit(RuntimeEvent::ActivityUpdated);
        Ok(saved)
    }

    pub fn get_task_logs(&self, task_id: String) -> Result<Vec<TaskRunRecord>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let mut runs = db.list_task_runs(task_id.trim())?;
        for run in &mut runs {
            let candidate = self.config.paths.run_log_file(&run.id);
            if candidate.is_file() {
                run.log_path = Some(candidate.display().to_string());
            }
        }
        Ok(runs)
    }

    pub fn get_run_log_path(&self, run_id: &str) -> Result<std::path::PathBuf, crate::NexusError> {
        let trimmed = run_id.trim();
        if trimmed.is_empty() {
            return Err("run_id is required".into());
        }
        let path = self.config.paths.run_log_file(trimmed);
        if !path.is_file() {
            return Err(format!("run log for `{trimmed}` does not exist yet").into());
        }
        let logs_root = self.config.paths.run_logs_dir().canonicalize()?;
        let canonical = path.canonicalize()?;
        if !canonical.starts_with(&logs_root) {
            return Err("run log path is outside the NEXUS run logs directory".into());
        }
        Ok(canonical)
    }

    pub fn cancel_task_run(&self, task_id: String) -> Result<TaskRecord, crate::NexusError> {
        let id = task_id.trim();
        if let Some((flag, token)) = self
            .active_task_cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
        {
            flag.store(true, Ordering::Relaxed);
            token.cancel();
        }
        let stopped_procs = self
            .stop_controller
            .process_registry()
            .stop_runs_for_task(id);
        let stopped_containers = self
            .stop_controller
            .container_registry()
            .stop_containers_for_task(id);
        if stopped_procs > 0 || stopped_containers > 0 {
            self.push_runtime_log(
                "WARN",
                "nexus_core::orchestrator",
                &format!(
                    "Sent termination signal to {stopped_procs} active process tree(s) and {stopped_containers} sandbox container(s) for task {id}"
                ),
            );
        }

        let updated = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let rec = db
                .update_task_status(
                    id,
                    TaskStatus::Cancelled,
                    Some(now_unix()),
                    Some("Cancelled by user."),
                )?
                .ok_or_else(|| format!("task `{id}` not found"))?;
            let _ = record_activity(
                &db,
                "task_cancelled",
                "nexus-orchestrator",
                &rec.title,
                "Run cancelled by user",
                "cancelled",
            );
            rec
        };

        self.events.emit(RuntimeEvent::TaskUpdated(&updated));
        self.events.emit(RuntimeEvent::ActivityUpdated);
        Ok(updated)
    }

    pub async fn plan_and_dispatch_goal(
        &self,
        input: PlanAndDispatchInput,
    ) -> Result<GoalDispatchResult, crate::NexusError> {
        self.dispatch_goal_in_fence(input, None, self.stop_controller.fence())
            .await
    }

    pub(super) async fn dispatch_goal_in_fence(
        &self,
        input: PlanAndDispatchInput,
        routed_agent: Option<&str>,
        fence: crate::governance::limits::StopFence,
    ) -> Result<GoalDispatchResult, crate::NexusError> {
        let cfg = self.reload();
        self.stop_controller.check_generation(fence.generation)?;
        let projects = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.list_projects()?
        };
        let (reg, _) = AgentRegistry::load_dir(&cfg.paths.agents_dir())?;
        let agents: Vec<_> = reg
            .list()
            .filter(|a| routed_agent.is_none_or(|id| a.name == id))
            .cloned()
            .collect();
        let bound_project = if let Some(id) = routed_agent {
            let agent = reg.get(id)?;
            if crate::config::Config::load(self.paths().clone())?
                .config
                .privacy
                .is_local_only_enforced()
            {
                return Err(crate::NexusError::LocalOnlyPolicyBlocked(
                    "External agent network access cannot be verified in Local-only mode".into(),
                ));
            }
            if agent.meta.execution_runtime.unwrap_or_default()
                != crate::domain::agent::ExecutionRuntime::Local
            {
                return Err(
                    "This external agent requires its configured sandbox or remote runtime.".into(),
                );
            }
            if agent
                .meta
                .tool_permissions
                .get("filesystem:read")
                .is_some_and(|permission| *permission != crate::config::ToolPermission::Allow)
            {
                return Err(
                    "The external agent's filesystem read policy does not allow direct dispatch."
                        .into(),
                );
            }
            Some(
                projects
                    .iter()
                    .find(|p| {
                        Some(p.id.as_str()) == input.project_id.as_deref()
                            && std::path::Path::new(&p.root_path).is_dir()
                    })
                    .ok_or("Choose a registered project with an available workspace.")?,
            )
        } else {
            None
        };

        let synthetic = input.synthetic.unwrap_or(false);
        let write = crate::orchestrator::planner::requests_code_change(&input.goal_prompt);
        if write && synthetic {
            return Err("Turn off synthetic fixtures to request code changes.".into());
        }
        if !synthetic
            && !agents
                .iter()
                .any(|a| a.is_enabled() && a.meta.adapter.is_some())
        {
            return Err(crate::NexusError::Unavailable(
                "An enabled external adapter is required".into(),
            ));
        }
        let router = self.router();
        let mut plan = build_execution_plan(PlanContext {
            goal_prompt: &input.goal_prompt,
            project_id: input.project_id.as_deref(),
            projects: &projects,
            agents: &agents,
            brain: &self.brain,
            db: Some(&self.db),
            config: Some(&cfg.config),
            router: (!write).then_some(router.as_ref()),
            fallback_workspace: cfg.paths.root(),
            planning_model: cfg.config.models.planning.as_deref().unwrap_or_default(),
            synthetic,
        })
        .await?;
        if let Some(project) = bound_project {
            if plan.project_id.as_deref() != Some(project.id.as_str())
                || plan.workspace_path != project.root_path
            {
                return Err("The registered workspace is unavailable.".into());
            }
            if let Some(id) = routed_agent
                && reg
                    .get(id)?
                    .meta
                    .tool_permissions
                    .get("google-sheets:append_rows")
                    == Some(&crate::config::ToolPermission::Deny)
            {
                plan.export_to_sheets = false;
            }
            if crate::config::Config::load(self.paths().clone())?
                .config
                .privacy
                .is_local_only_enforced()
            {
                return Err(crate::NexusError::LocalOnlyPolicyBlocked(
                    "External agent network access cannot be verified in Local-only mode".into(),
                ));
            }
        }

        // There is no pre-dispatch approval payload for an external executable.
        // Fail closed instead of launching an unattended process under Manual.
        if !synthetic
            && plan.sub_tasks.iter().any(|task| {
                let level = reg
                    .get(&task.agent_id)
                    .ok()
                    .and_then(|agent| agent.meta.autonomy);
                cfg.config.governance.autonomy_level.for_agent(level)
                    == crate::config::AutonomyLevel::Manual
            })
        {
            return Err(
                "Manual autonomy blocks external process dispatch without a launch approval."
                    .into(),
            );
        }
        let task_id = new_task_id("goal");
        let run_id = format!("{task_id}-run-1");
        self.stop_controller.check_generation(fence.generation)?;
        let child_token = fence.token;
        use crate::domain::project::WorkspaceAccess;
        let worktree = if write && !synthetic {
            let project =
                crate::orchestrator::planner::select_writer(&mut plan, &projects, &agents)?;
            let m = self.start_worktree(&cfg, project, &run_id).await?;
            plan.workspace_path = m.path.to_string_lossy().into_owned();
            Some(m)
        } else {
            None
        };
        let now = now_unix();
        let participating: Vec<String> =
            plan.sub_tasks.iter().map(|s| s.agent_id.clone()).collect();

        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.active_task_cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(task_id.clone(), (cancel_flag.clone(), child_token.clone()));
        let _active_task = ActiveTask {
            runtime: self,
            id: &task_id,
        };

        let initial_task = TaskRecord {
            id: task_id.clone(),
            title: plan.title.clone(),
            project_id: plan.project_id.clone(),
            goal_prompt: plan.goal_prompt.clone(),
            assigned_agent_id: participating.first().cloned(),
            participating_agents: participating.clone(),
            status: TaskStatus::InProgress,
            priority: input.priority.unwrap_or(TaskPriority::High),
            scheduled_at: None,
            started_at: Some(now),
            completed_at: None,
            output_artifact_path: None,
            approval_id: None,
            summary: Some(format!("Dispatched {} sub-tasks", plan.sub_tasks.len())),
            created_at: now,
            updated_at: now,
            sprint_id: None,
            due_date: None,
            assignee_type: AssigneeType::Agent,
            assignee_id: participating.first().cloned(),
            acceptance_status: AcceptanceStatus::Pending,
            position: 0,
        };

        let running_task = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let rec = db.upsert_task(&initial_task)?;
            for (idx, sub) in plan.sub_tasks.iter().enumerate() {
                let sub_run_id = format!("{task_id}-run-{}", idx + 1);
                let run_log = cfg.paths.run_log_file(&sub_run_id);
                db.upsert_task_run(&TaskRunRecord {
                    id: sub_run_id,
                    task_id: task_id.clone(),
                    agent_id: sub.agent_id.clone(),
                    adapter: Some(sub.adapter),
                    status: TaskStatus::InProgress,
                    focus_area: sub.focus_area.clone(),
                    started_at: now,
                    completed_at: None,
                    exit_code: None,
                    log_lines: Vec::new(),
                    log_path: Some(run_log.display().to_string()),
                    parse_warning: None,
                })?;
            }
            rec
        };
        self.events.emit(RuntimeEvent::TaskUpdated(&running_task));

        self.push_runtime_log(
            "INFO",
            "nexus_core::orchestrator",
            &format!(
                "Dispatched goal {} ({} sub-tasks, access={})",
                task_id,
                plan.sub_tasks.len(),
                plan.workspace_access.as_str()
            ),
        );

        let dispatched = dispatch_supervised_with_config(
            &task_id,
            &plan,
            default_adapter_factory(),
            self.events.clone(),
            cancel_flag.clone(),
            (child_token, Some(self.stop_controller.clone())),
            Some(cfg.paths.run_logs_dir()),
            Some(Arc::new(cfg.config.clone())),
            synthetic,
        )
        .await;

        let mut runs = Vec::with_capacity(dispatched.len());
        let mut all_findings = Vec::new();
        for (run, findings) in dispatched {
            {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                db.upsert_task_run(&run)?;
            }
            runs.push(run);
            all_findings.extend(findings);
        }

        let cancelled = !self.stop_controller.is_generation_current(fence.generation)
            || cancel_flag.load(Ordering::Relaxed)
            || runs.iter().any(|r| r.status == TaskStatus::Cancelled);
        let all_failed = runs.is_empty() || runs.iter().all(|r| r.status == TaskStatus::Failed);
        // Serialize publication with resolution, including the task's approval ID.
        let _publication = if worktree.is_some() {
            Some(self.tree_lock.lock().await)
        } else {
            None
        };
        let local = if let Some(m) = worktree {
            let result = self
                .finish_worktree(
                    &m,
                    &run_id,
                    participating
                        .first()
                        .ok_or("No external agent ran in the worktree")?,
                    &plan.project_name,
                    cancelled || all_failed,
                    fence.generation,
                )
                .await;
            match result {
                Ok(item) => item,
                Err(e) => {
                    let failed = self
                        .db
                        .lock()
                        .unwrap_or_else(|err| err.into_inner())
                        .update_task_status(
                            &task_id,
                            TaskStatus::Failed,
                            Some(now_unix()),
                            Some("Worktree review failed. Inspect in Projects."),
                        )?;
                    if let Some(t) = failed {
                        self.events.emit(RuntimeEvent::TaskUpdated(&t));
                    }
                    return Err(e);
                }
            }
        } else {
            None
        };
        if cancelled {
            let cancelled_task = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                db.update_task_status(
                    &task_id,
                    TaskStatus::Cancelled,
                    Some(now_unix()),
                    Some("Cancelled during multi-agent execution."),
                )?
                .unwrap_or(running_task)
            };
            self.events.emit(RuntimeEvent::TaskUpdated(&cancelled_task));
            return Ok(GoalDispatchResult {
                task: cancelled_task,
                plan,
                runs,
                findings: Vec::new(),
                artifact_path: None,
                pending_approval: None,
                markdown_summary: "Goal execution was cancelled.".into(),
            });
        }

        let findings = deduplicate_and_sort_findings(all_findings);
        let (artifact_path, mut markdown_summary) = if write {
            (None, String::new())
        } else {
            let (path, report) =
                save_audit_report(&cfg.paths.artifacts_dir(), &task_id, &plan, &findings)?;
            (Some(path.display().to_string()), report)
        };

        let pending_approval = if local.is_some() {
            local
        } else if !all_failed && plan.export_to_sheets {
            self.stop_controller.check_generation(fence.generation)?;
            let approval = queue_sheets_export_in_generation(
                &self.db,
                &task_id,
                &plan.project_name,
                &findings,
                fence.generation,
            )?;
            self.events.emit(RuntimeEvent::ApprovalCreated(&approval));
            Some(approval)
        } else {
            None
        };

        let final_status = if all_failed {
            TaskStatus::Failed
        } else if pending_approval.is_some() {
            TaskStatus::Blocked
        } else {
            TaskStatus::InReview
        };

        let summary_text = if plan.workspace_access == WorkspaceAccess::Worktree {
            match &pending_approval {
                Some(a) => format!("Local code changes awaiting approval #{}", a.id),
                None if all_failed => "Writer failed. Inspect the worktree in Projects.".into(),
                None => "Completed without file changes.".into(),
            }
        } else if let Some(ref approval) = pending_approval {
            format!(
                "Found {} deduplicated issues across {} agents; Google Sheets export awaiting approval (#{})",
                findings.len(),
                runs.len(),
                approval.id
            )
        } else if all_failed {
            "All external agent sub-tasks failed.".into()
        } else {
            format!(
                "Completed with {} deduplicated findings across {} agents.",
                findings.len(),
                runs.len()
            )
        };

        if plan.workspace_access == WorkspaceAccess::Worktree {
            markdown_summary = summary_text.clone();
        }
        let completed_task = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let updated = db.upsert_task(&TaskRecord {
                id: task_id.clone(),
                title: plan.title.clone(),
                project_id: plan.project_id.clone(),
                goal_prompt: plan.goal_prompt.clone(),
                assigned_agent_id: participating.first().cloned(),
                participating_agents: participating,
                status: final_status,
                priority: initial_task.priority,
                scheduled_at: None,
                started_at: initial_task.started_at,
                completed_at: Some(now_unix()),
                output_artifact_path: artifact_path.clone(),
                approval_id: pending_approval.as_ref().map(|a| a.id),
                summary: Some(summary_text.clone()),
                created_at: initial_task.created_at,
                updated_at: now_unix(),
                sprint_id: initial_task.sprint_id.clone(),
                due_date: initial_task.due_date.clone(),
                assignee_type: initial_task.assignee_type,
                assignee_id: initial_task.assignee_id.clone(),
                acceptance_status: AcceptanceStatus::Pending,
                position: initial_task.position,
            })?;
            let _ = record_activity(
                &db,
                "goal_dispatch",
                "nexus-orchestrator",
                &updated.title,
                &summary_text,
                final_status.as_str(),
            );
            updated
        };

        self.events.emit(RuntimeEvent::TaskUpdated(&completed_task));
        if let Some(a) = &pending_approval
            && a.server_id == "worktree"
        {
            self.events.emit(RuntimeEvent::ApprovalCreated(a));
        }
        self.events.emit(RuntimeEvent::ActivityUpdated);

        if let Some(ref approval) = pending_approval {
            self.dispatch_os_notification(
                &cfg.config.notifications,
                NotificationEventKind::ApprovalRequired,
                true,
                &format!("Approval required · {}", plan.project_name),
                &approval.action_label,
            );
        } else if final_status == TaskStatus::Done {
            self.dispatch_os_notification(
                &cfg.config.notifications,
                NotificationEventKind::AgentCompleted,
                false,
                &format!("Completed · {}", plan.title),
                &summary_text,
            );
        }

        Ok(GoalDispatchResult {
            task: completed_task,
            plan,
            runs,
            findings,
            artifact_path,
            pending_approval,
            markdown_summary,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NexusPaths;
    use crate::domain::approval::RiskLevel;
    use crate::domain::project::{SaveProjectInput, WorkspaceAccess};
    use crate::scheduler::EventEmitter;

    #[derive(Default)]
    struct TestEvents;
    impl EventEmitter for TestEvents {
        fn emit(&self, _event: RuntimeEvent<'_>) {}
        fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn delete_task_rejects_an_active_execution_but_removes_a_local_task() {
        let dir = tempfile::tempdir().unwrap();
        let runtime =
            NexusRuntime::at(NexusPaths::from_root(dir.path()), Arc::new(TestEvents)).unwrap();
        let task = runtime
            .create_task(
                serde_json::from_value(serde_json::json!({
                    "title": "Deletion fixture",
                    "goalPrompt": "Local checklist"
                }))
                .unwrap(),
            )
            .unwrap();
        runtime.active_task_cancels.lock().unwrap().insert(
            task.id.clone(),
            (
                Arc::new(AtomicBool::new(false)),
                runtime.stop_controller.child_token(),
            ),
        );
        assert!(runtime.delete_task(task.id.clone()).is_err());
        assert_eq!(runtime.list_tasks().unwrap().len(), 1);

        runtime.active_task_cancels.lock().unwrap().remove(&task.id);
        runtime
            .move_task_status(task.id.clone(), "in_progress".into(), None)
            .unwrap();
        runtime.delete_task(task.id).unwrap();
        assert!(runtime.list_tasks().unwrap().is_empty());
    }

    #[tokio::test]
    async fn story2_security_audit_goal_plans_dispatches_deduplicates_and_queues_sheets_approval() {
        let dir = tempfile::tempdir().unwrap();
        let repo_dir = dir.path().join("proovexa");
        std::fs::create_dir_all(repo_dir.join(".git")).unwrap();
        std::fs::write(repo_dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

        let paths = NexusPaths::from_root(dir.path().join("nexus-cfg"));
        let runtime = NexusRuntime::at(paths.clone(), Arc::new(TestEvents)).unwrap();

        runtime
            .save_project(SaveProjectInput {
                id: Some("proovexa".into()),
                name: "Proovexa".into(),
                root_path: repo_dir.display().to_string(),
                default_access: Some(WorkspaceAccess::ReadOnly),
                permission_mode: None,
                description: Some("Test repository".into()),
                brain_doc: None,
                linked_agents: None,
                create_brain_doc: Some(true),
            })
            .unwrap();

        let result = runtime
            .plan_and_dispatch_goal(PlanAndDispatchInput {
                goal_prompt: "ช่วยทำ Security Audit ของ Proovexa แล้วส่งออกเป็น Google Sheets".into(),
                project_id: Some("proovexa".into()),
                priority: Some(TaskPriority::High),
                synthetic: Some(true),
            })
            .await
            .unwrap();

        assert_eq!(result.plan.workspace_access, WorkspaceAccess::ReadOnly);
        assert_eq!(result.plan.sub_tasks.len(), 3);
        assert_eq!(result.runs.len(), 3);
        assert!(
            result.findings.len() < 6,
            "overlapping JWT finding should deduplicate"
        );
        assert_eq!(result.findings[0].severity, "Critical");
        assert_eq!(result.task.status, TaskStatus::Blocked);

        let artifact = result.artifact_path.as_deref().unwrap();
        assert!(std::path::Path::new(artifact).is_file());

        let approval = result.pending_approval.unwrap();
        assert_eq!(approval.risk_level, RiskLevel::High);
        assert_eq!(approval.server_id, "google-sheets");
        assert_eq!(approval.tool_name, "append_rows");
    }
}
