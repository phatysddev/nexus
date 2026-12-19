use super::NexusRuntime;
use crate::config::{
    McpServerConfig, McpServerMode, ToolPermission, load_raw_mcp_servers,
    update_mcp_server_in_file,
};
use crate::governance::approvals::{
    ApprovalDecision, ApprovalRecord, ApprovalResolutionResult,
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
        let cfg = self.reload();
        self.google_auth
            .start_pkce_flow(&cfg.config, input)
            .await
    }

    pub async fn complete_google_oauth(
        &self,
        flow: PendingOAuthFlow,
    ) -> Result<GoogleAuthStatus, crate::NexusError> {
        let res = flow.wait_for_callback().await;
        match res {
            Ok(status) => {
                self.google_auth.mark_reauth_cleared();
                self.refresh();
                let who = status
                    .account_email
                    .as_deref()
                    .unwrap_or("Google Workspace");
                self.push_runtime_log(
                    "INFO",
                    "nexus_core::mcp::google_auth",
                    &format!("Connected Google OAuth account ({who})"),
                );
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
        let mut servers = load_raw_mcp_servers(&config_path)?;
        let mut cfg = servers
            .remove(&server_id)
            .ok_or_else(|| crate::mcp::McpError::ServerNotFound(server_id.clone()))?;
        cfg.mode = Some(mode);
        cfg.synthetic = mode == McpServerMode::Mock;
        let updated_cfg = update_mcp_server_in_file(&config_path, &server_id, &cfg)?;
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

    pub fn get_pending_approval_count(&self) -> Result<usize, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        pending_approval_count(&db).map_err(Into::into)
    }

    pub async fn resolve_approval(
        &self,
        id: i64,
        decision: String,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        self.resolve_approval_with_options(id, decision, None, None)
            .await
    }

    pub async fn resolve_approval_with_strategy(
        &self,
        id: i64,
        decision: String,
        strategy: Option<crate::orchestrator::worktree::Strategy>,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        self.resolve_approval_with_options(id, decision, strategy, None)
            .await
    }

    pub async fn resolve_approval_with_options(
        &self,
        id: i64,
        decision: String,
        strategy: Option<crate::orchestrator::worktree::Strategy>,
        scoped_config: Option<crate::domain::approval::ScopedApprovalConfigInput>,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        let parsed = ApprovalDecision::parse(&decision)?;
        let (approval_opt, is_worktree, is_cloud_image_transfer) = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let item = crate::approvals::get_approval(&db, id)?;
            let wt = item
                .as_ref()
                .is_some_and(|a| a.server_id == "worktree" && a.tool_name == "git_diff");
            let cit = item.as_ref().is_some_and(|a| {
                a.server_id == "cloud_image_transfer"
                    && a.tool_name == "transfer_reference_images"
            });
            (item, wt, cit)
        };

        let local_only = self.current_config().privacy.local_only_requests;
        let created_scope_rule = if parsed == ApprovalDecision::ApproveScoped {
            if let Some(ref approval) = approval_opt {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                let rule = crate::governance::scoped::create_scoped_rule_from_approval(
                    &db,
                    approval,
                    scoped_config.as_ref(),
                    local_only,
                )?;
                let _ = crate::storage::audit_repo::insert_structured_audit_log(
                    &db,
                    crate::storage::audit_repo::NewAuditLogEntry {
                        approval_id: Some(approval.id),
                        actor: "owner".into(),
                        action: "create_scoped_approval".into(),
                        tool_name: Some(rule.tool_name.clone()),
                        destination: Some(rule.destination_pattern.clone()),
                        project_id: rule.project_id.clone(),
                        run_id: Some(approval.run_id.clone()),
                        risk_level: approval.risk_level.as_str().into(),
                        outcome: "approved_scoped".into(),
                        details_json: serde_json::json!({
                            "scopedApprovalId": rule.id,
                            "maxUses": rule.max_uses,
                            "expiresAt": rule.expires_at,
                        })
                        .to_string(),
                    },
                );
                Some(rule)
            } else {
                None
            }
        } else {
            None
        };

        let res = if is_worktree {
            let _guard = self.tree_lock.lock().await;
            self.resolve_tree(id, parsed, strategy).await?
        } else if is_cloud_image_transfer {
            self.resolve_cloud_image_transfer_approval(id, parsed).await?
        } else {
            let mcp = self.mcp();
            self.gate.resolve(&mcp, id, parsed).await?
        };

        // Write structured audit entry for one-shot approvals and denials.
        if parsed != ApprovalDecision::ApproveScoped {
            let outcome = match parsed {
                ApprovalDecision::ApproveOnce => "approved_once",
                ApprovalDecision::Deny => "denied",
                ApprovalDecision::ApproveScoped => "approved_scoped",
            };
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let _ = crate::storage::audit_repo::insert_structured_audit_log(
                &db,
                crate::storage::audit_repo::NewAuditLogEntry {
                    approval_id: Some(res.approval.id),
                    actor: "owner".into(),
                    action: res.approval.action_label.clone(),
                    tool_name: Some(format!("{}:{}", res.approval.server_id, res.approval.tool_name)),
                    destination: Some(res.approval.destination.clone()),
                    project_id: Some(res.approval.project_name.clone()),
                    run_id: Some(res.approval.run_id.clone()),
                    risk_level: res.approval.risk_level.as_str().into(),
                    outcome: outcome.into(),
                    details_json: serde_json::json!({
                        "executed": res.executed,
                        "executionOutcome": res.execution_outcome,
                    })
                    .to_string(),
                },
            );
        }

        // Preserve scoped config fallback for legacy MCP tool lookup when no scoped_config bounds were given.
        if parsed == ApprovalDecision::ApproveScoped
            && scoped_config.is_none()
            && !is_worktree
            && !is_cloud_image_transfer
            && created_scope_rule.is_some()
        {
            let config_path = self.config.paths.config_file();
            if let Ok(mut servers) = load_raw_mcp_servers(&config_path)
                && let Some(srv) = servers.get_mut(&res.approval.server_id)
            {
                srv.permissions
                    .insert(res.approval.tool_name.clone(), ToolPermission::Allow);
                let _ = update_mcp_server_in_file(&config_path, &res.approval.server_id, srv);
            }
            let agents_dir = self.config.paths.agents_dir();
            if let Ok((reg, _)) = AgentRegistry::load_dir(&agents_dir)
                && let Ok(agent) = reg.get(&res.approval.agent_id)
            {
                let mut updated_agent = agent.clone();
                let scoped_key = format!("{}:{}", res.approval.server_id, res.approval.tool_name);
                updated_agent
                    .meta
                    .tool_permissions
                    .insert(scoped_key, ToolPermission::Allow);
                let _ = AgentRegistry::save_agent(&agents_dir, &updated_agent);
            }
        }

        // Automatically transition linked task from Blocked -> InReview when an approval resolves.
        let linked_task = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            if let Ok(Some(task)) = db.find_task_by_approval_id(id) {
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

        self.events
            .emit(RuntimeEvent::ApprovalResolved(&res.approval));
        Ok(res)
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
}
