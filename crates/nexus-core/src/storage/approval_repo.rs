use crate::db::{Database, DbError, now_unix};
use crate::domain::approval::*;
use crate::redact::redact;
use rusqlite::{OptionalExtension, params};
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
