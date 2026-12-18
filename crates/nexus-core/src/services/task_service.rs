use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::NexusRuntime;
use crate::domain::task::{
    CreateTaskInput, GoalDispatchResult, PlanAndDispatchInput, TaskPriority, TaskRecord,
    TaskRunRecord, TaskStatus,
};
use crate::orchestrator::{
    PlanContext, build_execution_plan, deduplicate_and_sort_findings, default_adapter_factory,
    dispatcher::dispatch_supervised_with_config, queue_sheets_export_approval, save_audit_report,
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

impl NexusRuntime {
    pub fn list_tasks(&self) -> Result<Vec<TaskRecord>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.list_tasks().map_err(Into::into)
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

        let task = TaskRecord {
            id: new_task_id("task"),
            title,
            project_id: input.project_id.filter(|s| !s.trim().is_empty()),
            goal_prompt,
            assigned_agent_id: input.assigned_agent_id.filter(|s| !s.trim().is_empty()),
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
        let stopped_procs = self.stop_controller.process_registry().stop_runs_for_task(id);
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
        let cfg = self.reload();
        let projects = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.list_projects()?
        };
        let (reg, _) = AgentRegistry::load_dir(&cfg.paths.agents_dir())?;
        let agents: Vec<_> = reg.list().cloned().collect();

        let synthetic = input.synthetic.unwrap_or(false)
            || !agents
                .iter()
                .any(|a| a.is_enabled() && a.meta.adapter.is_some());

        let write = crate::orchestrator::planner::requests_code_change(&input.goal_prompt);
        if write && input.synthetic == Some(true) {
            return Err("Turn off synthetic fixtures to request code changes.".into());
        }
        if write && synthetic && input.synthetic != Some(true) {
            return Err("An enabled external writer is required".into());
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
            planning_model: &cfg.config.models.planning,
            synthetic,
        })
        .await?;

        let task_id = new_task_id("goal");
        let run_id = format!("{task_id}-run-1");
        let child_token = self.stop_controller.child_token();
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
            .insert(
                task_id.clone(),
                (cancel_flag.clone(), child_token.clone()),
            );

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

        self.active_task_cancels
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&task_id);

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

        let cancelled = cancel_flag.load(Ordering::Relaxed)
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
                    &participating[0],
                    &plan.project_name,
                    cancelled || all_failed,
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
            let approval =
                queue_sheets_export_approval(&self.db, &task_id, &plan.project_name, &findings)?;
            self.events.emit(RuntimeEvent::ApprovalCreated(&approval));
            Some(approval)
        } else {
            None
        };

        let final_status = if all_failed {
            TaskStatus::Failed
        } else if pending_approval.is_some() {
            TaskStatus::AwaitingApproval
        } else {
            TaskStatus::Done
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
        assert_eq!(result.task.status, TaskStatus::AwaitingApproval);

        let artifact = result.artifact_path.as_deref().unwrap();
        assert!(std::path::Path::new(artifact).is_file());

        let approval = result.pending_approval.unwrap();
        assert_eq!(approval.risk_level, RiskLevel::High);
        assert_eq!(approval.server_id, "google-sheets");
        assert_eq!(approval.tool_name, "append_rows");
    }
}
