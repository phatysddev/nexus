//! Governed Autonomy approvals inbox and audit log persistence.
//!
//! Actions gated by `ask` halt execution, create a `pending` record in SQLite
//! `approvals` with redacted preview data, and execute only after explicit
//! user resolution (`approve_once` | `approve_scoped` | `deny`).

use std::sync::Mutex;

use serde_json::{Value, json};

use crate::db::{Database, DbError};
use crate::mcp::McpManager;
use crate::redact::redact;

pub use crate::domain::approval::*;
pub use crate::storage::approval_repo::*;
/// Produces `(action_label, destination, risk_level)` for an MCP tool call.
pub fn classify_tool_approval(
    server_id: &str,
    tool_name: &str,
    args: &Value,
) -> (String, String, RiskLevel) {
    match (server_id, tool_name) {
        ("google-sheets", "append_rows") => {
            let sheet = args
                .get("spreadsheetId")
                .and_then(Value::as_str)
                .unwrap_or("Subscriptions Tracker");
            let range = args
                .get("range")
                .and_then(Value::as_str)
                .unwrap_or("Sheet1!A1");
            (
                "Append rows to Google Sheets".into(),
                format!("Google Sheets · {sheet} ({range})"),
                RiskLevel::High,
            )
        }
        ("google-sheets", "update_sheet") => {
            let sheet = args
                .get("spreadsheetId")
                .and_then(Value::as_str)
                .unwrap_or("Subscriptions Tracker");
            let range = args
                .get("range")
                .and_then(Value::as_str)
                .unwrap_or("Sheet1!A1");
            (
                "Update cells in Google Sheets".into(),
                format!("Google Sheets · {sheet} ({range})"),
                RiskLevel::High,
            )
        }
        ("gmail", "create_draft") => {
            let to = args
                .get("to")
                .and_then(Value::as_str)
                .unwrap_or("recipient");
            (
                "Create Gmail draft".into(),
                format!("Gmail Draft · {to}"),
                RiskLevel::Medium,
            )
        }
        _ => (
            format!("Execute {server_id}:{tool_name}"),
            format!("MCP · {server_id}"),
            RiskLevel::Medium,
        ),
    }
}

/// Builds a redacted JSON payload storing the raw `arguments` for execution and
/// structured preview rows/fields for the Approvals inspector table.
pub fn build_approval_payload(server_id: &str, tool_name: &str, args: &Value) -> String {
    let preview_rows: Vec<Value> =
        if let Some(values) = args.get("values").and_then(Value::as_array) {
            values.clone()
        } else if let Some(obj) = args.as_object() {
            obj.iter().map(|(k, v)| json!([k, v.to_string()])).collect()
        } else {
            Vec::new()
        };

    let payload = json!({
        "serverId": server_id,
        "toolName": tool_name,
        "arguments": args,
        "previewRows": preview_rows,
        "excludedSecrets": ["API keys", "OAuth tokens", "auth.json"],
    });
    redact(&payload.to_string()).into_owned()
}

/// Resolves an approval record in SQLite, executes the queued MCP tool if approved,
/// and logs the outcome to `audit_log`.
pub async fn resolve_and_execute_approval(
    db: &Mutex<Database>,
    mcp: &McpManager,
    id: i64,
    decision: ApprovalDecision,
) -> Result<ApprovalResolutionResult, String> {
    let record = {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        get_approval(&guard, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("approval #{id} not found"))?
    };

    if record.server_id == "worktree" && record.tool_name == "git_diff" {
        return Err("Worktree decisions require the local Git approval handler".into());
    }
    if record.status != ApprovalStatus::Pending {
        return Err(format!(
            "approval #{id} is already resolved ({})",
            record.status.as_str()
        ));
    }

    if decision == ApprovalDecision::Deny {
        let guard = db.lock().unwrap_or_else(|e| e.into_inner());
        let updated = mark_approval_resolved(&guard, id, ApprovalStatus::Denied)
            .map_err(|e| e.to_string())?;
        let action = format!("{}:{}", record.server_id, record.tool_name);
        let detail = format!("Denied approval #{id} for {}", record.destination);
        record_audit_log(
            &guard,
            Some(id),
            &record.agent_id,
            &action,
            "denied",
            &detail,
        )
        .map_err(|e| e.to_string())?;
        return Ok(ApprovalResolutionResult {
            approval: updated,
            executed: false,
            execution_outcome: "Denied by user; tool was not executed.".into(),
            tool_result: None,
        });
    }

    let parsed_payload: Value =
        serde_json::from_str(&record.payload_json).unwrap_or_else(|_| json!({}));
    let arguments = parsed_payload
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let call_res = mcp
        .call_tool(&record.server_id, &record.tool_name, arguments, true)
        .await;

    let guard = db.lock().unwrap_or_else(|e| e.into_inner());
    let updated =
        mark_approval_resolved(&guard, id, decision.target_status()).map_err(|e| e.to_string())?;
    let action = format!("{}:{}", record.server_id, record.tool_name);

    match call_res {
        Ok(res) => {
            let outcome = if res.is_error {
                "tool_error"
            } else {
                "executed"
            };
            let detail = format!(
                "{} -> {} ({})",
                decision.target_status().as_str(),
                record.destination,
                outcome
            );
            record_audit_log(
                &guard,
                Some(id),
                &record.agent_id,
                &action,
                outcome,
                &detail,
            )
            .map_err(|e| e.to_string())?;
            Ok(ApprovalResolutionResult {
                approval: updated,
                executed: true,
                execution_outcome: format!(
                    "Approved ({}) and executed {}.",
                    decision.target_status().as_str(),
                    action
                ),
                tool_result: Some(res),
            })
        }
        Err(err) => {
            let detail = redact(&err.to_string()).into_owned();
            record_audit_log(
                &guard,
                Some(id),
                &record.agent_id,
                &action,
                "execution_failed",
                &detail,
            )
            .map_err(|e| e.to_string())?;
            Err(detail)
        }
    }
}

pub struct ApprovalGate(pub(crate) std::sync::Arc<Mutex<Database>>);
impl ApprovalGate {
    pub async fn resolve(
        &self,
        mcp: &McpManager,
        id: i64,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolutionResult, String> {
        resolve_and_execute_approval(&self.0, mcp, id, decision).await
    }
    pub(crate) fn queue(db: &Database, input: NewApproval) -> Result<ApprovalRecord, DbError> {
        let rec = create_approval(db, input)?;
        let action_key = format!("{}:{}", rec.server_id, rec.tool_name);
        record_audit_log(
            db,
            Some(rec.id),
            &rec.agent_id,
            &action_key,
            "awaiting_approval",
            &format!("Queued approval #{} for {}", rec.id, rec.destination),
        )?;
        Ok(rec)
    }
}

pub fn queue_diff(
    db: &Database,
    run: &str,
    agent: &str,
    project: &str,
    d: &crate::orchestrator::worktree::Diff,
) -> Result<ApprovalRecord, DbError> {
    let tx = db.conn().unchecked_transaction()?;
    let item = create_approval(
        db,
        NewApproval {
            run_id: run.into(),
            agent_id: agent.into(),
            project_name: redact(project).into_owned(),
            server_id: "worktree".into(),
            tool_name: "git_diff".into(),
            action_label: "Local Code Write".into(),
            destination: d.branch.clone(),
            risk_level: RiskLevel::High,
            payload_json: json!(d).to_string(),
        },
    )?;
    db.review_tree(run, d, item.id)?;
    tx.commit()?;
    Ok(item)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NexusConfig;

    #[test]
    fn approval_crud_redacts_secrets_and_counts_pending() {
        let db = Database::open_in_memory().unwrap();
        let created = create_approval(
            &db,
            NewApproval {
                run_id: "Run #0042".into(),
                agent_id: "my-subscription".into(),
                project_name: "Personal Workspace".into(),
                server_id: "google-sheets".into(),
                tool_name: "append_rows".into(),
                action_label: "Append rows to Google Sheets".into(),
                destination: "Sheet sk-secret1234567890".into(),
                risk_level: RiskLevel::High,
                payload_json:
                    r#"{"arguments":{"token":"AIzaSySecret12345678","values":[["Netflix",419]]}}"#
                        .into(),
            },
        )
        .unwrap();

        assert_eq!(created.status, ApprovalStatus::Pending);
        assert!(!created.destination.contains("sk-secret"));
        assert!(!created.payload_json.contains("AIzaSySecret"));
        assert!(created.payload_json.contains("[REDACTED]"));
        assert_eq!(pending_approval_count(&db).unwrap(), 1);
        assert_eq!(list_approvals(&db, Some("pending")).unwrap().len(), 1);
        assert_eq!(list_approvals(&db, Some("history")).unwrap().len(), 0);
    }

    #[tokio::test]
    async fn resolve_approve_once_executes_mcp_and_logs_audit() {
        let db = Mutex::new(Database::open_in_memory().unwrap());
        let created = {
            let guard = db.lock().unwrap();
            create_approval(
                &guard,
                NewApproval {
                    run_id: "Run #0043".into(),
                    agent_id: "my-subscription".into(),
                    project_name: "Personal Workspace".into(),
                    server_id: "google-sheets".into(),
                    tool_name: "append_rows".into(),
                    action_label: "Append rows to Google Sheets".into(),
                    destination: "Google Sheets · Subscriptions".into(),
                    risk_level: RiskLevel::High,
                    payload_json: build_approval_payload(
                        "google-sheets",
                        "append_rows",
                        &json!({
                            "spreadsheetId": "sub_tracker",
                            "range": "Sheet1!A1",
                            "values": [["Netflix", "419.00 THB"]]
                        }),
                    ),
                },
            )
            .unwrap()
        };

        let mcp = McpManager::from_config(&NexusConfig::default());
        let res =
            resolve_and_execute_approval(&db, &mcp, created.id, ApprovalDecision::ApproveOnce)
                .await
                .unwrap();

        assert!(res.executed);
        assert_eq!(res.approval.status, ApprovalStatus::ApprovedOnce);
        assert!(res.approval.resolved_at.is_some());
        assert_eq!(
            res.tool_result.unwrap().structured.unwrap()["updatedRows"],
            1
        );

        let guard = db.lock().unwrap();
        assert_eq!(pending_approval_count(&guard).unwrap(), 0);
        assert_eq!(list_approvals(&guard, Some("history")).unwrap().len(), 1);
        let logs = recent_audit_logs(&guard, 10).unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].outcome, "executed");
    }

    #[tokio::test]
    async fn resolve_deny_does_not_execute_and_logs_audit() {
        let db = Mutex::new(Database::open_in_memory().unwrap());
        let created = {
            let guard = db.lock().unwrap();
            create_approval(
                &guard,
                NewApproval {
                    run_id: "Run #0044".into(),
                    agent_id: "my-subscription".into(),
                    project_name: "Personal Workspace".into(),
                    server_id: "google-sheets".into(),
                    tool_name: "update_sheet".into(),
                    action_label: "Update cells".into(),
                    destination: "Google Sheets · Subscriptions".into(),
                    risk_level: RiskLevel::High,
                    payload_json: "{}".into(),
                },
            )
            .unwrap()
        };

        let mcp = McpManager::from_config(&NexusConfig::default());
        let res = resolve_and_execute_approval(&db, &mcp, created.id, ApprovalDecision::Deny)
            .await
            .unwrap();

        assert!(!res.executed);
        assert!(res.tool_result.is_none());
        assert_eq!(res.approval.status, ApprovalStatus::Denied);

        let guard = db.lock().unwrap();
        let logs = recent_audit_logs(&guard, 10).unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].outcome, "denied");
    }
}
