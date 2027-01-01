//! Resolve the separately stored coding payload after an explicit owner claim.

use serde_json::{Value, json};

use super::NexusRuntime;
use crate::{
    NexusError,
    approvals::{
        ApprovalDecision, ApprovalExecution, ApprovalResolutionResult, ApprovalStatus,
        ClaimedApproval,
    },
    config::Config,
    domain::project::WorkspaceAccess,
    scheduler::RuntimeEvent,
    tools::coding::{self, CodingExecution, WriteExecution},
};
type Result<T> = std::result::Result<T, NexusError>;

impl NexusRuntime {
    pub(super) async fn resolve_coding_approval(
        &self,
        id: i64,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolutionResult> {
        let mut claim = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            ClaimedApproval::claim(&db, id, decision, None)?
        };
        let outcome = match (decision, claim.execution.take()) {
            (ApprovalDecision::Deny, _) => Ok(None),
            (ApprovalDecision::ApproveOnce, Some(ApprovalExecution::Coding(execution))) => self
                .execute_coding_approval(&claim, execution)
                .await
                .map(Some),
            _ => Err("Missing validated coding payload. Request a new approval.".into()),
        };
        let error = outcome.as_ref().err().map(ToString::to_string);
        let approval = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(outcome, Err(NexusError::EmergencyStopped(_))) {
                claim.finish_with_status(&db, ApprovalStatus::EmergencyStopped, error.as_deref())?
            } else {
                claim.finish(&db, error.as_deref())?
            }
        };
        let (execution_outcome, tool_result) = match outcome {
            Ok(Some((summary, output))) => (
                summary,
                Some(crate::mcp::McpToolCallResult {
                    server_id: approval.server_id.clone(),
                    tool_name: approval.tool_name.clone(),
                    content: vec![json!({"type": "text", "text": output.to_string()})],
                    is_error: output["timedOut"] == true
                        || output["exitCode"].as_i64().is_some_and(|code| code != 0),
                    structured: Some(output),
                }),
            ),
            Ok(None) => ("Denied by owner.".into(), None),
            Err(err) => (err.to_string(), None),
        };
        Ok(ApprovalResolutionResult {
            approval,
            executed: tool_result.is_some(),
            execution_outcome,
            tool_result,
            delivery: None,
        })
    }

    pub(super) fn check_coding_policy(
        &self,
        tool: &str,
        generation: u64,
        scoped_project: bool,
    ) -> Result<Config> {
        self.stop_controller.check_generation(generation)?;
        // Fail closed on config load errors. A queued action never carries forward permission.
        let config = Config::load(self.paths().clone())?;
        use crate::config::ToolPermission;
        if config
            .config
            .governance
            .builtin_policy(tool, ToolPermission::Allow)
            == ToolPermission::Deny
        {
            return Err("Current governance policy denies this coding action.".into());
        }
        if scoped_project {
            coding::check_scoped_not_denied(&config.config.chat, tool)?;
        } else {
            coding::check_enabled(&config.config.chat, tool)?;
        }
        Ok(config)
    }

    async fn execute_coding_approval(
        &self,
        claim: &ClaimedApproval,
        execution: CodingExecution,
    ) -> Result<(String, Value)> {
        let generation = claim.stop_generation;
        let tool = claim.record.tool_name.as_str();
        let scoped_project = match &execution {
            CodingExecution::Write(w) => w.scoped_project,
            CodingExecution::Command(c) => c.scoped_project,
        };
        let config = self.check_coding_policy(tool, generation, scoped_project)?;
        match execution {
            CodingExecution::Write(write) if tool == coding::PROJECT_WRITE => {
                let _guard = self.tree_lock.lock().await;
                let project = {
                    let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                    write.verify_project(&db)?
                };
                self.check_coding_policy(tool, generation, write.scoped_project)?;
                if write.access == WorkspaceAccess::Worktree {
                    self.stage_coding_change(&config, &project, claim, &write)
                        .await
                } else {
                    write.apply(&write.root, || {
                        self.check_coding_policy(tool, generation, write.scoped_project)?;
                        Ok(())
                    })?;
                    Ok((
                        "Approved file change written.".into(),
                        json!({"path": coding::display_path(&write.root.join(&write.relative))}),
                    ))
                }
            }
            CodingExecution::Command(command) if tool == coding::SHELL_RUN => {
                {
                    let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                    command.verify(&db)?;
                }
                let live = self.check_coding_policy(tool, generation, command.scoped_project)?;
                let mut result = command
                    .run(claim.record.id, &self.stop_controller, generation)
                    .await?;
                result["localOnly"] =
                    json!(command.local_only || live.config.privacy.is_local_only_enforced());
                let summary = if result["timedOut"] == true {
                    "Command timed out. The process tree was terminated.".into()
                } else if let Some(code) = result["exitCode"].as_i64() {
                    format!("Command finished with exit code {code}.")
                } else {
                    "Command terminated without an exit code.".into()
                };
                Ok((summary, result))
            }
            _ => Err("Coding payload does not match the approved tool.".into()),
        }
    }

    async fn stage_coding_change(
        &self,
        config: &Config,
        project: &crate::domain::project::Project,
        claim: &ClaimedApproval,
        write: &WriteExecution,
    ) -> Result<(String, Value)> {
        let run = format!("coding-{}", claim.record.id);
        crate::orchestrator::worktree::WorktreeManager::check_coding_filters(&write.root).await?;
        self.check_coding_policy(
            coding::PROJECT_WRITE,
            claim.stop_generation,
            write.scoped_project,
        )?;
        let manager = self.start_worktree(config, project, &run).await?;
        let result = async {
            // Revalidate the original target as well as the fresh checkout.
            {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                write.verify_project(&db)?;
            }
            write.apply(&manager.path, || {
                self.check_coding_policy(
                    coding::PROJECT_WRITE,
                    claim.stop_generation,
                    write.scoped_project,
                )?;
                Ok(())
            })?;
            let mut diff = manager.inspect_coding_diff(&write.relative).await?;
            manager
                .verify_coding_blob(&diff, &write.relative, write.content())
                .await?;
            // Reuse the already-redacted bounded diff, including multiline secret masking.
            let preview: Value = serde_json::from_str(&claim.record.payload_json)
                .map_err(|_| "Invalid stored coding preview.")?;
            diff.preview = preview["preview"]
                .as_str()
                .ok_or("Missing coding diff.")?
                .into();
            diff.truncated = preview["truncated"] == true;
            self.check_coding_policy(
                coding::PROJECT_WRITE,
                claim.stop_generation,
                write.scoped_project,
            )?;
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            Ok(crate::approvals::queue_worktree_review(
                &db,
                &run,
                &claim.record.agent_id,
                &project.name,
                &diff,
                claim.stop_generation,
                Some(write.review_fence()),
            )?)
        }
        .await;

        match result {
            Ok(review) => {
                self.events.emit(RuntimeEvent::ApprovalCreated(&review));
                Ok((
                    format!(
                        "Change staged on {}. Open Approval #{} to keep the local branch or apply the patch.",
                        manager.branch, review.id
                    ),
                    json!({"branch": manager.branch, "reviewApprovalId": review.id}),
                ))
            }
            Err(error) => {
                let cleaned = manager.cleanup_worktree(true).await.is_ok();
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                db.tree_status(
                    &run,
                    if cleaned { "discarded" } else { "orphaned" },
                    cleaned,
                )?;
                Err(error)
            }
        }
    }
}
