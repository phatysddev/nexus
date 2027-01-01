use super::NexusRuntime;
use crate::config::{
    McpServerConfig, McpServerMode, ToolPermission, load_raw_mcp_servers,
    update_mcp_server_in_file, update_mcp_server_mode_in_file, validate_mcp_server_env,
};
use crate::governance::approvals::{
    ApprovalDecision, ApprovalDelivery, ApprovalRecord, ApprovalResolutionResult, ApprovalStatus,
    list_approvals as db_list_approvals, pending_approval_count,
};
use crate::mcp::{
    GoogleAuthStatus, GoogleOAuthCompletedEvent, McpConnectionTestResult, McpManager,
    McpServerSummary, McpTool, PendingOAuthFlow, StartGoogleOAuthInput,
};
use crate::redact::redact;
use crate::scheduler::RuntimeEvent;
use crate::storage::agent_store::AgentRegistry;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMcpServerInput {
    pub server_id: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    #[serde(default)]
    pub mode: Option<McpServerMode>,
    pub synthetic: bool,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub permissions: BTreeMap<String, ToolPermission>,
    #[serde(default)]
    pub default_permission: ToolPermission,
}

impl NexusRuntime {
    pub fn list_mcp_servers(&self) -> Result<Vec<McpServerSummary>, crate::NexusError> {
        let mgr = self.mcp();
        Ok(mgr.list_servers())
    }

    pub async fn test_mcp_connection(
        &self,
        server_id: String,
    ) -> Result<McpConnectionTestResult, crate::NexusError> {
        let mgr = self.mcp();
        Ok(mgr.test_connection(server_id.trim()).await)
    }

    pub async fn list_mcp_tools(
        &self,
        server_id: String,
    ) -> Result<Vec<McpTool>, crate::NexusError> {
        let mgr = self.mcp();
        mgr.list_tools(server_id.trim()).await.map_err(Into::into)
    }

    pub fn update_mcp_server_config(
        &self,
        input: UpdateMcpServerInput,
    ) -> Result<McpServerSummary, crate::NexusError> {
        let server_id = input.server_id.trim().to_string();
        if server_id.is_empty() {
            return Err("MCP server id cannot be empty".into());
        }

        let clean_opt = |opt: Option<String>| -> Option<String> {
            opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        };
        let clean_args: Vec<String> = input
            .args
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let clean_env: BTreeMap<String, String> = input
            .env
            .into_iter()
            .filter_map(|(k, v)| {
                let key = k.trim().to_string();
                (!key.is_empty()).then_some((key, v))
            })
            .collect();
        validate_mcp_server_env(&server_id, &clean_env)?;

        let resolved_mode = input.mode.unwrap_or(if input.synthetic {
            McpServerMode::Mock
        } else {
            McpServerMode::Stdio
        });
        let server_cfg = McpServerConfig {
            label: clean_opt(input.label),
            description: clean_opt(input.description),
            enabled: input.enabled,
            mode: Some(resolved_mode),
            synthetic: resolved_mode == McpServerMode::Mock,
            command: clean_opt(input.command),
            args: clean_args,
            env: clean_env,
            permissions: input.permissions,
            default_permission: input.default_permission,
        };

        let config_path = self.config.paths.config_file();
        let updated_cfg = update_mcp_server_in_file(&config_path, &server_id, &server_cfg)?;
        let raw =
            load_raw_mcp_servers(&config_path).unwrap_or_else(|_| updated_cfg.mcp_servers.clone());
        let mgr = McpManager::with_raw_servers(&updated_cfg, raw)
            .with_google_auth(self.google_auth.clone());
        self.refresh();

        mgr.list_servers()
            .into_iter()
            .find(|s| s.id == server_id)
            .ok_or_else(|| format!("updated MCP server `{server_id}` not found").into())
    }

    pub fn get_google_auth_status(&self) -> Result<GoogleAuthStatus, crate::NexusError> {
        self.google_auth.status()
    }

    pub async fn prepare_google_oauth(
        &self,
        input: StartGoogleOAuthInput,
    ) -> Result<PendingOAuthFlow, crate::NexusError> {
        let cfg = crate::config::Config::load(self.paths().clone())?;
        self.google_auth.start_pkce_flow(&cfg.config, input).await
    }

    pub async fn complete_google_oauth(
        &self,
        flow: PendingOAuthFlow,
    ) -> Result<GoogleAuthStatus, crate::NexusError> {
        let res = flow.wait_for_callback().await;
        match res {
            Ok(status) => {
                self.google_auth.mark_reauth_cleared();
                let promoted = promote_mock_google_servers(
                    &self.config.paths.config_file(),
                    &status.granted_scopes,
                );
                for err in promoted.errors {
                    self.push_runtime_log(
                        "WARN",
                        "nexus_core::mcp::google_auth",
                        &format!("Failed to auto-promote Google plugin: {}", redact(&err)),
                    );
                }
                self.refresh();
                let who = status
                    .account_email
                    .as_deref()
                    .unwrap_or("Google Workspace");
                if promoted.promoted.is_empty() {
                    self.push_runtime_log(
                        "INFO",
                        "nexus_core::mcp::google_auth",
                        &format!("Connected Google OAuth account ({who})"),
                    );
                } else {
                    self.push_runtime_log(
                        "INFO",
                        "nexus_core::mcp::google_auth",
                        &format!(
                            "Connected Google OAuth account ({who}); switched {} to live_native",
                            promoted.promoted.join(", ")
                        ),
                    );
                }
                let event = GoogleOAuthCompletedEvent {
                    ok: true,
                    status: status.clone(),
                    error: None,
                };
                self.events.emit(RuntimeEvent::McpOAuthCompleted(&event));
                Ok(status)
            }
            Err(err) => {
                let safe_err = redact(&err.to_string()).into_owned();
                self.push_runtime_log(
                    "WARN",
                    "nexus_core::mcp::google_auth",
                    &format!("Google OAuth flow failed: {safe_err}"),
                );
                let status = self.google_auth.status().unwrap_or_default();
                let event = GoogleOAuthCompletedEvent {
                    ok: false,
                    status,
                    error: Some(safe_err),
                };
                self.events.emit(RuntimeEvent::McpOAuthCompleted(&event));
                Err(err)
            }
        }
    }

    pub async fn disconnect_google_oauth(&self) -> Result<GoogleAuthStatus, crate::NexusError> {
        let status = self.google_auth.revoke_and_disconnect().await?;
        self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::mcp::google_auth",
            "Disconnected and revoked Google OAuth session",
        );
        let event = GoogleOAuthCompletedEvent {
            ok: true,
            status: status.clone(),
            error: None,
        };
        self.events.emit(RuntimeEvent::McpOAuthCompleted(&event));
        Ok(status)
    }

    pub fn set_plugin_mode(
        &self,
        server_id: String,
        mode: McpServerMode,
    ) -> Result<McpServerSummary, crate::NexusError> {
        let server_id = server_id.trim().to_string();
        if server_id.is_empty() {
            return Err("MCP server id cannot be empty".into());
        }
        let config_path = self.config.paths.config_file();
        let servers = load_raw_mcp_servers(&config_path)?;
        if !servers.contains_key(&server_id) {
            return Err(crate::mcp::McpError::ServerNotFound(server_id).into());
        }
        let updated_cfg = update_mcp_server_mode_in_file(&config_path, &server_id, mode)?;
        let raw =
            load_raw_mcp_servers(&config_path).unwrap_or_else(|_| updated_cfg.mcp_servers.clone());
        let mgr = McpManager::with_raw_servers(&updated_cfg, raw)
            .with_google_auth(self.google_auth.clone());
        self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::mcp",
            &format!("Switched plugin `{server_id}` mode to `{}`", mode.as_str()),
        );
        mgr.list_servers()
            .into_iter()
            .find(|s| s.id == server_id)
            .ok_or_else(|| format!("updated MCP server `{server_id}` not found").into())
    }

    pub fn list_approvals(
        &self,
        status: Option<String>,
    ) -> Result<Vec<ApprovalRecord>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db_list_approvals(&db, status.as_deref()).map_err(Into::into)
    }

    /// Lists approvals filtered by status bucket and optional origin channel.
    pub fn list_approvals_filtered(
        &self,
        status: Option<String>,
        origin: Option<crate::domain::approval::ApprovalOrigin>,
    ) -> Result<Vec<ApprovalRecord>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        crate::storage::approval_repo::list_approvals_by_origin(&db, status.as_deref(), origin)
            .map_err(Into::into)
    }

    /// Pending approvals routed to the global notification inbox (`autonomous` only).
    pub fn get_pending_autonomous_count(&self) -> Result<usize, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        crate::storage::approval_repo::pending_autonomous_count(&db).map_err(Into::into)
    }

    pub fn get_pending_approval_count(&self) -> Result<usize, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        pending_approval_count(&db).map_err(Into::into)
    }

    pub async fn resolve_approval(
        &self,
        id: i64,
        decision: String,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        Box::pin(self.resolve_approval_with_options(id, decision, None, None)).await
    }

    pub async fn resolve_approval_with_strategy(
        &self,
        id: i64,
        decision: String,
        strategy: Option<crate::orchestrator::worktree::Strategy>,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        Box::pin(self.resolve_approval_with_options(id, decision, strategy, None)).await
    }

    pub async fn resolve_approval_with_options(
        &self,
        id: i64,
        decision: String,
        strategy: Option<crate::orchestrator::worktree::Strategy>,
        scoped_config: Option<crate::domain::approval::ScopedApprovalConfigInput>,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        let parsed = ApprovalDecision::parse(&decision)?;
        let approval = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            crate::approvals::get_approval(&db, id)?
                .ok_or_else(|| format!("approval #{id} not found"))?
        };

        let started = std::time::Instant::now();
        // Secondary approvals raised while resolving (e.g. a worktree review after an
        // interactive `project_write_file`) inherit the origin of the approval being resolved.
        let origin_ctx = crate::governance::origin::ApprovalContext::from_record(
            approval.origin,
            approval.source_label.clone(),
        );
        let attempted = Box::pin(crate::governance::origin::scope(
            origin_ctx,
            Box::pin(async {
                if approval.server_id == "worktree" && approval.tool_name == "git_diff" {
                    let _guard = self.tree_lock.lock().await;
                    Box::pin(self.resolve_tree(id, parsed, strategy)).await
                } else if approval.server_id == "cloud_image_transfer"
                    && approval.tool_name == "transfer_reference_images"
                {
                    Box::pin(self.resolve_cloud_image_transfer_approval(
                        id,
                        parsed,
                        scoped_config.as_ref(),
                    ))
                    .await
                } else if approval.server_id == crate::tools::BUILTIN_SERVER_ID {
                    if crate::tools::coding::is_coding_tool(&approval.tool_name) {
                        Box::pin(self.resolve_coding_approval(id, parsed)).await
                    } else {
                        Box::pin(self.resolve_builtin_approval(id, parsed, scoped_config.as_ref()))
                            .await
                    }
                } else {
                    let (agents, _) = AgentRegistry::load_dir(&self.config.paths.agents_dir())?;
                    let agent_denies = agents.get(&approval.agent_id).is_ok_and(|agent| {
                        let key = format!("{}:{}", approval.server_id, approval.tool_name);
                        agent
                            .meta
                            .tool_permissions
                            .get(&key)
                            .or_else(|| agent.meta.tool_permissions.get(&approval.tool_name))
                            == Some(&ToolPermission::Deny)
                    });
                    // Approval execution needs a fresh policy snapshot and must fail closed on load errors.
                    let mcp = if parsed == ApprovalDecision::Deny {
                        self.mcp()
                    } else {
                        let cfg = crate::config::Config::load(self.config.paths.clone())?;
                        std::sync::Arc::new(
                            McpManager::with_raw_servers(
                                &cfg.config,
                                load_raw_mcp_servers(&cfg.paths.config_file())?,
                            )
                            .with_google_auth(self.google_auth.clone()),
                        )
                    };
                    Box::pin(self.gate.resolve_with_options(
                        &mcp,
                        id,
                        parsed,
                        scoped_config.as_ref(),
                        agent_denies,
                        Some(&self.stop_controller),
                    ))
                    .await
                }
            }),
        ))
        .await;
        let mut res = match attempted {
            Ok(result) => result,
            Err(error) => {
                let failed = {
                    let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                    crate::approvals::get_approval(&db, id)?.filter(|item| {
                        approval.status == ApprovalStatus::Pending
                            && matches!(
                                item.status,
                                ApprovalStatus::Failed | ApprovalStatus::EmergencyStopped
                            )
                    })
                };
                if let Some(failed) = failed {
                    let delivery = ApprovalDelivery::new(&failed, error.to_string());
                    if let Ok(delivery) = self.finish_approval_delivery(delivery) {
                        self.events.emit(RuntimeEvent::ApprovalResolved(&delivery));
                    }
                }
                return Err(error);
            }
        };

        {
            let mut details = serde_json::json!({ "executed": res.executed });
            if res.approval.tool_name == crate::tools::coding::SHELL_RUN
                && let Some(output) = res
                    .tool_result
                    .as_ref()
                    .and_then(|result| result.structured.as_ref())
            {
                details["exitCode"] = output["exitCode"].clone();
                details["durationMs"] = output["durationMs"].clone();
                details["timedOut"] = output["timedOut"].clone();
            }
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let _ = crate::storage::audit_repo::insert_structured_audit_log(
                &db,
                crate::storage::audit_repo::NewAuditLogEntry {
                    approval_id: Some(res.approval.id),
                    actor: "owner".into(),
                    action: res.approval.action_label.clone(),
                    tool_name: Some(format!(
                        "{}:{}",
                        res.approval.server_id, res.approval.tool_name
                    )),
                    destination: Some(res.approval.destination.clone()),
                    project_id: Some(res.approval.project_name.clone()),
                    run_id: Some(res.approval.run_id.clone()),
                    risk_level: res.approval.risk_level.as_str().into(),
                    outcome: res.approval.status.as_str().into(),
                    details_json: details.to_string(),
                },
            );
        }

        // Automatically transition linked task from Blocked -> InReview when an approval resolves.
        let linked_task = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            if res.approval.status != crate::approvals::ApprovalStatus::Failed
                && let Ok(Some(task)) = db.find_task_by_approval_id(id)
            {
                if task.status == crate::domain::task::TaskStatus::Blocked
                    || task.status == crate::domain::task::TaskStatus::AwaitingApproval
                {
                    let _ = db.move_task_status(
                        &task.id,
                        crate::domain::task::TaskStatus::InReview,
                        None,
                    );
                    db.get_task(&task.id).ok().flatten()
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(ref task) = linked_task {
            self.events.emit(RuntimeEvent::TaskUpdated(task));
        }

        let mut delivery = res.delivery.take().unwrap_or_else(|| {
            let mut delivery = ApprovalDelivery::new(&res.approval, res.execution_outcome.clone());
            if let Some(result) = res.tool_result.as_ref() {
                delivery.structured_output = result.structured.clone().or_else(|| {
                    (!result.content.is_empty()).then(|| serde_json::json!(result.content))
                });
            } else if res.executed && res.approval.server_id == "worktree" {
                let preview: serde_json::Value =
                    serde_json::from_str(&res.approval.payload_json).unwrap_or_default();
                delivery.structured_output = Some(serde_json::json!({
                    "branch": preview["branch"],
                    "files": preview["files"].as_array().map(Vec::len),
                    "insertions": preview["insertions"],
                    "deletions": preview["deletions"],
                    "strategy": strategy,
                }));
            }
            delivery
        });
        delivery.duration_ms = started.elapsed().as_millis().try_into().ok();
        delivery = self.finish_approval_delivery(delivery)?;
        self.events.emit(RuntimeEvent::ApprovalResolved(&delivery));
        res.delivery = Some(delivery);
        Ok(res)
    }

    fn finish_approval_delivery(
        &self,
        mut delivery: ApprovalDelivery,
    ) -> Result<ApprovalDelivery, crate::NexusError> {
        delivery.structured_output = delivery
            .structured_output
            .as_ref()
            .map(crate::storage::chat_repo::redact_json_value);
        let temporary_thread = self
            .temporary_approval_threads
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(id, _)| *id == delivery.approval_id)
            .map(|(_, thread)| thread.clone());
        if let Some(thread) = temporary_thread {
            if !delivery.artifacts.is_empty() {
                // Keep the existing artifact receipt available across restarts without chat metadata.
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                db.save_approval_delivery(&mut delivery)?;
            }
            let mut turns = self
                .temporary_visual_turns
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for (_, metadata) in turns.iter_mut().rev().filter(|(id, _)| id == &thread) {
                if crate::storage::chat_repo::apply_approval_delivery(
                    metadata,
                    &mut String::new(),
                    &mut delivery,
                )? {
                    break;
                }
            }
            delivery.thread_id = Some(thread);
            let mut deliveries = self
                .temporary_approval_deliveries
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if deliveries.len() >= 128 {
                deliveries.pop_front();
            }
            deliveries.push_back(delivery.clone());
        } else {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.save_approval_delivery(&mut delivery)?;
        }
        self.hydrate_approval_delivery(&mut delivery);
        Ok(delivery)
    }

    /// Durable receipts also synchronize approvals resolved by another local process.
    pub fn get_approval_deliveries(
        &self,
        ids: &[i64],
    ) -> Result<Vec<ApprovalDelivery>, crate::NexusError> {
        let mut deliveries = Vec::new();
        {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            for id in ids.iter().take(64) {
                if let Some(delivery) = self
                    .temporary_approval_deliveries
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .find(|receipt| receipt.approval_id == *id)
                    .cloned()
                {
                    deliveries.push(delivery);
                } else if self
                    .temporary_approval_threads
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .any(|(approval, _)| approval == id)
                {
                    continue;
                } else if let Some(delivery) = db.approval_delivery(*id)? {
                    deliveries.push(delivery);
                } else if let Some(record) = crate::approvals::get_approval(&db, *id)?
                    && !matches!(
                        record.status,
                        ApprovalStatus::Pending | ApprovalStatus::Executing
                    )
                    && record
                        .resolved_at
                        .is_some_and(|at| crate::db::now_unix() - at >= 5)
                {
                    let mut delivery = ApprovalDelivery::new(&record, String::new());
                    db.save_approval_delivery(&mut delivery)?;
                    deliveries.push(delivery);
                }
            }
        }
        for delivery in &mut deliveries {
            self.hydrate_approval_delivery(delivery);
        }
        Ok(deliveries)
    }

    fn hydrate_approval_delivery(&self, delivery: &mut ApprovalDelivery) {
        if delivery.artifacts.is_empty() {
            return;
        }
        let mut messages = [crate::domain::chat::PersistedChatMessage {
            id: delivery.approval_id.to_string(),
            thread_id: delivery.thread_id.clone().unwrap_or_default(),
            role: "assistant".into(),
            content: String::new(),
            metadata: serde_json::json!({"variants": delivery.artifacts}),
            created_at: 0,
        }];
        self.hydrate_message_artifacts(&mut messages);
        if let Some(variants) = messages[0].metadata["variants"].as_array() {
            for (artifact, hydrated) in delivery.artifacts.iter_mut().zip(variants) {
                artifact.image_data_url = hydrated["imageDataUrl"].as_str().map(str::to_owned);
            }
        }
    }

    pub fn list_scoped_approvals(
        &self,
        include_inactive: bool,
    ) -> Result<Vec<crate::domain::approval::ScopedApprovalRule>, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        crate::storage::scoped_approval_repo::list_scoped_approvals(&db, include_inactive)
            .map_err(Into::into)
    }

    pub fn revoke_scoped_approval(
        &self,
        id: String,
    ) -> Result<crate::domain::approval::ScopedApprovalRule, crate::NexusError> {
        let trimmed = id.trim();
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let rule = crate::storage::scoped_approval_repo::revoke_scoped_approval_row(&db, trimmed)?
            .ok_or_else(|| format!("scoped approval `{trimmed}` not found"))?;
        let _ = crate::storage::audit_repo::insert_structured_audit_log(
            &db,
            crate::storage::audit_repo::NewAuditLogEntry {
                approval_id: rule.created_from_approval_id,
                actor: "owner".into(),
                action: "revoke_scoped_approval".into(),
                tool_name: Some(rule.tool_name.clone()),
                destination: Some(rule.destination_pattern.clone()),
                project_id: rule.project_id.clone(),
                run_id: None,
                risk_level: "medium".into(),
                outcome: "revoked".into(),
                details_json: serde_json::json!({
                    "scopedApprovalId": rule.id,
                    "usesCount": rule.uses_count,
                })
                .to_string(),
            },
        );
        Ok(rule)
    }

    pub fn revoke_all_scoped_approvals(&self) -> Result<usize, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let count = crate::storage::scoped_approval_repo::revoke_all_scoped_approvals_rows(&db)?;
        let _ = crate::storage::audit_repo::insert_structured_audit_log(
            &db,
            crate::storage::audit_repo::NewAuditLogEntry {
                approval_id: None,
                actor: "owner".into(),
                action: "revoke_all_scoped_approvals".into(),
                tool_name: None,
                destination: Some("*".into()),
                project_id: None,
                run_id: None,
                risk_level: "high".into(),
                outcome: "revoked".into(),
                details_json: serde_json::json!({ "revokedCount": count }).to_string(),
            },
        );
        Ok(count)
    }

    pub fn query_audit_log(
        &self,
        query: crate::domain::approval::AuditLogQuery,
    ) -> Result<crate::domain::approval::AuditLogPage, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        crate::storage::audit_repo::query_audit_log(&db, &query).map_err(Into::into)
    }

    pub fn export_audit_log(
        &self,
        query: crate::domain::approval::AuditLogQuery,
        format: String,
    ) -> Result<String, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        crate::storage::audit_repo::export_audit_log(&db, &query, &format).map_err(Into::into)
    }

    async fn resolve_builtin_approval(
        &self,
        id: i64,
        decision: ApprovalDecision,
        scoped_config: Option<&crate::domain::approval::ScopedApprovalConfigInput>,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        let claimed = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            crate::governance::approvals::ClaimedApproval::claim(&db, id, decision, scoped_config)?
        };
        if decision == ApprovalDecision::Deny {
            let approval = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                claimed.finish(&db, None)?
            };
            return Ok(ApprovalResolutionResult {
                approval,
                executed: false,
                execution_outcome: "Denied by owner.".into(),
                tool_result: None,
                delivery: None,
            });
        }
        if self
            .stop_controller
            .check_generation(claimed.stop_generation)
            .is_err()
        {
            let approval = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                claimed.finish_with_status(
                    &db,
                    ApprovalStatus::EmergencyStopped,
                    Some("emergency_stopped"),
                )?
            };
            return Ok(ApprovalResolutionResult {
                approval,
                executed: false,
                execution_outcome: "Cancelled by Emergency Stop.".into(),
                tool_result: None,
                delivery: None,
            });
        }

        let Some(crate::governance::approvals::ApprovalExecution::Builtin {
            arguments,
            local_only,
            ..
        }) = claimed.execution.clone()
        else {
            let approval = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                claimed.finish(&db, Some("missing executable built-in tool arguments"))?
            };
            return Ok(ApprovalResolutionResult {
                approval,
                executed: false,
                execution_outcome: "Missing executable built-in tool arguments.".into(),
                tool_result: None,
                delivery: None,
            });
        };

        let cfg = crate::config::Config::load(self.paths().clone())?;
        let tool_name = claimed.record.tool_name.clone();
        if cfg
            .config
            .governance
            .builtin_policy(&tool_name, ToolPermission::Allow)
            == ToolPermission::Deny
            || cfg
                .config
                .chat
                .builtin_tool_policies
                .get(&tool_name)
                .copied()
                == Some(ToolPermission::Deny)
        {
            let approval = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                claimed.finish(&db, Some("blocked by deny policy"))?
            };
            return Ok(ApprovalResolutionResult {
                approval,
                executed: false,
                execution_outcome: format!("Built-in tool `{tool_name}` is now denied by policy."),
                tool_result: None,
                delivery: None,
            });
        }

        let live_local_only = local_only || cfg.config.privacy.is_local_only_enforced();
        let router = self.router();
        let mcp = self.mcp();
        let ctx = crate::tools::BuiltinToolContext {
            db: &self.db,
            brain: &self.brain,
            brain_index_events: Some((
                self.events.as_ref(),
                self.brain_watcher_running
                    .load(std::sync::atomic::Ordering::Relaxed),
            )),
            events: Some(self.events.as_ref()),
            router: &router,
            mcp: &mcp,
            paths: self.paths(),
            config: &cfg,
            local_only: live_local_only,
            temporary: false,
            thread_id: None,
            user_prompt: None,
            explicit_source_artifact_id: None,
            recent_artifacts: &[],
            run_id: Some(&claimed.record.run_id),
            stop_generation: claimed.stop_generation,
            scoped_project: None,
            stop_controller: Some(&self.stop_controller),
        };
        match crate::tools::execute_builtin_tool(&ctx, &tool_name, &arguments).await {
            Ok(out) => {
                if let Some(ref task) = out.created_task {
                    self.events.emit(RuntimeEvent::TaskUpdated(task));
                }
                let approval = {
                    let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                    claimed.finish(&db, None)?
                };
                let mut delivery = ApprovalDelivery::new(&approval, out.summary.clone());
                delivery.structured_output = Some(out.payload.clone());
                if let Some(img) = out.generated_image {
                    delivery.model = Some(redact(&img.image_model).into_owned());
                    delivery.enhanced_prompt = img
                        .enhanced_prompt
                        .as_deref()
                        .map(|p| redact(p).into_owned());
                    delivery.execution_cost_usd = Some(img.cost_usd);
                    delivery.edited_from =
                        img.edited_from.as_deref().map(|n| redact(n).into_owned());
                    delivery
                        .artifacts
                        .push(crate::domain::approval::ApprovalArtifact {
                            artifact_id: img.artifact_id,
                            parent_artifact_id: img.parent_artifact_id,
                            variant_index: 0,
                            file_path: img.artifact_path,
                            width: None,
                            height: None,
                            exif_stripped: img.exif_stripped,
                            cost_usd: img.cost_usd,
                            image_data_url: None,
                        });
                }
                Ok(ApprovalResolutionResult {
                    approval,
                    executed: true,
                    execution_outcome: out.summary,
                    tool_result: Some(crate::mcp::McpToolCallResult {
                        server_id: crate::tools::BUILTIN_SERVER_ID.to_string(),
                        tool_name,
                        content: vec![serde_json::json!({
                            "type": "text",
                            "text": out.payload.to_string(),
                        })],
                        structured: Some(out.payload),
                        is_error: false,
                    }),
                    delivery: Some(delivery),
                })
            }
            Err(crate::tools::BuiltinToolError::LocalOnly(msg)) => {
                let safe_err = redact(&msg).into_owned();
                let approval = {
                    let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                    claimed.finish(&db, Some(&safe_err))?
                };
                let _ = approval;
                Err(crate::NexusError::LocalOnlyPolicyBlocked(safe_err))
            }
            Err(
                crate::tools::BuiltinToolError::Message(err)
                | crate::tools::BuiltinToolError::InvalidArguments(err),
            ) => {
                let safe_err = redact(&err).into_owned();
                let approval = {
                    let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                    claimed.finish(&db, Some(&safe_err))?
                };
                Ok(ApprovalResolutionResult {
                    approval,
                    executed: false,
                    execution_outcome: safe_err,
                    tool_result: None,
                    delivery: None,
                })
            }
        }
    }
}

#[derive(Default)]
struct PromoteOutcome {
    promoted: Vec<String>,
    errors: Vec<String>,
}

fn scopes_cover_service(granted_scopes: &[String], server_id: &str) -> bool {
    if granted_scopes.is_empty() {
        return true;
    }
    let needle = match server_id {
        "gmail" => "gmail",
        "google-sheets" => "spreadsheets",
        "google-drive" => "drive",
        "google-calendar" => "calendar",
        _ => return false,
    };
    granted_scopes.iter().any(|s| s.contains(needle))
}

fn promote_mock_google_servers(
    config_path: &std::path::Path,
    granted_scopes: &[String],
) -> PromoteOutcome {
    let mut outcome = PromoteOutcome::default();
    let servers = match load_raw_mcp_servers(config_path) {
        Ok(s) => s,
        Err(e) => {
            outcome.errors.push(e.to_string());
            return outcome;
        }
    };
    for server_id in ["gmail", "google-sheets", "google-drive", "google-calendar"] {
        let Some(cfg) = servers.get(server_id) else {
            continue;
        };
        if !cfg.enabled || cfg.effective_mode() != McpServerMode::Mock {
            continue;
        }
        if !scopes_cover_service(granted_scopes, server_id) {
            continue;
        }
        match update_mcp_server_mode_in_file(config_path, server_id, McpServerMode::LiveNative) {
            Ok(_) => outcome.promoted.push(server_id.to_string()),
            Err(e) => outcome.errors.push(format!("{server_id}: {e}")),
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::{
        ApprovalStatus, NewApproval, RiskLevel, ScopedApprovalConfigInput, build_approval_payload,
        classify_tool_approval, queue_mcp_approval,
    };
    use crate::config::NexusPaths;
    use crate::governance::scoped::ScopedEvalRequest;
    use crate::mcp::{GoogleAuthManager, McpError};
    use crate::scheduler::EventEmitter;
    use serde_json::json;
    use std::sync::Arc;

    struct Events;

    impl EventEmitter for Events {
        fn emit(&self, _: RuntimeEvent<'_>) {}
        fn notify(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn mcp_scope_preserves_permissions_and_preflight_failures_do_not_consume() {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let rt = NexusRuntime::at(paths.clone(), Arc::new(Events)).unwrap();
        update_mcp_server_mode_in_file(&paths.config_file(), "google-sheets", McpServerMode::Mock)
            .unwrap();
        rt.refresh();
        let agent = "my-subscription";
        std::fs::write(
            paths.agents_dir().join("my-subscription.md"),
            "---\nname: my-subscription\ndescription: Subscription tracker.\nkind: native\nmcp_servers:\n  - google-sheets\ntool_permissions:\n  google-sheets:append_rows: ask\n---\nTrack subscriptions.",
        )
        .unwrap();
        let server = "google-sheets";
        let tool = "append_rows";
        let args = json!({"spreadsheetId": "sheet-123", "range": "A1", "values": [["one"]]});
        let (action, destination, _) = classify_tool_approval(server, tool, &args);
        let approval = queue_mcp_approval(
            &rt.db.lock().unwrap(),
            NewApproval {
                origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                source_label: None,
                run_id: "run-1".into(),
                agent_id: agent.into(),
                project_name: "Audit".into(),
                server_id: server.into(),
                tool_name: tool.into(),
                action_label: action.clone(),
                destination: destination.clone(),
                risk_level: RiskLevel::High,
                payload_json: build_approval_payload(server, tool, &args),
            },
            args.clone(),
            Some("audit-project".into()),
            false,
        )
        .unwrap();

        rt.persist_chat_message(
            false,
            crate::storage::chat_repo::NewChatMessage {
                thread_id: "mcp-chat",
                role: "assistant",
                content: "Sheets export awaiting approval",
                metadata: &json!({"pendingApprovals": [approval]}),
                agent_id: Some(agent),
                model_id: None,
                title_hint: None,
                project_id: None,
                now: crate::db::now_unix(),
            },
        );
        let config_path = paths.config_file();
        let agent_path = paths.agents_dir().join("my-subscription.md");
        let config_before = std::fs::read(&config_path).unwrap();
        let agent_before = std::fs::read(&agent_path).unwrap();
        let resolved = rt
            .resolve_approval_with_options(
                approval.id,
                "approve_scoped".into(),
                None,
                Some(ScopedApprovalConfigInput {
                    max_uses: Some(1),
                    ..Default::default()
                }),
            )
            .await
            .unwrap();
        assert_eq!(resolved.approval.status, ApprovalStatus::ApprovedScoped);
        let delivery = resolved.delivery.unwrap();
        assert_eq!(delivery.thread_id.as_deref(), Some("mcp-chat"));
        assert!(delivery.structured_output.is_some());
        let thread = rt.get_chat_thread("mcp-chat".into()).unwrap().unwrap();
        assert_eq!(
            thread.messages[0].metadata["approvalOutcomes"][0]["status"],
            "approved_scoped"
        );
        assert_eq!(std::fs::read(config_path).unwrap(), config_before);
        assert_eq!(std::fs::read(agent_path).unwrap(), agent_before);

        let request = ScopedEvalRequest {
            agent_id: agent,
            project_id: Some("audit-project"),
            server_id: server,
            tool_name: tool,
            action_label: &action,
            destination: &destination,
            risk_level: RiskLevel::High,
            effective_policy: ToolPermission::Ask,
            local_only: false,
            is_cloud_action: false,
            run_id: Some("run-2"),
        };
        let mcp = rt.mcp();
        let mut cfg = rt.current_config();
        cfg.mcp_servers
            .get_mut(server)
            .unwrap()
            .permissions
            .insert(tool.into(), ToolPermission::Deny);
        let denying_mcp = McpManager::from_config(&cfg);
        let call = mcp
            .authorize_scoped(&rt.db.lock().unwrap(), request.clone(), &args)
            .unwrap()
            .unwrap();
        assert!(matches!(
            denying_mcp.call_scoped_tool(call, &rt.db).await,
            Err(McpError::PermissionDenied { .. })
        ));
        assert_eq!(rt.list_scoped_approvals(false).unwrap()[0].uses_count, 0);

        let sheets = cfg.mcp_servers.get_mut(server).unwrap();
        sheets.mode = Some(McpServerMode::LiveNative);
        sheets.permissions.insert(tool.into(), ToolPermission::Ask);
        let auth = Arc::new(GoogleAuthManager::new(paths.auth_file()));
        let live_mcp = McpManager::from_config(&cfg).with_google_auth(auth);
        let invalid_args =
            json!({"spreadsheetId": "sheet-123", "range": "A1", "values": "invalid"});
        let call = live_mcp
            .authorize_scoped(&rt.db.lock().unwrap(), request.clone(), &invalid_args)
            .unwrap()
            .unwrap();
        assert!(matches!(
            live_mcp.call_scoped_tool(call, &rt.db).await,
            Err(McpError::InvalidConfig(_))
        ));
        assert_eq!(rt.list_scoped_approvals(false).unwrap()[0].uses_count, 0);

        let call = mcp
            .authorize_scoped(&rt.db.lock().unwrap(), request.clone(), &args)
            .unwrap()
            .unwrap();
        assert!(!mcp.call_scoped_tool(call, &rt.db).await.unwrap().is_error);
        assert!(
            mcp.authorize_scoped(&rt.db.lock().unwrap(), request, &args)
                .unwrap()
                .is_none()
        );
    }
    #[tokio::test]
    async fn privacy_change_blocks_live_tools_and_pending_approval() {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let rt = NexusRuntime::at(paths.clone(), Arc::new(Events)).unwrap();
        let agent = "my-subscription";
        std::fs::write(
            paths.agents_dir().join("my-subscription.md"),
            "---\nname: my-subscription\ndescription: Subscription tracker.\nkind: native\nmcp_servers:\n  - google-sheets\ntool_permissions:\n  google-sheets:append_rows: ask\n---\nTrack subscriptions.",
        )
        .unwrap();
        let server = "google-sheets";
        let tool = "append_rows";
        let args = json!({"spreadsheetId": "sheet-123", "range": "A1", "values": [["one"]]});
        let (action, destination, _) = classify_tool_approval(server, tool, &args);
        let approval = queue_mcp_approval(
            &rt.db.lock().unwrap(),
            NewApproval {
                origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                source_label: None,
                run_id: "run-1".into(),
                agent_id: agent.into(),
                project_name: "Audit".into(),
                server_id: server.into(),
                tool_name: tool.into(),
                action_label: action.clone(),
                destination: destination.clone(),
                risk_level: RiskLevel::High,
                payload_json: build_approval_payload(server, tool, &args),
            },
            args.clone(),
            Some("audit-project".into()),
            false,
        )
        .unwrap();

        let mut cfg = rt.current_config();
        let mut mock_cfg = cfg.clone();
        mock_cfg.mcp_servers.get_mut(server).unwrap().mode = Some(McpServerMode::Mock);
        mock_cfg.mcp_servers.get_mut(server).unwrap().synthetic = true;
        let auth = Arc::new(GoogleAuthManager::new(paths.auth_file()));
        let mock_mgr = McpManager::from_config(&mock_cfg).with_google_auth(auth.clone());
        cfg.mcp_servers.get_mut(server).unwrap().mode = Some(McpServerMode::LiveNative);
        let stale = McpManager::from_config(&cfg).with_google_auth(auth.clone());
        assert!(stale.is_cloud_action(server));
        assert!(rt.mcp().is_cloud_action(server));
        assert!(!mock_mgr.is_cloud_action(server));
        assert!(matches!(
            stale
                .call_tool_with_privacy(server, tool, args.clone(), true)
                .await,
            Err(McpError::LocalOnly)
        ));
        cfg.privacy.local_only_requests = true;
        std::fs::write(paths.config_file(), serde_json::to_vec(&cfg).unwrap()).unwrap();
        assert!(matches!(
            stale.call_tool(server, tool, args.clone()).await,
            Err(crate::NexusError::LocalOnlyPolicyBlocked(_))
        ));
        let live = crate::mcp::google_live::GoogleLiveClient::new(auth);
        assert!(matches!(
            live.call_tool(server, tool, &args).await,
            Err(crate::NexusError::LocalOnlyPolicyBlocked(_))
        ));
        let outcome = rt
            .resolve_approval(approval.id, "approve_once".into())
            .await;
        assert!(
            matches!(outcome, Err(crate::NexusError::LocalOnlyPolicyBlocked(_))),
            "{outcome:?}"
        );
    }

    #[test]
    fn promote_mock_google_servers_respects_enabled_mode_and_scopes() {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let rt = NexusRuntime::at(paths.clone(), Arc::new(Events)).unwrap();
        let config_path = paths.config_file();

        // Set Google Workspace servers to legacy mock mode before testing promotion.
        for id in ["gmail", "google-sheets", "google-calendar"] {
            let mut srv = rt.current_config().mcp_servers[id].clone();
            srv.mode = Some(McpServerMode::Mock);
            srv.synthetic = true;
            update_mcp_server_in_file(&config_path, id, &srv).unwrap();
        }
        // Disable google-calendar and switch google-drive to stdio so neither is promoted.
        let mut cal = rt.current_config().mcp_servers["google-calendar"].clone();
        cal.enabled = false;
        cal.mode = Some(McpServerMode::Mock);
        cal.synthetic = true;
        update_mcp_server_in_file(&config_path, "google-calendar", &cal).unwrap();
        let mut drive = rt.current_config().mcp_servers["google-drive"].clone();
        drive.mode = Some(McpServerMode::Stdio);
        drive.synthetic = false;
        drive.command = Some("custom-drive-mcp".into());
        update_mcp_server_in_file(&config_path, "google-drive", &drive).unwrap();

        let granted = vec![
            "https://www.googleapis.com/auth/gmail.readonly".to_string(),
            "https://www.googleapis.com/auth/calendar.events".to_string(),
        ];
        let outcome = promote_mock_google_servers(&config_path, &granted);
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        assert_eq!(outcome.promoted, vec!["gmail".to_string()]);

        let after = load_raw_mcp_servers(&config_path).unwrap();
        assert_eq!(after["gmail"].effective_mode(), McpServerMode::LiveNative);
        assert_eq!(after["google-sheets"].effective_mode(), McpServerMode::Mock);
        assert_eq!(after["google-drive"].effective_mode(), McpServerMode::Stdio);
        assert_eq!(
            after["google-calendar"].effective_mode(),
            McpServerMode::Mock
        );
        assert!(!after["google-calendar"].enabled);
    }

    #[test]
    fn resolve_approval_futures_stay_small_for_windows_stack() {
        let dir = tempfile::TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        let rt = NexusRuntime::at(paths, Arc::new(Events)).unwrap();

        let fut_basic = rt.resolve_approval(1, "deny".into());
        let fut_strategy = rt.resolve_approval_with_strategy(1, "deny".into(), None);
        let fut_options = rt.resolve_approval_with_options(1, "deny".into(), None, None);

        let max_bytes = 16 * 1024;
        assert!(
            std::mem::size_of_val(&fut_basic) < max_bytes,
            "resolve_approval future too large: {} bytes",
            std::mem::size_of_val(&fut_basic)
        );
        assert!(
            std::mem::size_of_val(&fut_strategy) < max_bytes,
            "resolve_approval_with_strategy future too large: {} bytes",
            std::mem::size_of_val(&fut_strategy)
        );
        assert!(
            std::mem::size_of_val(&fut_options) < max_bytes,
            "resolve_approval_with_options future too large: {} bytes",
            std::mem::size_of_val(&fut_options)
        );
    }
}
