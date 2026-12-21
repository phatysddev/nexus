use chrono::{DateTime, Utc};
use rusqlite::{params, types::Value};

use super::sqlite::{Database, Result, now_unix};
use crate::domain::approval::{AuditLogEntry, AuditLogPage, AuditLogQuery};
use crate::redact::redact;

/// Structured input for writing a redacted entry into `audit_log`.
#[derive(Debug, Clone)]
pub struct NewAuditLogEntry {
    pub approval_id: Option<i64>,
    pub actor: String,
    pub action: String,
    pub tool_name: Option<String>,
    pub destination: Option<String>,
    pub project_id: Option<String>,
    pub run_id: Option<String>,
    pub risk_level: String,
    pub outcome: String,
    pub details_json: String,
}

fn ts_to_iso(ts: i64) -> String {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_else(|| Utc::now().to_rfc3339())
}

fn derive_agent_id(actor: &str) -> &str {
    actor.strip_prefix("agent:").unwrap_or(actor)
}

/// Inserts a structured entry into `audit_log`, filling both legacy and v9 columns
/// and strictly redacting all text/JSON fields before persistence.
pub fn insert_structured_audit_log(
    db: &Database,
    entry: NewAuditLogEntry,
) -> Result<AuditLogEntry> {
    let ts = now_unix();
    let timestamp = Utc::now().to_rfc3339();
    let actor = redact(&entry.actor).into_owned();
    let action = redact(&entry.action).into_owned();
    let tool_name = entry.tool_name.as_deref().map(|s| redact(s).into_owned());
    let destination = entry.destination.as_deref().map(|s| redact(s).into_owned());
    let project_id = entry.project_id.as_deref().map(|s| redact(s).into_owned());
    let run_id = entry.run_id.as_deref().map(|s| redact(s).into_owned());
    let risk_level = entry.risk_level.trim().to_ascii_lowercase();
    let outcome = entry.outcome.trim().to_ascii_lowercase();
    let details_json = redact(&entry.details_json).into_owned();
    let agent_id = derive_agent_id(&actor).to_string();

    db.conn().execute(
        "INSERT INTO audit_log (
            ts, approval_id, agent_id, action, outcome, detail,
            timestamp, actor, tool_name, destination, project_id, run_id, risk_level, details_json
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            ts,
            entry.approval_id,
            agent_id,
            action,
            outcome,
            details_json,
            timestamp,
            actor,
            tool_name,
            destination,
            project_id,
            run_id,
            risk_level,
            details_json,
        ],
    )?;

    Ok(AuditLogEntry {
        id: db.conn().last_insert_rowid(),
        timestamp,
        actor,
        action,
        tool_name,
        destination,
        project_id,
        run_id,
        risk_level,
        outcome,
        details_json,
    })
}

fn row_to_structured_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<AuditLogEntry> {
    let ts: i64 = row.get(1)?;
    let agent_id: String = row.get(2)?;
    let action: String = row.get(3)?;
    let outcome: String = row.get(4)?;
    let detail: String = row.get(5)?;
    let timestamp_opt: Option<String> = row.get(6)?;
    let actor_opt: Option<String> = row.get(7)?;
    let tool_name: Option<String> = row.get(8)?;
    let destination: Option<String> = row.get(9)?;
    let project_id: Option<String> = row.get(10)?;
    let run_id: Option<String> = row.get(11)?;
    let risk_opt: Option<String> = row.get(12)?;
    let details_opt: Option<String> = row.get(13)?;

    Ok(AuditLogEntry {
        id: row.get(0)?,
        timestamp: timestamp_opt.unwrap_or_else(|| ts_to_iso(ts)),
        actor: actor_opt.unwrap_or_else(|| {
            if agent_id == "owner" || agent_id == "scheduler" || agent_id.starts_with("scoped_rule:")
            {
                agent_id
            } else {
                format!("agent:{agent_id}")
            }
        }),
        action,
        tool_name,
        destination,
        project_id,
        run_id,
        risk_level: risk_opt.unwrap_or_else(|| "low".into()),
        outcome,
        details_json: details_opt.unwrap_or(detail),
    })
}

fn build_where_clauses(query: &AuditLogQuery) -> (String, Vec<Value>) {
    let mut clauses: Vec<String> = Vec::new();
    let mut binds: Vec<Value> = Vec::new();

    if let Some(ref actor) = query.actor {
        let trimmed = actor.trim();
        if !trimmed.is_empty() && trimmed != "all" {
            let bare = trimmed.strip_prefix("agent:").unwrap_or(trimmed);
            clauses.push(
                "(COALESCE(actor, agent_id) = ? OR agent_id = ? OR COALESCE(actor, '') = ?)"
                    .to_string(),
            );
            binds.push(Value::Text(trimmed.to_string()));
            binds.push(Value::Text(bare.to_string()));
            binds.push(Value::Text(format!("agent:{bare}")));
        }
    }
    if let Some(ref risk) = query.risk_level {
        let trimmed = risk.trim().to_ascii_lowercase();
        if !trimmed.is_empty() && trimmed != "all" {
            clauses.push("LOWER(COALESCE(risk_level, 'low')) = ?".to_string());
            binds.push(Value::Text(trimmed));
        }
    }
    if let Some(ref outcome) = query.outcome {
        let trimmed = outcome.trim().to_ascii_lowercase();
        if !trimmed.is_empty() && trimmed != "all" {
            clauses.push("LOWER(outcome) = ?".to_string());
            binds.push(Value::Text(trimmed));
        }
    }
    if let Some(ref from_date) = query.from_date {
        let trimmed = from_date.trim();
        if !trimmed.is_empty() {
            clauses.push("COALESCE(timestamp, datetime(ts, 'unixepoch')) >= ?".to_string());
            binds.push(Value::Text(trimmed.to_string()));
        }
    }
    if let Some(ref to_date) = query.to_date {
        let trimmed = to_date.trim();
        if !trimmed.is_empty() {
            let upper = if trimmed.len() == 10 {
                format!("{trimmed}T23:59:59.999Z")
            } else {
                trimmed.to_string()
            };
            clauses.push("COALESCE(timestamp, datetime(ts, 'unixepoch')) <= ?".to_string());
            binds.push(Value::Text(upper));
        }
    }
    if let Some(ref search) = query.search {
        let trimmed = search.trim();
        if !trimmed.is_empty() {
            let like = format!("%{trimmed}%");
            clauses.push(
                "(action LIKE ? OR COALESCE(tool_name, '') LIKE ? OR COALESCE(destination, '') LIKE ? OR COALESCE(actor, agent_id) LIKE ? OR COALESCE(details_json, detail) LIKE ?)".to_string(),
            );
            for _ in 0..5 {
                binds.push(Value::Text(like.clone()));
            }
        }
    }

    if clauses.is_empty() {
        (String::new(), binds)
    } else {
        (format!("WHERE {}", clauses.join(" AND ")), binds)
    }
}

pub fn query_audit_log(db: &Database, query: &AuditLogQuery) -> Result<AuditLogPage> {
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0);
    let (where_sql, binds) = build_where_clauses(query);

    let count_sql = format!("SELECT COUNT(*) FROM audit_log {where_sql}");
    let total: i64 = db.conn().query_row(
        &count_sql,
        rusqlite::params_from_iter(binds.iter()),
        |r| r.get(0),
    )?;

    let mut page_binds = binds;
    page_binds.push(Value::Integer(limit as i64));
    page_binds.push(Value::Integer(offset as i64));

    let select_sql = format!(
        "SELECT id, ts, agent_id, action, outcome, detail,
                timestamp, actor, tool_name, destination, project_id, run_id, risk_level, details_json
         FROM audit_log
         {where_sql}
         ORDER BY id DESC
         LIMIT ? OFFSET ?"
    );
    let mut stmt = db.conn().prepare(&select_sql)?;
    let entries = stmt
        .query_map(
            rusqlite::params_from_iter(page_binds.iter()),
            row_to_structured_entry,
        )?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(AuditLogPage {
        entries,
        total: total.max(0) as usize,
        limit,
        offset,
    })
}

fn needs_formula_prefix(field: &str) -> bool {
    let mut chars = field.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r') {
        return true;
    }
    if (first.is_whitespace() || first.is_control())
        && let Some(next) = chars.find(|c| !c.is_whitespace() && !c.is_control())
    {
        return matches!(next, '=' | '+' | '-' | '@');
    }
    false
}

/// Neutralizes spreadsheet formula triggers and applies RFC 4180 CSV quoting.
pub fn sanitize_csv_cell(field: &str) -> String {
    let neutralized;
    let value = if needs_formula_prefix(field) {
        neutralized = format!("'{field}");
        neutralized.as_str()
    } else {
        field
    };
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn csv_escape(field: &str) -> String {
    sanitize_csv_cell(field)
}

/// Exports filtered audit log entries as JSON or CSV, re-redacting the entire payload
/// as defense-in-depth before returning.
pub fn export_audit_log(
    db: &Database,
    query: &AuditLogQuery,
    format: &str,
) -> Result<String> {
    let mut export_query = query.clone();
    export_query.limit = Some(query.limit.unwrap_or(500).clamp(1, 10_000));
    export_query.offset = Some(query.offset.unwrap_or(0));
    let page = query_audit_log(db, &export_query)?;

    let raw = match format.trim().to_ascii_lowercase().as_str() {
        "csv" => {
            let mut out = String::from(
                "id,timestamp,actor,action,tool_name,destination,project_id,run_id,risk_level,outcome,details_json\n",
            );
            for e in &page.entries {
                let row = [
                    e.id.to_string(),
                    csv_escape(&e.timestamp),
                    csv_escape(&e.actor),
                    csv_escape(&e.action),
                    csv_escape(e.tool_name.as_deref().unwrap_or("")),
                    csv_escape(e.destination.as_deref().unwrap_or("")),
                    csv_escape(e.project_id.as_deref().unwrap_or("")),
                    csv_escape(e.run_id.as_deref().unwrap_or("")),
                    csv_escape(&e.risk_level),
                    csv_escape(&e.outcome),
                    csv_escape(&e.details_json),
                ];
                out.push_str(&row.join(","));
                out.push('\n');
            }
            out
        }
        _ => serde_json::to_string_pretty(&page.entries).unwrap_or_else(|_| "[]".into()),
    };

    Ok(redact(&raw).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_log_redacts_secrets_filters_and_exports_csv_and_json() {
        let db = Database::open_in_memory().unwrap();
        let entry1 = insert_structured_audit_log(
            &db,
            NewAuditLogEntry {
                approval_id: Some(1),
                actor: "agent:sec-audit-codex".into(),
                action: "export_findings".into(),
                tool_name: Some("sheets:append".into()),
                destination: Some("sheet-123".into()),
                project_id: Some("proovexa".into()),
                run_id: Some("run-1".into()),
                risk_level: "medium".into(),
                outcome: "approved_scoped".into(),
                details_json: r#"{"keys":["sk-1234567890abcdef","AIzaSySecretKey123456","sk-ant-api03-abcdef12345","ya29.a0AfH6SMBxSecret","nxr_1234567890abcdef"]}"#.into(),
            },
        )
        .unwrap();

        insert_structured_audit_log(
            &db,
            NewAuditLogEntry {
                approval_id: None,
                actor: "owner".into(),
                action: "revoke_scoped_approval".into(),
                tool_name: None,
                destination: Some("scope-abc".into()),
                project_id: None,
                run_id: None,
                risk_level: "high".into(),
                outcome: "revoked".into(),
                details_json: r#"{"reason":"rotation"}"#.into(),
            },
        )
        .unwrap();

        for secret in [
            "sk-1234567890abcdef",
            "AIzaSySecretKey123456",
            "sk-ant-api03-abcdef12345",
            "ya29.a0AfH6SMBxSecret",
            "nxr_1234567890abcdef",
        ] {
            assert!(!entry1.details_json.contains(secret), "leaked {secret}");
        }
        assert!(entry1.details_json.contains("[REDACTED]"));

        let filtered = query_audit_log(
            &db,
            &AuditLogQuery {
                actor: Some("sec-audit-codex".into()),
                outcome: Some("approved_scoped".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.entries[0].action, "export_findings");

        let json_out = export_audit_log(&db, &AuditLogQuery::default(), "json").unwrap();
        assert!(json_out.contains("revoke_scoped_approval"));
        assert!(!json_out.contains("sk-1234567890abcdef"));
        assert!(!json_out.contains("nxr_1234567890abcdef"));

        let csv_out = export_audit_log(&db, &AuditLogQuery::default(), "csv").unwrap();
        assert!(csv_out.starts_with("id,timestamp,actor,action,"));
        assert!(csv_out.contains("approved_scoped"));
        assert!(csv_out.contains("revoked"));
        assert!(!csv_out.contains("ya29.a0AfH6SMBxSecret"));
    }

    #[test]
    fn csv_export_neutralizes_formula_injection_and_preserves_json() {
        assert_eq!(sanitize_csv_cell("=cmd|'/C calc'!A0"), "'=cmd|'/C calc'!A0");
        assert_eq!(sanitize_csv_cell("+SUM(A1:A2)"), "'+SUM(A1:A2)");
        assert_eq!(sanitize_csv_cell("-1+1"), "'-1+1");
        assert_eq!(sanitize_csv_cell("@SUM(A1:A2)"), "'@SUM(A1:A2)");
        assert_eq!(sanitize_csv_cell("  =1+1"), "'  =1+1");
        assert_eq!(sanitize_csv_cell("\t=1+1"), "'\t=1+1");
        assert_eq!(sanitize_csv_cell("\r=1+1"), "\"'\r=1+1\"");
        assert_eq!(sanitize_csv_cell("safe,value"), "\"safe,value\"");
        assert_eq!(sanitize_csv_cell("plain text"), "plain text");

        let db = Database::open_in_memory().unwrap();
        for (actor, dest) in [
            ("=cmd|'/C calc'!A0", "+SUM(A1:A2)"),
            ("-1+1", "@SUM(1,2)"),
            ("  =1+1", "safe"),
        ] {
            insert_structured_audit_log(
                &db,
                NewAuditLogEntry {
                    approval_id: None,
                    actor: actor.into(),
                    action: "audit_test".into(),
                    tool_name: None,
                    destination: Some(dest.into()),
                    project_id: None,
                    run_id: None,
                    risk_level: "low".into(),
                    outcome: "allowed".into(),
                    details_json: "{}".into(),
                },
            )
            .unwrap();
        }

        let csv = export_audit_log(&db, &AuditLogQuery::default(), "csv").unwrap();
        assert!(csv.contains("'=cmd|'/C calc'!A0"));
        assert!(csv.contains("'+SUM(A1:A2)"));
        assert!(csv.contains("'-1+1"));
        assert!(csv.contains("\"'@SUM(1,2)\""));
        assert!(csv.contains("'  =1+1"));

        let json_out = export_audit_log(&db, &AuditLogQuery::default(), "json").unwrap();
        let parsed: Vec<serde_json::Value> = serde_json::from_str(&json_out).unwrap();
        assert!(parsed.iter().any(|e| e["actor"] == "=cmd|'/C calc'!A0"));
        assert!(parsed.iter().any(|e| e["destination"] == "+SUM(A1:A2)"));
        assert!(parsed.iter().any(|e| e["actor"] == "  =1+1"));
    }
}
