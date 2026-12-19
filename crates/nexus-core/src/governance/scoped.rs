use chrono::{DateTime, Utc};
use serde_json::json;

use crate::config::ToolPermission;
use crate::domain::approval::{
    ApprovalRecord, RiskLevel, ScopedApprovalConfigInput, ScopedApprovalRule,
};
use crate::storage::audit_repo::{NewAuditLogEntry, insert_structured_audit_log};
use crate::storage::scoped_approval_repo::{
    consume_scoped_approval_use, find_active_candidates, generate_rule_id, insert_scoped_approval,
    now_iso_utc,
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

/// Result of evaluating a pending `ask` action against scoped approval rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopedEvalOutcome {
    Matched(Box<ScopedApprovalRule>),
    NoMatch,
    BlockedByGuardrail(&'static str),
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

/// Matches a destination string against a scoped rule pattern (`*`, exact, or prefix `foo*`).
pub fn destination_matches(pattern: &str, actual: &str) -> bool {
    let p = pattern.trim().to_ascii_lowercase();
    let a = actual.trim().to_ascii_lowercase();
    if p.is_empty() || p == "*" {
        return true;
    }
    if let Some(prefix) = p.strip_suffix('*') {
        return a.starts_with(prefix);
    }
    a == p || a.contains(&p)
}

fn is_expired(expires_at: Option<&str>, now: DateTime<Utc>) -> bool {
    let Some(raw) = expires_at.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc) <= now)
        .unwrap_or(true)
}

fn matches_project(rule_project: Option<&str>, req_project: Option<&str>) -> bool {
    match rule_project.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("*") => true,
        Some(want) => req_project
            .map(|p| p.trim().eq_ignore_ascii_case(want))
            .unwrap_or(false),
    }
}

/// Checks active, non-expired scoped rules with remaining uses and atomically consumes one use
/// if a matching rule is found. Records an `approved_scoped` audit log entry on match.
pub fn evaluate_and_consume_scoped_approval(
    db: &Database,
    req: &ScopedEvalRequest<'_>,
) -> Result<ScopedEvalOutcome, DbError> {
    if let Some(reason) = scoped_guardrail_reason(
        req.effective_policy,
        req.server_id,
        req.tool_name,
        req.action_label,
        req.local_only,
        req.is_cloud_action,
    ) {
        return Ok(ScopedEvalOutcome::BlockedByGuardrail(reason));
    }

    let now = Utc::now();
    let scoped_tool = format!("{}:{}", req.server_id, req.tool_name);
    let mut candidates = find_active_candidates(db, req.agent_id, &scoped_tool)?;
    if scoped_tool != req.tool_name {
        candidates.extend(find_active_candidates(db, req.agent_id, req.tool_name)?);
    }

    for rule in candidates {
        if !rule.active || is_expired(rule.expires_at.as_deref(), now) {
            continue;
        }
        if !matches_project(rule.project_id.as_deref(), req.project_id) {
            continue;
        }
        if !destination_matches(&rule.destination_pattern, req.destination) {
            continue;
        }
        if let Some(updated) = consume_scoped_approval_use(db, &rule.id)? {
            let _ = insert_structured_audit_log(
                db,
                NewAuditLogEntry {
                    approval_id: rule.created_from_approval_id,
                    actor: format!("scoped_rule:{}", updated.id),
                    action: req.action_label.to_string(),
                    tool_name: Some(scoped_tool),
                    destination: Some(req.destination.to_string()),
                    project_id: req.project_id.map(str::to_string),
                    run_id: req.run_id.map(str::to_string),
                    risk_level: req.risk_level.as_str().to_string(),
                    outcome: "approved_scoped".to_string(),
                    details_json: json!({
                        "scopedApprovalId": updated.id,
                        "agentId": req.agent_id,
                        "usesCount": updated.uses_count,
                        "maxUses": updated.max_uses,
                        "stillActive": updated.active,
                    })
                    .to_string(),
                },
            );
            return Ok(ScopedEvalOutcome::Matched(Box::new(updated)));
        }
    }

    Ok(ScopedEvalOutcome::NoMatch)
}

/// Validates guardrails and persists a new `scoped_approvals` rule created from a pending approval.
pub fn create_scoped_rule_from_approval(
    db: &Database,
    approval: &ApprovalRecord,
    config: Option<&ScopedApprovalConfigInput>,
    local_only: bool,
) -> Result<ScopedApprovalRule, String> {
    let is_cloud = approval.server_id == "cloud_image_transfer";
    if let Some(reason) = scoped_guardrail_reason(
        ToolPermission::Ask,
        &approval.server_id,
        &approval.tool_name,
        &approval.action_label,
        local_only,
        is_cloud,
    ) {
        return Err(reason.to_string());
    }

    let agent_id = config
        .and_then(|c| c.agent_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&approval.agent_id)
        .to_string();
    let project_id = config
        .and_then(|c| c.project_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let default_tool = format!("{}:{}", approval.server_id, approval.tool_name);
    let tool_name = config
        .and_then(|c| c.tool_name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&default_tool)
        .to_string();
    let action_kind = config
        .and_then(|c| c.action_kind.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&approval.action_label)
        .to_string();
    let destination_pattern = config
        .and_then(|c| c.destination_pattern.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&approval.destination)
        .to_string();
    let max_uses = config.and_then(|c| c.max_uses).filter(|&n| n > 0);
    let expires_at = config
        .and_then(|c| c.expires_at.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let rule = ScopedApprovalRule {
        id: generate_rule_id(),
        agent_id,
        project_id,
        tool_name,
        action_kind,
        destination_pattern,
        max_uses,
        uses_count: 0,
        expires_at,
        active: true,
        created_at: now_iso_utc(),
        revoked_at: None,
        created_from_approval_id: Some(approval.id),
    };

    insert_scoped_approval(db, &rule).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::audit_repo::query_audit_log;
    use crate::storage::scoped_approval_repo::revoke_scoped_approval_row;
    use crate::domain::approval::AuditLogQuery;
    use chrono::Duration;

    fn sample_rule(id: &str, max_uses: Option<i64>, expires_at: Option<String>) -> ScopedApprovalRule {
        ScopedApprovalRule {
            id: id.into(),
            agent_id: "sec-audit-codex".into(),
            project_id: Some("proovexa".into()),
            tool_name: "google-sheets:append_rows".into(),
            action_kind: "Export findings".into(),
            destination_pattern: "sheet-proovexa-*".into(),
            max_uses,
            uses_count: 0,
            expires_at,
            active: true,
            created_at: now_iso_utc(),
            revoked_at: None,
            created_from_approval_id: Some(42),
        }
    }

    fn sample_req<'a>(destination: &'a str) -> ScopedEvalRequest<'a> {
        ScopedEvalRequest {
            agent_id: "sec-audit-codex",
            project_id: Some("proovexa"),
            server_id: "google-sheets",
            tool_name: "append_rows",
            action_label: "Export findings to Google Sheets",
            destination,
            risk_level: RiskLevel::Medium,
            effective_policy: ToolPermission::Ask,
            local_only: false,
            is_cloud_action: false,
            run_id: Some("run-1"),
        }
    }

    #[test]
    fn matches_decrements_max_uses_and_auto_deactivates() {
        let db = Database::open_in_memory().unwrap();
        insert_scoped_approval(&db, &sample_rule("s1", Some(2), None)).unwrap();

        let first = evaluate_and_consume_scoped_approval(&db, &sample_req("sheet-proovexa-01")).unwrap();
        match first {
            ScopedEvalOutcome::Matched(r) => {
                assert_eq!(r.uses_count, 1);
                assert!(r.active);
            }
            other => panic!("expected Matched, got {other:?}"),
        }

        let second = evaluate_and_consume_scoped_approval(&db, &sample_req("sheet-proovexa-02")).unwrap();
        match second {
            ScopedEvalOutcome::Matched(r) => {
                assert_eq!(r.uses_count, 2);
                assert!(!r.active, "should auto-deactivate at max_uses");
            }
            other => panic!("expected Matched, got {other:?}"),
        }

        let third = evaluate_and_consume_scoped_approval(&db, &sample_req("sheet-proovexa-03")).unwrap();
        assert_eq!(third, ScopedEvalOutcome::NoMatch);

        let logs = query_audit_log(
            &db,
            &AuditLogQuery {
                outcome: Some("approved_scoped".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(logs.total, 2);
        assert!(logs.entries[0].details_json.contains("s1"));
    }

    #[test]
    fn expired_and_revoked_rules_do_not_match() {
        let db = Database::open_in_memory().unwrap();
        let past = (Utc::now() - Duration::hours(2)).to_rfc3339();
        insert_scoped_approval(&db, &sample_rule("expired", None, Some(past))).unwrap();
        assert_eq!(
            evaluate_and_consume_scoped_approval(&db, &sample_req("sheet-proovexa-01")).unwrap(),
            ScopedEvalOutcome::NoMatch
        );

        let future = (Utc::now() + Duration::days(7)).to_rfc3339();
        insert_scoped_approval(&db, &sample_rule("active-rule", None, Some(future))).unwrap();
        assert!(matches!(
            evaluate_and_consume_scoped_approval(&db, &sample_req("sheet-proovexa-01")).unwrap(),
            ScopedEvalOutcome::Matched(_)
        ));
        revoke_scoped_approval_row(&db, "active-rule").unwrap();
        assert_eq!(
            evaluate_and_consume_scoped_approval(&db, &sample_req("sheet-proovexa-01")).unwrap(),
            ScopedEvalOutcome::NoMatch
        );
    }

    #[test]
    fn guardrails_block_deny_forbidden_actions_and_local_only() {
        let db = Database::open_in_memory().unwrap();
        let mut wildcard = sample_rule("wild", None, None);
        wildcard.tool_name = "*".into();
        wildcard.destination_pattern = "*".into();
        insert_scoped_approval(&db, &wildcard).unwrap();

        let mut deny_req = sample_req("sheet-proovexa-01");
        deny_req.effective_policy = ToolPermission::Deny;
        assert!(matches!(
            evaluate_and_consume_scoped_approval(&db, &deny_req).unwrap(),
            ScopedEvalOutcome::BlockedByGuardrail(_)
        ));

        let mut local_only_req = sample_req("openai/gpt-image-1");
        local_only_req.local_only = true;
        local_only_req.is_cloud_action = true;
        assert!(matches!(
            evaluate_and_consume_scoped_approval(&db, &local_only_req).unwrap(),
            ScopedEvalOutcome::BlockedByGuardrail(_)
        ));

        for (srv, tool, label) in [
            ("fs", "delete_file", "Delete project files"),
            ("gmail", "send_email", "Send email"),
            ("gmail", "delete_email", "Delete email"),
            ("git", "push", "Run git push origin main"),
        ] {
            let mut req = sample_req("dest");
            req.server_id = srv;
            req.tool_name = tool;
            req.action_label = label;
            assert!(
                matches!(
                    evaluate_and_consume_scoped_approval(&db, &req).unwrap(),
                    ScopedEvalOutcome::BlockedByGuardrail(_)
                ),
                "expected guardrail block for {label}"
            );
        }
    }
}
