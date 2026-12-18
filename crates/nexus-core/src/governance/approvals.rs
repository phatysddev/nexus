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
        ("google-drive", "upload_file") => {
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("untitled-file");
            let folder = args
                .get("folder")
                .and_then(Value::as_str)
                .unwrap_or("My Drive");
            (
                "Upload file to Google Drive".into(),
                format!("Google Drive · {folder}/{name}"),
                RiskLevel::High,
            )
        }
        ("google-drive", "update_file") => {
            let target = args
                .get("name")
                .and_then(Value::as_str)
                .or_else(|| args.get("fileId").and_then(Value::as_str))
                .unwrap_or("file");
            (
                "Update file in Google Drive".into(),
                format!("Google Drive · {target}"),
                RiskLevel::High,
            )
        }
        ("google-drive", "share_file") => {
            let target = args
                .get("name")
                .and_then(Value::as_str)
                .or_else(|| args.get("fileId").and_then(Value::as_str))
                .unwrap_or("file");
            let recipient = args
                .get("email")
                .and_then(Value::as_str)
                .unwrap_or("recipient");
            (
                "Share Google Drive file".into(),
                format!("Google Drive · {target} -> {recipient}"),
                RiskLevel::High,
            )
        }
        ("google-calendar", "create_event") => {
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Untitled Event");
            let start = args
                .get("start")
                .and_then(Value::as_str)
                .unwrap_or("scheduled");
            (
                "Create Google Calendar event".into(),
                format!("Google Calendar · {title} ({start})"),
                RiskLevel::Medium,
            )
        }
        ("google-calendar", "update_event") => {
            let target = args
                .get("title")
                .and_then(Value::as_str)
                .or_else(|| args.get("eventId").and_then(Value::as_str))
                .unwrap_or("event");
            (
                "Update Google Calendar event".into(),
                format!("Google Calendar · {target}"),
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

fn is_sensitive_arg_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "token"
            | "accesstoken"
            | "access_token"
            | "refreshtoken"
            | "refresh_token"
            | "apikey"
            | "api_key"
            | "secret"
            | "authorization"
            | "password"
            | "credentials"
    )
}

fn format_preview_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    }
}

/// Builds a redacted JSON payload storing the raw `arguments` for execution and
/// structured preview rows/fields for the Approvals inspector table.
pub fn build_approval_payload(server_id: &str, tool_name: &str, args: &Value) -> String {
    let preview_rows: Vec<Value> = match (server_id, tool_name) {
        ("google-calendar", "create_event" | "update_event") => {
            let fields = [
                ("title", "Title"),
                ("start", "Start"),
                ("end", "End"),
                ("attendees", "Attendees"),
                ("location", "Location"),
                ("calendar", "Calendar"),
                ("eventId", "Event ID"),
            ];
            let mut rows = Vec::new();
            for (key, label) in fields {
                if let Some(val) = args.get(key).filter(|v| !v.is_null()) {
                    let rendered = format_preview_value(val);
                    if !rendered.is_empty() {
                        rows.push(json!([label, rendered]));
                    }
                }
            }
            rows
        }
        ("google-drive", "upload_file" | "update_file" | "share_file") => {
            let fields = [
                ("name", "File Name"),
                ("folder", "Destination"),
                ("fileId", "File ID"),
                ("mimeType", "MIME Type"),
                ("email", "Share With"),
                ("role", "Role"),
            ];
            let mut rows = Vec::new();
            for (key, label) in fields {
                if let Some(val) = args.get(key).filter(|v| !v.is_null()) {
                    let rendered = format_preview_value(val);
                    if !rendered.is_empty() {
                        rows.push(json!([label, rendered]));
                    }
                }
            }
            rows
        }
        _ => {
            if let Some(values) = args.get("values").and_then(Value::as_array) {
                values.clone()
            } else if let Some(obj) = args.as_object() {
                obj.iter()
                    .filter(|(k, _)| !is_sensitive_arg_key(k))
                    .map(|(k, v)| json!([k, format_preview_value(v)]))
                    .collect()
            } else {
                Vec::new()
            }
        }
    };

    let sanitized_args = if let Some(obj) = args.as_object() {
        let filtered: serde_json::Map<String, Value> = obj
            .iter()
            .filter(|(k, _)| !is_sensitive_arg_key(k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Value::Object(filtered)
    } else {
        args.clone()
    };

    let payload = json!({
        "serverId": server_id,
        "toolName": tool_name,
        "arguments": sanitized_args,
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

    #[tokio::test]
    async fn drive_and_calendar_approvals_preview_and_execute_without_leaking_credentials() {
        let (cal_label, cal_dest, cal_risk) = classify_tool_approval(
            "google-calendar",
            "create_event",
            &json!({
                "title": "v0.4 Release Review",
                "start": "2026-12-20T14:00:00+07:00",
                "end": "2026-12-20T14:30:00+07:00",
                "attendees": ["alex@nexus.local", "maya@nexus.local"]
            }),
        );
        assert_eq!(cal_label, "Create Google Calendar event");
        assert!(cal_dest.contains("v0.4 Release Review"));
        assert_eq!(cal_risk, RiskLevel::Medium);

        let cal_payload = build_approval_payload(
            "google-calendar",
            "create_event",
            &json!({
                "title": "v0.4 Release Review",
                "start": "2026-12-20T14:00:00+07:00",
                "end": "2026-12-20T14:30:00+07:00",
                "attendees": ["alex@nexus.local", "maya@nexus.local"],
                "accessToken": "ya29.secret_oauth_token",
                "apiKey": "sk-secret123456789"
            }),
        );
        assert!(!cal_payload.contains("ya29.secret"));
        assert!(!cal_payload.contains("sk-secret"));
        let cal_json: Value = serde_json::from_str(&cal_payload).unwrap();
        assert_eq!(cal_json["previewRows"][0], json!(["Title", "v0.4 Release Review"]));
        assert_eq!(
            cal_json["previewRows"][3],
            json!(["Attendees", "alex@nexus.local, maya@nexus.local"])
        );

        let (drv_label, drv_dest, drv_risk) = classify_tool_approval(
            "google-drive",
            "upload_file",
            &json!({
                "name": "release-notes.md",
                "folder": "NEXUS/Releases",
                "content": "# v0.4.0"
            }),
        );
        assert_eq!(drv_label, "Upload file to Google Drive");
        assert_eq!(drv_dest, "Google Drive · NEXUS/Releases/release-notes.md");
        assert_eq!(drv_risk, RiskLevel::High);

        let drv_payload = build_approval_payload(
            "google-drive",
            "upload_file",
            &json!({
                "name": "release-notes.md",
                "folder": "NEXUS/Releases",
                "content": "# v0.4.0",
                "token": "AIzaSySecret12345678"
            }),
        );
        assert!(!drv_payload.contains("AIzaSySecret"));
        let drv_json: Value = serde_json::from_str(&drv_payload).unwrap();
        assert_eq!(drv_json["previewRows"][0], json!(["File Name", "release-notes.md"]));
        assert_eq!(drv_json["previewRows"][1], json!(["Destination", "NEXUS/Releases"]));

        let db = Mutex::new(Database::open_in_memory().unwrap());
        let created = {
            let guard = db.lock().unwrap();
            create_approval(
                &guard,
                NewApproval {
                    run_id: "Run #0099".into(),
                    agent_id: "calendar-assistant".into(),
                    project_name: "Personal Workspace".into(),
                    server_id: "google-calendar".into(),
                    tool_name: "create_event".into(),
                    action_label: cal_label,
                    destination: cal_dest,
                    risk_level: cal_risk,
                    payload_json: cal_payload,
                },
            )
            .unwrap()
        };

        let mcp = McpManager::from_config(&NexusConfig::default());
        let res = resolve_and_execute_approval(&db, &mcp, created.id, ApprovalDecision::ApproveOnce)
            .await
            .unwrap();
        assert!(res.executed);
        assert_eq!(
            res.tool_result.unwrap().structured.unwrap()["status"],
            "confirmed"
        );
    }
}
