use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use crate::config::ToolPermission;
use crate::domain::approval::{
    ApprovalRecord, RiskLevel, ScopedApprovalConfigInput, ScopedApprovalRule,
};
use crate::storage::audit_repo::{NewAuditLogEntry, insert_structured_audit_log};
use crate::storage::scoped_approval_repo::{
    consume_scoped_approval_use, find_active_candidates, generate_rule_id, now_iso_utc,
};
use crate::storage::sqlite::{Database, DbError};

/// Context evaluated against active `scoped_approvals` rules before halting an `ask` action.
#[derive(Debug, Clone)]
pub struct ScopedEvalRequest<'a> {
    pub agent_id: &'a str,
    pub project_id: Option<&'a str>,
    pub server_id: &'a str,
    pub tool_name: &'a str,
    pub action_label: &'a str,
    pub destination: &'a str,
    pub risk_level: RiskLevel,
    pub effective_policy: ToolPermission,
    pub local_only: bool,
    pub is_cloud_action: bool,
    pub run_id: Option<&'a str>,
}

const FORBIDDEN_SCOPED_TOKENS: &[&str] = &[
    "delete_project_files",
    "delete project files",
    "filesystem:delete",
    "delete_file",
    "send_email",
    "delete_email",
    "git_push",
    "git:push",
    "git push",
];

/// Returns `Some(reason)` if a tool/action is hard-forbidden from ever being satisfied
/// or persisted by a scoped approval rule.
pub fn scoped_guardrail_reason(
    effective_policy: ToolPermission,
    server_id: &str,
    tool_name: &str,
    action_label: &str,
    local_only: bool,
    is_cloud_action: bool,
) -> Option<&'static str> {
    if effective_policy == ToolPermission::Deny {
        return Some("scoped approvals cannot override an explicit deny policy");
    }
    if server_id == "builtin" && crate::tools::coding::is_coding_tool(tool_name) {
        return Some("coding tools require approval for each action");
    }
    if local_only && is_cloud_action {
        return Some("scoped approvals cannot bypass localOnlyRequests privacy policy");
    }
    let combined = format!(
        "{} {} {} {}:{}",
        server_id.to_ascii_lowercase(),
        tool_name.to_ascii_lowercase(),
        action_label.to_ascii_lowercase(),
        server_id.to_ascii_lowercase(),
        tool_name.to_ascii_lowercase(),
    );
    for token in FORBIDDEN_SCOPED_TOKENS {
        if combined.contains(token) {
            return Some("this high-impact action is permanently excluded from scoped approvals");
        }
    }
    None
}

/// Destination identifiers are case-sensitive and must match in full.
pub fn destination_matches(pattern: &str, actual: &str) -> bool {
    !pattern.trim().is_empty() && !pattern.contains(['*', '?']) && pattern == actual
}

/// Bind the human-readable destination to structured MCP arguments. Sheets permits
/// new cell values at the same spreadsheet and range. Other tools require exact args.
pub(crate) fn mcp_scope_target(server: &str, tool: &str, args: &Value) -> String {
    let mut target = args.clone();
    if server == "google-sheets"
        && matches!(tool, "append_rows" | "update_sheet")
        && let Some(object) = target.as_object_mut()
    {
        object.remove("values");
    }
    // Canonicalize object keys, including nested arguments, before computing the identity.
    target.sort_all_objects();
    crate::storage::brain_index::sha256_hex(&target.to_string())
}

pub(crate) struct ScopedUse<'a> {
    rule_id: String,
    request: ScopedEvalRequest<'a>,
}

impl ScopedUse<'_> {
    pub(crate) fn id(&self) -> &str {
        &self.rule_id
    }

    /// Called after policy and transport preflight, at the dispatch boundary.
    pub(crate) fn consume(self, db: &Database) -> Result<bool, DbError> {
        let Some(rule) = consume_scoped_approval_use(db, &self.rule_id)? else {
            return Ok(false);
        };
        let req = self.request;
        let _ = insert_structured_audit_log(
            db,
            NewAuditLogEntry {
                approval_id: rule.created_from_approval_id,
                actor: format!("scoped_rule:{}", rule.id),
                action: req.action_label.to_string(),
                tool_name: Some(rule.tool_name),
                destination: Some(req.destination.to_string()),
                project_id: req.project_id.map(str::to_string),
                run_id: req.run_id.map(str::to_string),
                risk_level: req.risk_level.as_str().to_string(),
                outcome: "approved_scoped".into(),
                details_json: json!({
                    "scopedApprovalId": rule.id,
                    "agentId": req.agent_id,
                    "usesCount": rule.uses_count,
                    "maxUses": rule.max_uses,
                    "stillActive": rule.active,
                })
                .to_string(),
            },
        );
        Ok(true)
    }
}

pub(crate) fn evaluate_scoped_approval<'a>(
    db: &Database,
    req: ScopedEvalRequest<'a>,
    target_key: &str,
) -> Result<Option<ScopedUse<'a>>, DbError> {
    if scoped_guardrail_reason(
        req.effective_policy,
        req.server_id,
        req.tool_name,
        req.action_label,
        req.local_only,
        req.is_cloud_action,
    )
    .is_some()
    {
        return Ok(None);
    }
    let tool = format!("{}:{}", req.server_id, req.tool_name);
    let matched = find_active_candidates(db, req.agent_id, &tool, target_key)?
        .into_iter()
        .find(|rule| {
            rule.project_id.as_deref() == req.project_id
                && rule.action_kind == req.action_label
                && destination_matches(&rule.destination_pattern, req.destination)
        });
    Ok(matched.map(|rule| ScopedUse {
        rule_id: rule.id,
        request: req,
    }))
}

pub(crate) fn build_scoped_rule(
    approval: &ApprovalRecord,
    project_id: Option<&str>,
    config: Option<&ScopedApprovalConfigInput>,
) -> Result<ScopedApprovalRule, String> {
    if approval.server_id == "worktree" {
        return Err("Worktree approvals require an individual decision".into());
    }
    if let Some(reason) = scoped_guardrail_reason(
        ToolPermission::Ask,
        &approval.server_id,
        &approval.tool_name,
        &approval.action_label,
        false,
        false,
    ) {
        return Err(reason.into());
    }

    let tool_name = format!("{}:{}", approval.server_id, approval.tool_name);
    let config =
        config.ok_or("A scoped approval requires a positive maxUses or future expiresAt")?;
    for (field, requested, actual) in [
        (
            "agentId",
            config.agent_id.as_deref(),
            Some(approval.agent_id.as_str()),
        ),
        ("projectId", config.project_id.as_deref(), project_id),
        (
            "toolName",
            config.tool_name.as_deref(),
            Some(tool_name.as_str()),
        ),
        (
            "actionKind",
            config.action_kind.as_deref(),
            Some(approval.action_label.as_str()),
        ),
        (
            "destinationPattern",
            config.destination_pattern.as_deref(),
            Some(approval.destination.as_str()),
        ),
    ] {
        if requested.is_some() && requested != actual {
            return Err(format!(
                "Scoped approval {field} must match the pending approval"
            ));
        }
    }
    if !destination_matches(&approval.destination, &approval.destination) {
        return Err("A scoped approval requires a nonempty exact destination".into());
    }
    if config.max_uses.is_some_and(|count| count <= 0) {
        return Err("Scoped approval maxUses must be positive".into());
    }
    let expires_at = config
        .expires_at
        .as_deref()
        .map(|raw| {
            let expires = DateTime::parse_from_rfc3339(raw)
                .map_err(|_| "Scoped approval expiresAt must be an RFC3339 timestamp")?
                .with_timezone(&Utc);
            if expires <= Utc::now() {
                return Err("Scoped approval expiresAt must be in the future");
            }
            Ok(expires.to_rfc3339())
        })
        .transpose()?;
    if config.max_uses.is_none() && expires_at.is_none() {
        return Err("A scoped approval requires a positive maxUses or future expiresAt".into());
    }

    Ok(ScopedApprovalRule {
        id: generate_rule_id(),
        agent_id: approval.agent_id.clone(),
        project_id: project_id.map(str::to_string),
        tool_name,
        action_kind: approval.action_label.clone(),
        destination_pattern: approval.destination.clone(),
        max_uses: config.max_uses,
        uses_count: 0,
        expires_at,
        active: false,
        created_at: now_iso_utc(),
        revoked_at: None,
        created_from_approval_id: Some(approval.id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::{
        ApprovalDecision, ApprovalStatus, ClaimedApproval, NewApproval, get_approval,
        queue_mcp_approval,
    };
    use crate::storage::scoped_approval_repo::{get_scoped_approval, list_scoped_approvals};
    use tempfile::TempDir;

    fn pending(db: &Database) -> ApprovalRecord {
        let args = json!({"spreadsheetId": "sheet-123", "range": "A1", "values": [["first"]]});
        queue_mcp_approval(
            db,
            NewApproval {
                origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                source_label: None,
                agent_id: "audit-agent".into(),
                project_name: "audit".into(),
                run_id: "run-1".into(),
                server_id: "google-sheets".into(),
                tool_name: "append_rows".into(),
                action_label: "Append rows".into(),
                destination: "sheet-123".into(),
                risk_level: RiskLevel::High,
                payload_json: "{}".into(),
            },
            args,
            Some("audit".into()),
            false,
        )
        .unwrap()
    }

    fn request(destination: &str) -> ScopedEvalRequest<'_> {
        ScopedEvalRequest {
            agent_id: "audit-agent",
            project_id: Some("audit"),
            server_id: "google-sheets",
            tool_name: "append_rows",
            action_label: "Append rows",
            destination,
            risk_level: RiskLevel::High,
            effective_policy: ToolPermission::Ask,
            local_only: false,
            is_cloud_action: true,
            run_id: Some("run-2"),
        }
    }

    #[test]
    fn scope_rejects_unbounded_requests_and_overrides_without_persisting_a_grant() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("scope.sqlite")).unwrap();
        let approval = pending(&db);
        let bounded = ScopedApprovalConfigInput {
            max_uses: Some(1),
            ..Default::default()
        };
        for input in [
            ScopedApprovalConfigInput::default(),
            ScopedApprovalConfigInput {
                max_uses: Some(0),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                max_uses: Some(-1),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                agent_id: Some("other".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                project_id: Some("*".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                tool_name: Some("google-sheets:update_sheet".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                action_kind: Some("other".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                destination_pattern: Some("sheet-1234".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                destination_pattern: Some("sheet-*".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                destination_pattern: Some("*".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                destination_pattern: Some("".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                expires_at: Some("2000-01-01T00:00:00Z".into()),
                ..bounded.clone()
            },
            ScopedApprovalConfigInput {
                expires_at: Some("invalid".into()),
                ..bounded.clone()
            },
        ] {
            assert!(
                ClaimedApproval::claim(
                    &db,
                    approval.id,
                    ApprovalDecision::ApproveScoped,
                    Some(&input)
                )
                .is_err()
            );
            assert!(list_scoped_approvals(&db, true).unwrap().is_empty());
            assert_eq!(
                get_approval(&db, approval.id).unwrap().unwrap().status,
                ApprovalStatus::Pending
            );
        }

        let claim = ClaimedApproval::claim(
            &db,
            approval.id,
            ApprovalDecision::ApproveScoped,
            Some(&bounded),
        )
        .unwrap();
        assert!(list_scoped_approvals(&db, false).unwrap().is_empty());
        assert!(
            ClaimedApproval::claim(
                &db,
                approval.id,
                ApprovalDecision::ApproveScoped,
                Some(&bounded)
            )
            .is_err()
        );
        assert_eq!(list_scoped_approvals(&db, true).unwrap().len(), 1);
        claim
            .finish(&db, Some("Provider failed with sk-sensitive-placeholder"))
            .unwrap();
        assert!(list_scoped_approvals(&db, true).unwrap().is_empty());
        let failed = get_approval(&db, approval.id).unwrap().unwrap();
        assert_eq!(failed.status, ApprovalStatus::Failed);
        assert_eq!(
            failed.execution_error.as_deref(),
            Some("Provider failed with [REDACTED]")
        );
        assert!(
            ClaimedApproval::claim(
                &db,
                approval.id,
                ApprovalDecision::ApproveScoped,
                Some(&bounded)
            )
            .is_err()
        );
    }

    #[test]
    fn exact_scope_and_atomic_expiration_recheck() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("scope.sqlite")).unwrap();
        let approval = pending(&db);
        let scope = ScopedApprovalConfigInput {
            expires_at: Some((Utc::now() + chrono::Duration::days(1)).to_rfc3339()),
            ..Default::default()
        };
        ClaimedApproval::claim(
            &db,
            approval.id,
            ApprovalDecision::ApproveScoped,
            Some(&scope),
        )
        .unwrap()
        .finish(&db, None)
        .unwrap();

        let target = mcp_scope_target(
            "google-sheets",
            "append_rows",
            &json!({
                "range": "A1", "spreadsheetId": "sheet-123", "values": [["second"]]
            }),
        );
        for destination in ["sheet-1234", "Sheet-123", "", "*"] {
            assert!(
                evaluate_scoped_approval(&db, request(destination), &target)
                    .unwrap()
                    .is_none()
            );
        }
        for req in [
            ScopedEvalRequest {
                project_id: None,
                ..request("sheet-123")
            },
            ScopedEvalRequest {
                agent_id: "other",
                ..request("sheet-123")
            },
            ScopedEvalRequest {
                tool_name: "update_sheet",
                ..request("sheet-123")
            },
            ScopedEvalRequest {
                effective_policy: ToolPermission::Deny,
                ..request("sheet-123")
            },
            ScopedEvalRequest {
                local_only: true,
                ..request("sheet-123")
            },
        ] {
            assert!(
                evaluate_scoped_approval(&db, req, &target)
                    .unwrap()
                    .is_none()
            );
        }
        for (server, tool) in [
            ("gmail", "send_email"),
            ("gmail", "delete_email"),
            ("git", "push"),
            ("filesystem", "delete_file"),
        ] {
            assert!(
                scoped_guardrail_reason(ToolPermission::Ask, server, tool, "", false, false)
                    .is_some()
            );
        }
        let handle = evaluate_scoped_approval(&db, request("sheet-123"), &target)
            .unwrap()
            .unwrap();
        let id = handle.id().to_string();
        db.conn()
            .execute(
                "UPDATE scoped_approvals SET expires_at = '2000-01-01T00:00:00Z' WHERE id = ?1",
                [&id],
            )
            .unwrap();
        assert!(!handle.consume(&db).unwrap());
        assert_eq!(
            get_scoped_approval(&db, &id).unwrap().unwrap().uses_count,
            0
        );
        assert!(list_scoped_approvals(&db, false).unwrap().is_empty());
        assert!(
            evaluate_scoped_approval(&db, request("sheet-123"), &target)
                .unwrap()
                .is_none()
        );
    }
}
