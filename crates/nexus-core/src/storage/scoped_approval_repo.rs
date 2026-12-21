use chrono::Utc;
use rusqlite::{OptionalExtension, params};

use super::sqlite::{Database, DbError, Result};
use crate::domain::approval::ScopedApprovalRule;
use crate::redact::redact;

pub fn now_iso_utc() -> String {
    Utc::now().to_rfc3339()
}

pub fn generate_rule_id() -> String {
    let nanos = Utc::now().timestamp_nanos_opt().unwrap_or(0);
    let rand_part: u32 = rand::random();
    format!("scope-{nanos:x}-{rand_part:08x}")
}

fn row_to_rule(row: &rusqlite::Row<'_>) -> rusqlite::Result<ScopedApprovalRule> {
    let active_int: i64 = row.get(9)?;
    Ok(ScopedApprovalRule {
        id: row.get(0)?,
        agent_id: row.get(1)?,
        project_id: row.get(2)?,
        tool_name: row.get(3)?,
        action_kind: row.get(4)?,
        destination_pattern: row.get(5)?,
        max_uses: row.get(6)?,
        uses_count: row.get(7)?,
        expires_at: row.get(8)?,
        active: active_int != 0,
        created_at: row.get(10)?,
        revoked_at: row.get(11)?,
        created_from_approval_id: row.get(12)?,
    })
}

pub(crate) fn insert_scoped_approval(
    db: &Database,
    rule: &ScopedApprovalRule,
    target_key: &str,
) -> Result<ScopedApprovalRule> {
    let clean_dest = redact(&rule.destination_pattern).into_owned();
    let created_at = if rule.created_at.trim().is_empty() {
        now_iso_utc()
    } else {
        rule.created_at.clone()
    };
    db.conn().execute(
        "INSERT INTO scoped_approvals (
            id, agent_id, project_id, tool_name, action_kind, destination_pattern,
            max_uses, uses_count, expires_at, active, created_at, revoked_at, created_from_approval_id, target_key
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            rule.id,
            rule.agent_id,
            rule.project_id,
            rule.tool_name,
            rule.action_kind,
            clean_dest,
            rule.max_uses,
            rule.uses_count,
            rule.expires_at,
            if rule.active { 1_i64 } else { 0_i64 },
            created_at,
            rule.revoked_at,
            rule.created_from_approval_id,
            target_key,
        ],
    )?;
    get_scoped_approval(db, &rule.id)?
        .ok_or_else(|| DbError::Sqlite(rusqlite::Error::QueryReturnedNoRows))
}

pub fn get_scoped_approval(db: &Database, id: &str) -> Result<Option<ScopedApprovalRule>> {
    db.conn()
        .query_row(
            "SELECT id, agent_id, project_id, tool_name, action_kind, destination_pattern,
                    max_uses, uses_count, expires_at, active, created_at, revoked_at, created_from_approval_id
             FROM scoped_approvals WHERE id = ?1",
            params![id],
            row_to_rule,
        )
        .optional()
        .map_err(Into::into)
}

pub fn list_scoped_approvals(
    db: &Database,
    include_inactive: bool,
) -> Result<Vec<ScopedApprovalRule>> {
    db.conn().execute(
        "UPDATE scoped_approvals SET active = 0
         WHERE active = 1 AND expires_at IS NOT NULL
           AND NOT COALESCE(julianday(expires_at) > julianday('now'), 0)",
        [],
    )?;
    let sql = if include_inactive {
        "SELECT id, agent_id, project_id, tool_name, action_kind, destination_pattern,
                max_uses, uses_count, expires_at, active, created_at, revoked_at, created_from_approval_id
         FROM scoped_approvals
         ORDER BY active DESC, created_at DESC"
    } else {
        "SELECT id, agent_id, project_id, tool_name, action_kind, destination_pattern,
                max_uses, uses_count, expires_at, active, created_at, revoked_at, created_from_approval_id
         FROM scoped_approvals
         WHERE active = 1
         ORDER BY created_at DESC"
    };
    let mut stmt = db.conn().prepare(sql)?;
    let rows = stmt
        .query_map([], row_to_rule)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn find_active_candidates(
    db: &Database,
    agent_id: &str,
    tool_name: &str,
    target_key: &str,
) -> Result<Vec<ScopedApprovalRule>> {
    let mut stmt = db.conn().prepare(
        "SELECT id, agent_id, project_id, tool_name, action_kind, destination_pattern,
                max_uses, uses_count, expires_at, active, created_at, revoked_at, created_from_approval_id
         FROM scoped_approvals
         WHERE active = 1
           AND agent_id = ?1 AND tool_name = ?2 AND target_key = ?3
           AND (max_uses IS NULL OR (max_uses > 0 AND uses_count < max_uses))
           AND (max_uses IS NOT NULL OR expires_at IS NOT NULL)
           AND (expires_at IS NULL OR julianday(expires_at) > julianday('now'))
         ORDER BY created_at ASC",
    )?;
    let rows = stmt
        .query_map(params![agent_id, tool_name, target_key], row_to_rule)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Atomically increments `uses_count` if the rule is still active and has remaining uses,
/// deactivating it if `uses_count + 1 >= max_uses`.
pub fn consume_scoped_approval_use(db: &Database, id: &str) -> Result<Option<ScopedApprovalRule>> {
    let affected = db.conn().execute(
        "UPDATE scoped_approvals
         SET uses_count = uses_count + 1,
             active = CASE
                 WHEN max_uses IS NOT NULL AND (uses_count + 1) >= max_uses THEN 0
                 ELSE active
             END
         WHERE id = ?1
           AND active = 1
           AND (max_uses IS NULL OR (max_uses > 0 AND uses_count < max_uses))
           AND (max_uses IS NOT NULL OR expires_at IS NOT NULL)
           AND (expires_at IS NULL OR julianday(expires_at) > julianday('now'))",
        params![id],
    )?;
    if affected == 0 {
        return Ok(None);
    }
    get_scoped_approval(db, id)
}

pub fn revoke_scoped_approval_row(db: &Database, id: &str) -> Result<Option<ScopedApprovalRule>> {
    let now = now_iso_utc();
    let affected = db.conn().execute(
        "UPDATE scoped_approvals
         SET active = 0, revoked_at = COALESCE(revoked_at, ?2)
         WHERE id = ?1 AND revoked_at IS NULL",
        params![id, now],
    )?;
    if affected == 0 {
        return get_scoped_approval(db, id);
    }
    get_scoped_approval(db, id)
}

pub fn revoke_all_scoped_approvals_rows(db: &Database) -> Result<usize> {
    let now = now_iso_utc();
    let affected = db.conn().execute(
        "UPDATE scoped_approvals
         SET active = 0, revoked_at = COALESCE(revoked_at, ?1)
         WHERE revoked_at IS NULL AND (active = 1 OR created_from_approval_id IN (
            SELECT id FROM approvals WHERE status = 'executing'
         ))",
        params![now],
    )?;
    Ok(affected)
}

/// A new grant is staged while the initiating approval executes.
pub(crate) fn settle_scoped_approval(db: &Database, id: &str, succeeded: bool) -> Result<()> {
    if succeeded {
        db.conn().execute(
            "UPDATE scoped_approvals SET active = 1 WHERE id = ?1 AND revoked_at IS NULL
             AND (expires_at IS NULL OR julianday(expires_at) > julianday('now'))",
            params![id],
        )?;
    } else {
        db.conn()
            .execute("DELETE FROM scoped_approvals WHERE id = ?1", params![id])?;
    }
    Ok(())
}
