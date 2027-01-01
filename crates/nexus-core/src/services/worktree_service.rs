use super::NexusRuntime;
use crate::{
    approvals::*,
    db::{DbError, now_unix},
    domain::task::TaskStatus,
    orchestrator::worktree::{Diff, Strategy, WorktreeManager},
    scheduler::{RuntimeEvent, record_activity},
    storage::worktree_repo::WorktreeRecord,
};
type Result<T> = std::result::Result<T, crate::NexusError>;
impl NexusRuntime {
    pub(super) async fn start_worktree(
        &self,
        cfg: &crate::config::Config,
        project: &crate::domain::project::Project,
        run_id: &str,
    ) -> Result<WorktreeManager> {
        let root = cfg.paths.worktrees_dir(&cfg.config.orchestrator);
        let m = crate::orchestrator::worktree::WorktreeManager::create_worktree(
            &root,
            &project.id,
            project.root_path.as_ref(),
            run_id,
            "HEAD",
        )
        .await?;
        let tracked = self
            .db
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .track_tree(run_id, &project.id, &m);
        if let Err(e) = tracked {
            m.cleanup_worktree(true).await?;
            return Err(e.into());
        }

        Ok(m)
    }
    pub(super) async fn finish_worktree(
        &self,
        m: &WorktreeManager,
        run_id: &str,
        agent: &str,
        project: &str,
        interrupted: bool,
        stop_generation: u64,
    ) -> Result<Option<ApprovalRecord>> {
        let result = async {
            if interrupted {
                return Ok(None);
            }
            self.stop_controller.check_generation(stop_generation)?;
            let d = m.inspect_diff().await?;
            self.stop_controller.check_generation(stop_generation)?;
            if d.files.is_empty() {
                m.cleanup_worktree(true).await?;
                self.db
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .tree_status(run_id, "discarded", true)?;
                return Ok(None);
            }
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            Ok::<_, crate::NexusError>(Some(crate::approvals::queue_diff_in_generation(
                &db,
                run_id,
                agent,
                project,
                &d,
                stop_generation,
            )?))
        }
        .await;
        if interrupted || result.is_err() {
            self.db
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .tree_status(run_id, "orphaned", false)?;
        }

        result
    }
    pub fn list_worktrees(&self) -> Result<Vec<WorktreeRecord>> {
        Ok(self
            .db
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .open_worktrees()?)
    }
    fn tree(&self, run: &str) -> Result<WorktreeRecord> {
        self.db
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_open_worktree(run)?
            .ok_or("Worktree unavailable".into())
    }
    pub async fn get_worktree_diff(&self, run: &str) -> Result<Diff> {
        let _guard = self.tree_lock.lock().await;
        let r = self.tree(run)?;
        if r.status == "active" {
            return Err("Wait for execution to finish".into());
        }
        r.manager.inspect_diff().await
    }
    pub async fn cleanup_worktree(&self, run: &str) -> Result<()> {
        let _guard = self.tree_lock.lock().await;
        let r = self.tree(run)?;
        if r.status == "active" {
            return Err("Stop the task before cleanup".into());
        }
        if let Some(id) = r.approval_id
            && r.status != "applied"
            && r.status != "discarded"
        {
            self.resolve_tree(id, ApprovalDecision::Deny, None).await?;
        } else {
            r.manager.cleanup_worktree(r.status != "applied").await?;
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let status = if r.status == "applied" {
                "applied"
            } else {
                "discarded"
            };
            db.tree_status(run, status, true)?;
            record_activity(&db, "worktree", "nexus", "Worktree cleanup", run, status)?;
        }
        Ok(())
    }
    pub(super) async fn resolve_tree(
        &self,
        id: i64,
        decision: ApprovalDecision,
        strategy: Option<Strategy>,
    ) -> Result<ApprovalResolutionResult> {
        let item = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            get_approval(&db, id)?.ok_or("Unknown approval")?
        };
        let r = self.tree(&item.run_id)?;
        if item.status != ApprovalStatus::Pending
            || r.approval_id != Some(id)
            || decision == ApprovalDecision::ApproveScoped
        {
            return Err("Invalid worktree approval".into());
        }
        let applied = decision == ApprovalDecision::ApproveOnce;
        let status = if applied { "applied" } else { "discarded" };
        let expected_gen = item.stop_generation;
        if applied {
            if let Err(err) = self.stop_controller.check_generation(expected_gen) {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                crate::approvals::mark_approval_emergency_stopped(&db, id, &err.to_string())?;
                let _ = record_audit_log(
                    &db,
                    Some(id),
                    &item.agent_id,
                    "worktree:git_diff",
                    "emergency_stopped",
                    &err.to_string(),
                );
                let _ = crate::storage::audit_repo::insert_structured_audit_log(
                    &db,
                    crate::storage::audit_repo::NewAuditLogEntry {
                        approval_id: Some(id),
                        actor: "owner".into(),
                        action: item.action_label.clone(),
                        tool_name: Some("worktree:git_diff".into()),
                        destination: Some(item.destination.clone()),
                        project_id: Some(item.project_name.clone()),
                        run_id: Some(item.run_id.clone()),
                        risk_level: item.risk_level.as_str().into(),
                        outcome: "emergency_stopped".into(),
                        details_json: serde_json::json!({
                            "approvalStopGeneration": expected_gen,
                            "currentStopGeneration": self.stop_controller.current_generation(),
                        })
                        .to_string(),
                    },
                );
                return Err(err);
            }
            if item
                .run_id
                .strip_prefix("coding-")
                .is_some_and(|id| id.parse::<i64>().is_ok())
            {
                self.check_coding_policy(crate::tools::coding::PROJECT_WRITE, expected_gen, false)?;
                WorktreeManager::check_coding_filters(&r.manager.path).await?;
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                let (project, root) =
                    crate::tools::project_fs::resolve_project_root(&db, &r.project_id)?;
                if root != r.manager.repo
                    || project.default_access != crate::domain::project::WorkspaceAccess::Worktree
                {
                    return Err(
                        "Project root or access changed. Request a new coding approval.".into(),
                    );
                }
                if strategy == Some(Strategy::ApplyPatch) {
                    coding_review_fence(&db, id)?.check(&root)?;
                }
            }
            let d: Diff =
                serde_json::from_str(&item.payload_json).map_err(|_| "Invalid preview")?;
            // Final stop-generation check immediately before mutating the user's checkout.
            self.stop_controller.check_generation(expected_gen)?;
            r.manager
                .apply_worktree(&d, strategy.ok_or("Choose a worktree strategy")?)
                .await?;
        }
        let cleanup = r
            .manager
            .cleanup_worktree(strategy != Some(Strategy::KeepBranch) || !applied)
            .await;
        if !applied && let Err(e) = cleanup {
            return Err(e);
        }
        let (approval, task) = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let tx = db.conn().unchecked_transaction().map_err(DbError::from)?;
            db.tree_status(&r.run_id, status, cleanup.is_ok())?;
            let approval = mark_approval_resolved(&db, id, decision.target_status())?;
            record_activity(
                &db,
                "worktree",
                &item.agent_id,
                &item.destination,
                &format!("{} {status} {strategy:?}", item.run_id),
                status,
            )?;
            record_audit_log(
                &db,
                Some(id),
                &item.agent_id,
                "git_diff",
                status,
                &item.destination,
            )?;
            let task = db.update_task_status(
                r.run_id.trim_end_matches("-run-1"),
                if applied {
                    TaskStatus::Done
                } else {
                    TaskStatus::Cancelled
                },
                Some(now_unix()),
                Some(&format!("Local changes {status}")),
            )?;
            tx.commit().map_err(DbError::from)?;
            (approval, task)
        };
        if let Some(t) = task {
            self.events.emit(RuntimeEvent::TaskUpdated(&t));
        }
        Ok(ApprovalResolutionResult {
            approval,
            executed: applied,
            execution_outcome: if cleanup.is_ok() {
                format!("Changes {status}")
            } else {
                "Applied. Retry cleanup in Projects.".into()
            },
            tool_result: None,
            delivery: None,
        })
    }
}

#[cfg(test)]
#[path = "worktree_tests.rs"]
mod worktree_tests;
