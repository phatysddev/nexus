//! Governed Autonomy approvals inbox and audit log persistence.
//!
//! Actions gated by `ask` halt execution, create a `pending` record in SQLite
//! `approvals` with redacted preview data, and execute only after explicit
//! user resolution (`approve_once` | `approve_scoped` | `deny`).

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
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
        ("builtin", "tasks_create") => {
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Untitled Task");
            (
                "Create local NEXUS task".into(),
                format!("NEXUS Tasks · {title}"),
                RiskLevel::Medium,
            )
        }
        ("builtin", "brain_write") => {
            let mode = args
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("create")
                .to_ascii_lowercase();
            let raw_path = args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("note.md");
            let scope = args.get("scope").and_then(Value::as_str);
            let display_path = if raw_path.starts_with("personal/")
                || raw_path.starts_with("agents/")
                || raw_path.starts_with("projects/")
            {
                raw_path.to_string()
            } else {
                format!("{}/{raw_path}", scope.unwrap_or("personal"))
            };
            let label = match mode.as_str() {
                "append" => "Append to Personal Brain note",
                "overwrite" => "Overwrite Personal Brain note",
                _ => "Create Personal Brain note",
            };
            (
                label.into(),
                format!("Personal Brain · {display_path}"),
                RiskLevel::Medium,
            )
        }
        ("builtin", "tasks_update") => {
            let task_id = args
                .get("task_id")
                .and_then(Value::as_str)
                .unwrap_or("task");
            (
                "Update local NEXUS task".into(),
                format!("NEXUS Tasks · {task_id}"),
                RiskLevel::Medium,
            )
        }
        ("builtin", "image_generate") => (
            "Generate image".into(),
            "Image Generation".into(),
            RiskLevel::Medium,
        ),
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

fn preview_arguments(args: &Value) -> Value {
    match args {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter(|(key, _)| !is_sensitive_arg_key(key))
                .map(|(key, val)| (key.clone(), preview_arguments(val)))
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.iter().map(preview_arguments).collect()),
        val => val.clone(),
    }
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

/// Builds display-only arguments and rows for the Approvals inspector.
pub fn build_approval_payload(server_id: &str, tool_name: &str, args: &Value) -> String {
    let args = preview_arguments(args);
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
        ("builtin", "tasks_create") => {
            let fields = [
                ("title", "Title"),
                ("priority", "Priority"),
                ("project_id", "Project"),
                ("description", "Description"),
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
        ("builtin", "brain_write") => {
            let mut rows = Vec::new();
            if let Some(path) = args.get("path").and_then(Value::as_str) {
                rows.push(json!(["Path", crate::redact::collapse_home_path(path)]));
            }
            let mode = args.get("mode").and_then(Value::as_str).unwrap_or("create");
            rows.push(json!(["Mode", mode]));
            let scope = args
                .get("scope")
                .and_then(Value::as_str)
                .unwrap_or("personal");
            rows.push(json!(["Scope", scope]));
            if let Some(content) = args.get("content").and_then(Value::as_str) {
                let sanitized = crate::redact::sanitize_brain_text(content);
                let lines: Vec<&str> = sanitized.lines().take(12).collect();
                let mut preview: String = lines.join("\n").chars().take(600).collect();
                if sanitized.lines().count() > 12 || sanitized.chars().count() > 600 {
                    preview.push('…');
                }
                if !preview.is_empty() {
                    rows.push(json!(["Preview", preview]));
                }
            }
            rows
        }
        ("builtin", "tasks_update") => {
            let fields = [
                ("task_id", "Task ID"),
                ("status", "Status"),
                ("priority", "Priority"),
                ("title", "Title"),
                ("description", "Description"),
            ];
            let mut rows = Vec::new();
            for (key, label) in fields {
                if let Some(val) = args.get(key).filter(|v| !v.is_null()) {
                    let rendered = crate::redact::sanitize_brain_text(&format_preview_value(val));
                    let bounded: String = rendered.chars().take(400).collect();
                    if !bounded.is_empty() {
                        rows.push(json!([label, bounded]));
                    }
                }
            }
            rows
        }
        ("builtin", "image_generate") => {
            let fields = [
                ("prompt", "Prompt"),
                ("aspect_ratio", "Aspect Ratio"),
                ("format", "Format"),
            ];
            let mut rows = Vec::new();
            for (key, label) in fields {
                if let Some(val) = args.get(key).filter(|v| !v.is_null()) {
                    let rendered = format_preview_value(val);
                    let bounded: String = rendered.chars().take(400).collect();
                    if !bounded.is_empty() {
                        rows.push(json!([label, bounded]));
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

    let payload = json!({
        "serverId": server_id,
        "toolName": tool_name,
        "previewRows": preview_rows,
        "excludedSecrets": ["API keys", "OAuth tokens", "auth.json"],
    });
    redact(&payload.to_string()).into_owned()
}

/// Executable approval payloads are internal and never serialized into approval DTOs.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub(crate) enum ApprovalExecution {
    Coding(crate::tools::coding::CodingExecution),
    Mcp {
        arguments: Value,
        local_only: bool,
        project_id: Option<String>,
    },
    ImageTransfer {
        arguments: Value,
        target_key: String,
        project_id: Option<String>,
    },
    Builtin {
        arguments: Value,
        local_only: bool,
        project_id: Option<String>,
    },
}

pub(crate) fn queue_builtin_approval_in_generation(
    db: &Database,
    input: NewApproval,
    arguments: Value,
    project_id: Option<String>,
    local_only: bool,
    stop_generation: u64,
) -> Result<ApprovalRecord, DbError> {
    if !arguments.is_object() {
        return Err(DbError::InvalidApprovalArguments);
    }
    queue_execution_in_generation(
        db,
        input,
        ApprovalExecution::Builtin {
            arguments,
            local_only,
            project_id,
        },
        stop_generation,
    )
}

pub(crate) fn queue_mcp_approval(
    db: &Database,
    input: NewApproval,
    arguments: Value,
    project_id: Option<String>,
    local_only: bool,
) -> Result<ApprovalRecord, DbError> {
    queue_mcp_approval_in_generation(db, input, arguments, project_id, local_only, 0)
}

pub(crate) fn queue_mcp_approval_in_generation(
    db: &Database,
    input: NewApproval,
    arguments: Value,
    project_id: Option<String>,
    local_only: bool,
    stop_generation: u64,
) -> Result<ApprovalRecord, DbError> {
    if !arguments.is_object()
        || matches!(
            input.server_id.as_str(),
            "worktree" | "cloud_image_transfer"
        )
    {
        return Err(DbError::InvalidApprovalArguments);
    }
    queue_execution_in_generation(
        db,
        input,
        ApprovalExecution::Mcp {
            arguments,
            local_only,
            project_id,
        },
        stop_generation,
    )
}

pub(crate) fn queue_execution_in_generation(
    db: &Database,
    input: NewApproval,
    args: ApprovalExecution,
    stop_generation: u64,
) -> Result<ApprovalRecord, DbError> {
    let args = serde_json::to_value(args).map_err(|_| DbError::InvalidApprovalArguments)?;
    create_executable_approval_in_generation(db, input, &args, stop_generation)
}

pub(crate) struct ClaimedApproval {
    pub(crate) record: ApprovalRecord,
    key: String,
    decision: ApprovalDecision,
    scope_id: Option<String>,
    pub(crate) stop_generation: u64,
    pub(crate) execution: Option<ApprovalExecution>,
}

impl ClaimedApproval {
    pub(crate) fn claim(
        db: &Database,
        id: i64,
        decision: ApprovalDecision,
        config: Option<&ScopedApprovalConfigInput>,
    ) -> Result<Self, crate::NexusError> {
        // The conditional UPDATE is the first statement to acquire the write lock,
        // including when another runtime has opened the same database.
        let tx = db.conn().unchecked_transaction().map_err(DbError::from)?;
        let key = format!("{:032x}", rand::random::<u128>());
        claim_approval(db, id, &key)?;
        let record = get_approval(db, id)?.ok_or("Unknown approval")?;
        let execution = if decision == ApprovalDecision::Deny {
            None
        } else {
            claimed_execution_args(db, id, &key)?
                .map(|args| {
                    serde_json::from_value(args).map_err(|_| DbError::InvalidApprovalArguments)
                })
                .transpose()?
        };
        let scope_id = if decision == ApprovalDecision::ApproveScoped {
            let (project_id, target_key) = match execution.as_ref() {
                Some(ApprovalExecution::Mcp {
                    arguments,
                    project_id,
                    ..
                }) => (
                    project_id.as_deref(),
                    super::scoped::mcp_scope_target(
                        &record.server_id,
                        &record.tool_name,
                        arguments,
                    ),
                ),
                Some(ApprovalExecution::ImageTransfer {
                    target_key,
                    project_id,
                    ..
                }) => (project_id.as_deref(), target_key.clone()),
                Some(ApprovalExecution::Builtin { .. } | ApprovalExecution::Coding(_)) => {
                    return Err("Scoped approval is not supported for built-in mutating actions; use Approve Once.".into());
                }
                None => return Err("Submit a new request to create a scoped approval".into()),
            };
            let rule = super::scoped::build_scoped_rule(&record, project_id, config)?;
            crate::storage::scoped_approval_repo::insert_scoped_approval(db, &rule, &target_key)?;
            Some(rule.id)
        } else {
            None
        };
        tx.commit().map_err(DbError::from)?;
        let stop_generation = record.stop_generation;
        Ok(Self {
            record,
            key,
            decision,
            scope_id,
            stop_generation,
            execution,
        })
    }

    pub(crate) fn finish(
        self,
        db: &Database,
        error: Option<&str>,
    ) -> Result<ApprovalRecord, DbError> {
        let status = if error.is_some() {
            ApprovalStatus::Failed
        } else {
            self.decision.target_status()
        };
        self.finish_with_status(db, status, error)
    }

    pub(crate) fn finish_with_status(
        self,
        db: &Database,
        status: ApprovalStatus,
        error: Option<&str>,
    ) -> Result<ApprovalRecord, DbError> {
        let tx = db.conn().unchecked_transaction()?;
        let record = match finish_approval(db, self.record.id, &self.key, status, error) {
            Ok(rec) => rec,
            Err(DbError::ApprovalConflict(_)) if status == ApprovalStatus::EmergencyStopped => {
                // Emergency stop may have already reconciled this `executing` row to `emergency_stopped`.
                get_approval(db, self.record.id)?
                    .ok_or(DbError::ApprovalConflict(self.record.id))?
            }
            Err(err) => return Err(err),
        };
        if let Some(scope_id) = self.scope_id {
            crate::storage::scoped_approval_repo::settle_scoped_approval(
                db,
                &scope_id,
                error.is_none() && status != ApprovalStatus::EmergencyStopped,
            )?;
        }
        tx.commit()?;
        Ok(record)
    }
}

pub async fn resolve_and_execute_approval(
    db: &Mutex<Database>,
    mcp: &McpManager,
    id: i64,
    decision: ApprovalDecision,
) -> Result<ApprovalResolutionResult, String> {
    resolve_mcp_approval(db, mcp, id, decision, None, false, None)
        .await
        .map_err(|err| err.to_string())
}

pub(crate) async fn resolve_mcp_approval(
    db: &Mutex<Database>,
    mcp: &McpManager,
    id: i64,
    decision: ApprovalDecision,
    scoped: Option<&ScopedApprovalConfigInput>,
    agent_denies: bool,
    stop_controller: Option<&crate::governance::limits::EmergencyStopController>,
) -> Result<ApprovalResolutionResult, crate::NexusError> {
    let mut claim = {
        let db = db.lock().unwrap_or_else(|e| e.into_inner());
        let record = get_approval(&db, id)?.ok_or_else(|| format!("approval #{id} not found"))?;
        if matches!(
            record.server_id.as_str(),
            "worktree" | "cloud_image_transfer"
        ) {
            return Err("This record requires its dedicated approval handler".into());
        }
        if decision != ApprovalDecision::Deny
            && let Some(ctrl) = stop_controller
            && let Err(err) = ctrl.check_generation(record.stop_generation)
        {
            let _ = mark_approval_emergency_stopped(&db, id, &err.to_string());
            let action = format!("{}:{}", record.server_id, record.tool_name);
            let _ = record_audit_log(
                &db,
                Some(id),
                &record.agent_id,
                &action,
                "emergency_stopped",
                &err.to_string(),
            );
            let _ = crate::storage::audit_repo::insert_structured_audit_log(
                &db,
                crate::storage::audit_repo::NewAuditLogEntry {
                    approval_id: Some(id),
                    actor: "owner".into(),
                    action: record.action_label.clone(),
                    tool_name: Some(action),
                    destination: Some(record.destination.clone()),
                    project_id: Some(record.project_name.clone()),
                    run_id: Some(record.run_id.clone()),
                    risk_level: record.risk_level.as_str().into(),
                    outcome: "emergency_stopped".into(),
                    details_json: serde_json::json!({
                        "approvalStopGeneration": record.stop_generation,
                        "currentStopGeneration": ctrl.current_generation(),
                    })
                    .to_string(),
                },
            );
            return Err(err);
        }
        ClaimedApproval::claim(&db, id, decision, scoped)?
    };
    let result = if decision == ApprovalDecision::Deny {
        Ok(None)
    } else if agent_denies {
        Err("Tool is denied by current agent policy".into())
    } else {
        mcp.call_approved_tool_fenced(&mut claim, stop_controller)
            .await
            .map(Some)
    };

    let emergency_stopped = matches!(&result, Err(crate::NexusError::EmergencyStopped(_)));
    let error = match &result {
        Ok(Some(res)) if res.is_error => Some("The MCP tool reported an execution error".into()),
        Err(err) => Some(redact(&err.to_string()).into_owned()),
        _ => None,
    };
    let db = db.lock().unwrap_or_else(|e| e.into_inner());
    let updated = if emergency_stopped {
        claim.finish_with_status(&db, ApprovalStatus::EmergencyStopped, error.as_deref())?
    } else {
        claim.finish(&db, error.as_deref())?
    };
    let action = format!("{}:{}", updated.server_id, updated.tool_name);
    let outcome = match updated.status {
        ApprovalStatus::Denied => "denied",
        ApprovalStatus::EmergencyStopped => "emergency_stopped",
        ApprovalStatus::Failed => "execution_failed",
        _ => "executed",
    };
    record_audit_log(
        &db,
        Some(id),
        &updated.agent_id,
        &action,
        outcome,
        error.as_deref().unwrap_or(&updated.destination),
    )?;
    if emergency_stopped {
        let _ = crate::storage::audit_repo::insert_structured_audit_log(
            &db,
            crate::storage::audit_repo::NewAuditLogEntry {
                approval_id: Some(id),
                actor: "owner".into(),
                action: updated.action_label.clone(),
                tool_name: Some(action.clone()),
                destination: Some(updated.destination.clone()),
                project_id: Some(updated.project_name.clone()),
                run_id: Some(updated.run_id.clone()),
                risk_level: updated.risk_level.as_str().into(),
                outcome: "emergency_stopped".into(),
                details_json: serde_json::json!({
                    "executed": false,
                    "reason": error.as_deref().unwrap_or("emergency_stopped"),
                })
                .to_string(),
            },
        );
    }

    let tool_result = result?;
    let executed = tool_result.is_some();
    // Tool responses can echo arguments. Return the status only when a response
    // contains an error. Successful responses still receive recursive redaction.
    let tool_result = tool_result.filter(|res| !res.is_error).map(|mut res| {
        res.content = res.content.iter().map(redact_tool_result).collect();
        res.structured = res.structured.as_ref().map(redact_tool_result);
        res
    });
    Ok(ApprovalResolutionResult {
        approval: updated,
        executed,
        execution_outcome: error.unwrap_or_else(|| {
            if executed {
                format!("Approved and executed {action}.")
            } else {
                "Denied by user; tool was not executed.".into()
            }
        }),
        tool_result,
        delivery: None,
    })
}

fn redact_tool_result(value: &Value) -> Value {
    fn redact_values(value: Value) -> Value {
        match value {
            Value::String(text) => Value::String(redact(&text).into_owned()),
            Value::Array(items) => Value::Array(items.into_iter().map(redact_values).collect()),
            Value::Object(fields) => Value::Object(
                fields
                    .into_iter()
                    .map(|(key, val)| (redact(&key).into_owned(), redact_values(val)))
                    .collect(),
            ),
            value => value,
        }
    }
    redact_values(preview_arguments(value))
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

    pub(crate) async fn resolve_with_options(
        &self,
        mcp: &McpManager,
        id: i64,
        decision: ApprovalDecision,
        scoped: Option<&ScopedApprovalConfigInput>,
        agent_denies: bool,
        stop_controller: Option<&crate::governance::limits::EmergencyStopController>,
    ) -> Result<ApprovalResolutionResult, crate::NexusError> {
        resolve_mcp_approval(
            &self.0,
            mcp,
            id,
            decision,
            scoped,
            agent_denies,
            stop_controller,
        )
        .await
    }

    pub(crate) fn queue_in_generation(
        db: &Database,
        input: NewApproval,
        arguments: Value,
        project_id: Option<String>,
        local_only: bool,
        stop_generation: u64,
    ) -> Result<ApprovalRecord, DbError> {
        let record = queue_mcp_approval_in_generation(
            db,
            input,
            arguments,
            project_id,
            local_only,
            stop_generation,
        )?;
        let action = format!("{}:{}", record.server_id, record.tool_name);
        record_audit_log(
            db,
            Some(record.id),
            &record.agent_id,
            &action,
            "awaiting_approval",
            &format!("Queued approval #{} for {}", record.id, record.destination),
        )?;
        Ok(record)
    }
}

pub fn queue_diff(
    db: &Database,
    run: &str,
    agent: &str,
    project: &str,
    d: &crate::orchestrator::worktree::Diff,
) -> Result<ApprovalRecord, DbError> {
    queue_diff_in_generation(db, run, agent, project, d, 0)
}

pub(crate) fn queue_diff_in_generation(
    db: &Database,
    run: &str,
    agent: &str,
    project: &str,
    d: &crate::orchestrator::worktree::Diff,
    stop_generation: u64,
) -> Result<ApprovalRecord, DbError> {
    queue_worktree_review(db, run, agent, project, d, stop_generation, None)
}

pub(crate) fn queue_worktree_review(
    db: &Database,
    run: &str,
    agent: &str,
    project: &str,
    d: &crate::orchestrator::worktree::Diff,
    stop_generation: u64,
    coding_fence: Option<crate::tools::coding::CodingReviewFence>,
) -> Result<ApprovalRecord, DbError> {
    let tx = db.conn().unchecked_transaction()?;
    let input = NewApproval {
        origin: crate::domain::approval::ApprovalOrigin::Autonomous,
        source_label: Some("Worktree review".into()),
        run_id: run.into(),
        agent_id: agent.into(),
        project_name: redact(project).into_owned(),
        server_id: "worktree".into(),
        tool_name: "git_diff".into(),
        action_label: "Local Code Write".into(),
        destination: d.branch.clone(),
        risk_level: RiskLevel::High,
        payload_json: json!(d).to_string(),
    };
    let item = if let Some(fence) = coding_fence {
        let payload = serde_json::to_value(fence).map_err(|_| DbError::InvalidApprovalArguments)?;
        create_executable_approval_in_generation(db, input, &payload, stop_generation)?
    } else {
        create_approval_in_generation(db, input, stop_generation)?
    };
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
                origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                source_label: None,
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
            let args = json!({
                "spreadsheetId": "sub_tracker",
                "range": "Sheet1!A1",
                "values": [["Netflix", "419.00 THB"]]
            });
            queue_mcp_approval(
                &guard,
                NewApproval {
                    origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                    source_label: None,
                    run_id: "Run #0043".into(),
                    agent_id: "my-subscription".into(),
                    project_name: "Personal Workspace".into(),
                    server_id: "google-sheets".into(),
                    tool_name: "append_rows".into(),
                    action_label: "Append rows to Google Sheets".into(),
                    destination: "Google Sheets · Subscriptions".into(),
                    risk_level: RiskLevel::High,
                    payload_json: build_approval_payload("google-sheets", "append_rows", &args),
                },
                args,
                None,
                false,
            )
            .unwrap()
        };

        let mut cfg = NexusConfig::default();
        for srv in cfg.mcp_servers.values_mut() {
            srv.mode = Some(crate::config::McpServerMode::Mock);
            srv.synthetic = true;
        }
        let mcp = McpManager::from_config(&cfg);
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
                    origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                    source_label: None,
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

        let cal_args = json!({
            "title": "v0.4 Release Review",
            "start": "2026-12-20T14:00:00+07:00",
            "end": "2026-12-20T14:30:00+07:00",
            "attendees": ["alex@nexus.local", "maya@nexus.local"],
            "accessToken": "ya29.secret_oauth_token",
            "apiKey": "sk-secret123456789"
        });
        let cal_payload = build_approval_payload("google-calendar", "create_event", &cal_args);
        assert!(!cal_payload.contains("ya29.secret"));
        assert!(!cal_payload.contains("sk-secret"));
        let cal_json: Value = serde_json::from_str(&cal_payload).unwrap();
        assert_eq!(
            cal_json["previewRows"][0],
            json!(["Title", "v0.4 Release Review"])
        );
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
                "content": "# v0.1.0"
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
                "content": "# v0.1.0",
                "token": "AIzaSySecret12345678"
            }),
        );
        assert!(!drv_payload.contains("AIzaSySecret"));
        let drv_json: Value = serde_json::from_str(&drv_payload).unwrap();
        assert_eq!(
            drv_json["previewRows"][0],
            json!(["File Name", "release-notes.md"])
        );
        assert_eq!(
            drv_json["previewRows"][1],
            json!(["Destination", "NEXUS/Releases"])
        );

        let db = Mutex::new(Database::open_in_memory().unwrap());
        let created = {
            let guard = db.lock().unwrap();
            queue_mcp_approval(
                &guard,
                NewApproval {
                    origin: crate::domain::approval::ApprovalOrigin::Autonomous,
                    source_label: None,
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
                cal_args,
                None,
                false,
            )
            .unwrap()
        };

        let mut cfg = NexusConfig::default();
        for srv in cfg.mcp_servers.values_mut() {
            srv.mode = Some(crate::config::McpServerMode::Mock);
            srv.synthetic = true;
        }
        let mcp = McpManager::from_config(&cfg);
        let res =
            resolve_and_execute_approval(&db, &mcp, created.id, ApprovalDecision::ApproveOnce)
                .await
                .unwrap();
        assert!(res.executed);
        assert_eq!(
            res.tool_result.unwrap().structured.unwrap()["status"],
            "confirmed"
        );
    }
}
