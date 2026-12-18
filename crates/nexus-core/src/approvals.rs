//! Governed Autonomy approvals inbox and audit log persistence.
//!
//! Actions gated by `ask` halt execution, create a `pending` record in SQLite
//! `approvals` with redacted preview data, and execute only after explicit
//! user resolution (`approve_once` | `approve_scoped` | `deny`).

use std::sync::Mutex;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::{Database, DbError, now_unix};
use crate::mcp::{McpManager, McpToolCallResult};
use crate::redact::redact;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    High,
    Medium,
}

impl RiskLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "high" => Self::High,
            _ => Self::Medium,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    ApprovedOnce,
    ApprovedScoped,
    Denied,
}

impl ApprovalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::ApprovedOnce => "approved_once",
            Self::ApprovedScoped => "approved_scoped",
            Self::Denied => "denied",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "approved_once" => Self::ApprovedOnce,
            "approved_scoped" => Self::ApprovedScoped,
            "denied" => Self::Denied,
            _ => Self::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    ApproveOnce,
    ApproveScoped,
    Deny,
}

impl ApprovalDecision {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "approve_once" | "approveonce" => Ok(Self::ApproveOnce),
            "approve_scoped" | "approvescoped" => Ok(Self::ApproveScoped),
            "deny" => Ok(Self::Deny),
            other => Err(format!("unknown approval decision `{other}`")),
        }
    }

    pub fn target_status(self) -> ApprovalStatus {
        match self {
            Self::ApproveOnce => ApprovalStatus::ApprovedOnce,
            Self::ApproveScoped => ApprovalStatus::ApprovedScoped,
            Self::Deny => ApprovalStatus::Denied,
        }
    }
}

/// Persistent approval request row in SQLite `approvals`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRecord {
    pub id: i64,
    pub run_id: String,
    pub agent_id: String,
    pub project_name: String,
    pub server_id: String,
    pub tool_name: String,
    pub action_label: String,
    pub destination: String,
    pub risk_level: RiskLevel,
    pub status: ApprovalStatus,
    pub payload_json: String,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
}

/// Parameters required to enqueue a new pending approval.
#[derive(Debug, Clone)]
pub struct NewApproval {
    pub run_id: String,
    pub agent_id: String,
    pub project_name: String,
    pub server_id: String,
    pub tool_name: String,
    pub action_label: String,
    pub destination: String,
    pub risk_level: RiskLevel,
    pub payload_json: String,
}

/// Audit trail entry in SQLite `audit_log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: i64,
    pub ts: i64,
    pub approval_id: Option<i64>,
    pub agent_id: String,
    pub action: String,
    pub outcome: String,
    pub detail: String,
}

/// Outcome returned when resolving (and optionally executing) an approval.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalResolutionResult {
    pub approval: ApprovalRecord,
    pub executed: bool,
    pub execution_outcome: String,
    pub tool_result: Option<McpToolCallResult>,
}

fn row_to_approval(row: &rusqlite::Row<'_>) -> rusqlite::Result<ApprovalRecord> {
    let risk_raw: String = row.get(8)?;
    let status_raw: String = row.get(9)?;
    Ok(ApprovalRecord {
        id: row.get(0)?,
        run_id: row.get(1)?,
        agent_id: row.get(2)?,
        project_name: row.get(3)?,
        server_id: row.get(4)?,
        tool_name: row.get(5)?,
        action_label: row.get(6)?,
        destination: row.get(7)?,
        risk_level: RiskLevel::parse(&risk_raw),
        status: ApprovalStatus::parse(&status_raw),
        payload_json: row.get(10)?,
        created_at: row.get(11)?,
        resolved_at: row.get(12)?,
    })
}

/// Inserts a new `pending` approval row, redacting any secret patterns in text/payload fields.
pub fn create_approval(db: &Database, input: NewApproval) -> Result<ApprovalRecord, DbError> {
    let now = now_unix();
    let action_label = redact(&input.action_label).into_owned();
    let destination = redact(&input.destination).into_owned();
    let payload_json = redact(&input.payload_json).into_owned();

    db.conn().execute(
        "INSERT INTO approvals
            (run_id, agent_id, project_name, server_id, tool_name, action_label, destination, risk_level, status, payload_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9, ?10)",
        params![
            input.run_id,
            input.agent_id,
            input.project_name,
            input.server_id,
            input.tool_name,
            action_label,
            destination,
            input.risk_level.as_str(),
            payload_json,
            now,
        ],
    )?;

    let id = db.conn().last_insert_rowid();
    Ok(ApprovalRecord {
        id,
        run_id: input.run_id,
        agent_id: input.agent_id,
        project_name: input.project_name,
        server_id: input.server_id,
        tool_name: input.tool_name,
        action_label,
        destination,
        risk_level: input.risk_level,
        status: ApprovalStatus::Pending,
        payload_json,
        created_at: now,
        resolved_at: None,
    })
}

/// Lists approval records filtered by `"pending"`, `"history"`, or `"all"` / `None`.
pub fn list_approvals(
    db: &Database,
    status_filter: Option<&str>,
) -> Result<Vec<ApprovalRecord>, DbError> {
    let sql = match status_filter.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("pending") => {
            "SELECT id, run_id, agent_id, project_name, server_id, tool_name, action_label, destination, risk_level, status, payload_json, created_at, resolved_at
             FROM approvals
             WHERE status = 'pending'
             ORDER BY created_at DESC, id DESC"
        }
        Some("history") => {
            "SELECT id, run_id, agent_id, project_name, server_id, tool_name, action_label, destination, risk_level, status, payload_json, created_at, resolved_at
             FROM approvals
             WHERE status != 'pending'
             ORDER BY COALESCE(resolved_at, created_at) DESC, id DESC"
        }
        _ => {
            "SELECT id, run_id, agent_id, project_name, server_id, tool_name, action_label, destination, risk_level, status, payload_json, created_at, resolved_at
             FROM approvals
             ORDER BY created_at DESC, id DESC"
        }
    };

    let mut stmt = db.conn().prepare(sql)?;
    let rows = stmt
        .query_map([], row_to_approval)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get_approval(db: &Database, id: i64) -> Result<Option<ApprovalRecord>, DbError> {
    db.conn()
        .query_row(
            "SELECT id, run_id, agent_id, project_name, server_id, tool_name, action_label, destination, risk_level, status, payload_json, created_at, resolved_at
             FROM approvals WHERE id = ?1",
            params![id],
            row_to_approval,
        )
        .optional()
        .map_err(DbError::from)
}

pub fn pending_approval_count(db: &Database) -> Result<usize, DbError> {
    let count: i64 = db.conn().query_row(
        "SELECT COUNT(*) FROM approvals WHERE status = 'pending'",
        [],
        |r| r.get(0),
    )?;
    Ok(count.max(0) as usize)
}

pub fn mark_approval_resolved(
    db: &Database,
    id: i64,
    status: ApprovalStatus,
) -> Result<ApprovalRecord, DbError> {
    let resolved_at = now_unix();
    db.conn().execute(
        "UPDATE approvals SET status = ?1, resolved_at = ?2 WHERE id = ?3",
        params![status.as_str(), resolved_at, id],
    )?;
    get_approval(db, id)?.ok_or_else(|| DbError::Sqlite(rusqlite::Error::QueryReturnedNoRows))
}

/// Writes an entry to `audit_log` (always redacting `detail`).
pub fn record_audit_log(
    db: &Database,
    approval_id: Option<i64>,
    agent_id: &str,
    action: &str,
    outcome: &str,
    detail: &str,
) -> Result<AuditEntry, DbError> {
    let ts = now_unix();
    let redacted_detail = redact(detail).into_owned();
    db.conn().execute(
        "INSERT INTO audit_log (ts, approval_id, agent_id, action, outcome, detail)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![ts, approval_id, agent_id, action, outcome, redacted_detail],
    )?;
    Ok(AuditEntry {
        id: db.conn().last_insert_rowid(),
        ts,
        approval_id,
        agent_id: agent_id.to_string(),
        action: action.to_string(),
        outcome: outcome.to_string(),
        detail: redacted_detail,
    })
}

pub fn recent_audit_logs(db: &Database, limit: usize) -> Result<Vec<AuditEntry>, DbError> {
    let mut stmt = db.conn().prepare(
        "SELECT id, ts, approval_id, agent_id, action, outcome, detail
         FROM audit_log ORDER BY ts DESC, id DESC LIMIT ?1",
    )?;
    let rows = stmt
        .query_map(params![limit as i64], |r| {
            Ok(AuditEntry {
                id: r.get(0)?,
                ts: r.get(1)?,
                approval_id: r.get(2)?,
                agent_id: r.get(3)?,
                action: r.get(4)?,
                outcome: r.get(5)?,
                detail: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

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
    let preview_rows: Vec<Value> = if let Some(values) = args.get("values").and_then(Value::as_array) {
        values.clone()
    } else if let Some(obj) = args.as_object() {
        obj.iter()
            .map(|(k, v)| json!([k, v.to_string()]))
            .collect()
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
        record_audit_log(&guard, Some(id), &record.agent_id, &action, "denied", &detail)
            .map_err(|e| e.to_string())?;
        return Ok(ApprovalResolutionResult {
            approval: updated,
            executed: false,
            execution_outcome: "Denied by user; tool was not executed.".into(),
            tool_result: None,
        });
    }

    let parsed_payload: Value = serde_json::from_str(&record.payload_json).unwrap_or_else(|_| json!({}));
    let arguments = parsed_payload
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let call_res = mcp
        .call_tool(&record.server_id, &record.tool_name, arguments, true)
        .await;

    let guard = db.lock().unwrap_or_else(|e| e.into_inner());
    let updated = mark_approval_resolved(&guard, id, decision.target_status())
        .map_err(|e| e.to_string())?;
    let action = format!("{}:{}", record.server_id, record.tool_name);

    match call_res {
        Ok(res) => {
            let outcome = if res.is_error { "tool_error" } else { "executed" };
            let detail = format!(
                "{} -> {} ({})",
                decision.target_status().as_str(),
                record.destination,
                outcome
            );
            record_audit_log(&guard, Some(id), &record.agent_id, &action, outcome, &detail)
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
                payload_json: r#"{"arguments":{"token":"AIzaSySecret12345678","values":[["Netflix",419]]}}"#.into(),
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
        let res = resolve_and_execute_approval(&db, &mcp, created.id, ApprovalDecision::ApproveOnce)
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
