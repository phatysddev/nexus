use crate::db::{Database, DbError, now_unix};
use crate::domain::approval::*;
use crate::redact::redact;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
fn row_to_approval(row: &rusqlite::Row<'_>) -> rusqlite::Result<ApprovalRecord> {
    let risk_raw: String = row.get(8)?;
    let status_raw: String = row.get(9)?;
    let stop_generation: i64 = row.get(14)?;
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
        execution_error: row.get(13)?,
        stop_generation: stop_generation.max(0) as u64,
        origin: ApprovalOrigin::parse(&row.get::<_, String>(15)?),
        source_label: row.get(16)?,
    })
}

/// Inserts a new `pending` approval row, redacting any secret patterns in text/payload fields.
pub fn create_approval(db: &Database, input: NewApproval) -> Result<ApprovalRecord, DbError> {
    insert_approval(db, input, None, 0)
}

pub(crate) fn create_approval_in_generation(
    db: &Database,
    input: NewApproval,
    stop_generation: u64,
) -> Result<ApprovalRecord, DbError> {
    insert_approval(db, input, None, stop_generation)
}

pub(crate) fn create_executable_approval_in_generation(
    db: &Database,
    input: NewApproval,
    execution_args: &Value,
    stop_generation: u64,
) -> Result<ApprovalRecord, DbError> {
    if !execution_args.is_object() {
        return Err(DbError::InvalidApprovalArguments);
    }
    insert_approval(db, input, Some(execution_args.to_string()), stop_generation)
}

fn insert_approval(
    db: &Database,
    mut input: NewApproval,
    execution_args_json: Option<String>,
    stop_generation: u64,
) -> Result<ApprovalRecord, DbError> {
    crate::governance::origin::apply(&mut input);
    db.conn().execute(
        "INSERT INTO approvals
            (run_id, agent_id, project_name, server_id, tool_name, action_label, destination,
             risk_level, status, preview_payload_json, created_at, execution_args_json, stop_generation,
             origin, source_label)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            input.run_id,
            input.agent_id,
            input.project_name,
            input.server_id,
            input.tool_name,
            redact(&input.action_label),
            redact(&input.destination),
            input.risk_level.as_str(),
            redact(&input.payload_json),
            now_unix(),
            execution_args_json,
            stop_generation.min(i64::MAX as u64) as i64,
            input.origin.as_str(),
            input.source_label,
        ],
    )?;
    get_required_approval(db, db.conn().last_insert_rowid())
}

fn get_required_approval(db: &Database, id: i64) -> Result<ApprovalRecord, DbError> {
    get_approval(db, id)?.ok_or_else(|| DbError::Sqlite(rusqlite::Error::QueryReturnedNoRows))
}

/// Returns only the executable payload associated with the claim acquired by this resolver.
pub(crate) fn claimed_execution_args(
    db: &Database,
    id: i64,
    key: &str,
) -> Result<Option<Value>, DbError> {
    let raw: Option<String> = db.conn().query_row(
        "SELECT execution_args_json FROM approvals
         WHERE id = ?1 AND status = 'executing' AND idempotency_key = ?2",
        params![id, key],
        |row| row.get(0),
    )?;
    raw.map(|raw| serde_json::from_str(&raw).map_err(|_| DbError::InvalidApprovalArguments))
        .transpose()
}

pub(crate) fn coding_review_fence(
    db: &Database,
    id: i64,
) -> Result<crate::tools::coding::CodingReviewFence, DbError> {
    let raw: Option<String> = db.conn().query_row(
        "SELECT execution_args_json FROM approvals
         WHERE id = ?1 AND status = 'pending' AND server_id = 'worktree' AND tool_name = 'git_diff'",
        [id],
        |row| row.get(0),
    )?;
    raw.and_then(|value| serde_json::from_str(&value).ok())
        .ok_or(DbError::InvalidApprovalArguments)
}

pub(crate) fn claim_approval(db: &Database, id: i64, key: &str) -> Result<(), DbError> {
    let affected = db.conn().execute(
        "UPDATE approvals SET status = 'executing', idempotency_key = ?2
         WHERE id = ?1 AND status = 'pending'",
        params![id, key],
    )?;
    if affected == 0 {
        return Err(DbError::ApprovalConflict(id));
    }
    Ok(())
}

pub(crate) fn finish_approval(
    db: &Database,
    id: i64,
    key: &str,
    status: ApprovalStatus,
    error: Option<&str>,
) -> Result<ApprovalRecord, DbError> {
    let changed = db.conn().execute(
        "UPDATE approvals SET status = ?3, resolved_at = ?4, execution_error = ?5,
             execution_args_json = NULL
         WHERE id = ?1 AND status = 'executing' AND idempotency_key = ?2",
        params![id, key, status.as_str(), now_unix(), error.map(redact)],
    )?;
    if changed == 0 {
        return Err(DbError::ApprovalConflict(id));
    }
    get_required_approval(db, id)
}

const APPROVAL_COLUMNS: &str = "id, run_id, agent_id, project_name, server_id, tool_name, action_label, destination, risk_level, status, preview_payload_json, created_at, resolved_at, execution_error, stop_generation, origin, source_label";

/// Lists approval records filtered by `"pending"`, `"history"`, or `"all"` / `None`.
pub fn list_approvals(
    db: &Database,
    status_filter: Option<&str>,
) -> Result<Vec<ApprovalRecord>, DbError> {
    list_approvals_by_origin(db, status_filter, None)
}

/// Lists approvals filtered by status bucket and, optionally, by origin channel.
pub fn list_approvals_by_origin(
    db: &Database,
    status_filter: Option<&str>,
    origin: Option<ApprovalOrigin>,
) -> Result<Vec<ApprovalRecord>, DbError> {
    let (status_clause, order) = match status_filter
        .map(|s| s.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("pending") => ("status = 'pending'", "created_at DESC, id DESC"),
        Some("history") => (
            "status != 'pending'",
            "COALESCE(resolved_at, created_at) DESC, id DESC",
        ),
        _ => ("1 = 1", "created_at DESC, id DESC"),
    };
    let sql = format!(
        "SELECT {APPROVAL_COLUMNS} FROM approvals
         WHERE {status_clause} AND (?1 IS NULL OR origin = ?1)
         ORDER BY {order}"
    );
    let mut stmt = db.conn().prepare(&sql)?;
    let rows = stmt
        .query_map(params![origin.map(ApprovalOrigin::as_str)], row_to_approval)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get_approval(db: &Database, id: i64) -> Result<Option<ApprovalRecord>, DbError> {
    db.conn()
        .query_row(
            &format!("SELECT {APPROVAL_COLUMNS} FROM approvals WHERE id = ?1"),
            params![id],
            row_to_approval,
        )
        .optional()
        .map_err(DbError::from)
}

/// Reconciles all `executing` approvals in SQLite during `emergency_stop_all()`.
pub fn cancel_executing_approvals_for_emergency_stop(
    db: &Database,
    now: i64,
) -> Result<usize, DbError> {
    let changed = db.conn().execute(
        "UPDATE approvals
         SET status = 'emergency_stopped',
             resolved_at = COALESCE(resolved_at, ?1),
             execution_error = 'emergency_stopped',
             execution_args_json = NULL
         WHERE status = 'executing'",
        params![now],
    )?;
    Ok(changed)
}

/// Marks a `pending` or `executing` approval as `emergency_stopped` and wipes its executable args.
pub fn mark_approval_emergency_stopped(
    db: &Database,
    id: i64,
    reason: &str,
) -> Result<Option<ApprovalRecord>, DbError> {
    let changed = db.conn().execute(
        "UPDATE approvals
         SET status = 'emergency_stopped',
             resolved_at = COALESCE(resolved_at, ?2),
             execution_error = ?3,
             execution_args_json = NULL
         WHERE id = ?1 AND status IN ('pending', 'executing')",
        params![id, now_unix(), redact(reason)],
    )?;
    if changed == 0 {
        return get_approval(db, id);
    }
    get_approval(db, id)
}

pub fn pending_approval_count(db: &Database) -> Result<usize, DbError> {
    let count: i64 = db.conn().query_row(
        "SELECT COUNT(*) FROM approvals WHERE status = 'pending'",
        [],
        |r| r.get(0),
    )?;
    Ok(count.max(0) as usize)
}

/// Counts pending approvals for one origin channel.
pub fn pending_approval_count_by_origin(
    db: &Database,
    origin: ApprovalOrigin,
) -> Result<usize, DbError> {
    let count: i64 = db.conn().query_row(
        "SELECT COUNT(*) FROM approvals WHERE status = 'pending' AND origin = ?1",
        params![origin.as_str()],
        |r| r.get(0),
    )?;
    Ok(count.max(0) as usize)
}

/// Counts pending approvals routed to the global notification inbox.
pub fn pending_autonomous_count(db: &Database) -> Result<usize, DbError> {
    pending_approval_count_by_origin(db, ApprovalOrigin::Autonomous)
}

pub fn mark_approval_resolved(
    db: &Database,
    id: i64,
    status: ApprovalStatus,
) -> Result<ApprovalRecord, DbError> {
    let changed = db.conn().execute(
        "UPDATE approvals SET status = ?1, resolved_at = ?2, execution_args_json = NULL
         WHERE id = ?3 AND status = 'pending'",
        params![status.as_str(), now_unix(), id],
    )?;
    if changed == 0 {
        return Err(DbError::ApprovalConflict(id));
    }
    get_required_approval(db, id)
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
