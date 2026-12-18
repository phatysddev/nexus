use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::json;

use crate::db::{Database, DbError};
use crate::domain::approval::{ApprovalRecord, NewApproval, RiskLevel};
use crate::domain::task::{AuditFinding, ExecutionPlan};
use crate::governance::approvals::{build_approval_payload, create_approval};
use crate::redact::redact;

use super::isolation::OrchestratorError;

fn severity_rank(raw: &str) -> u8 {
    match raw.trim().to_ascii_lowercase().as_str() {
        "critical" => 5,
        "high" => 4,
        "medium" => 3,
        "low" => 2,
        "info" => 1,
        _ => 0,
    }
}

fn normalize_severity(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "critical" => "Critical".into(),
        "high" => "High".into(),
        "medium" => "Medium".into(),
        "low" => "Low".into(),
        "info" => "Info".into(),
        _ => "Medium".into(),
    }
}

/// Deduplicates overlapping findings across external agents, promotes the highest
/// severity, merges `reported_by`, and sorts by severity descending.
pub fn deduplicate_and_sort_findings(findings: Vec<AuditFinding>) -> Vec<AuditFinding> {
    let mut map: BTreeMap<(String, String), AuditFinding> = BTreeMap::new();

    for item in findings {
        let key = (
            item.file.trim().to_ascii_lowercase(),
            item.finding.trim().to_ascii_lowercase(),
        );
        let sev = normalize_severity(&item.severity);
        let clean_finding = redact(&item.finding).into_owned();
        let clean_rec = redact(&item.recommendation).into_owned();

        if let Some(existing) = map.get_mut(&key) {
            if severity_rank(&sev) > severity_rank(&existing.severity) {
                existing.severity = sev;
            }
            if existing.recommendation.is_empty() && !clean_rec.is_empty() {
                existing.recommendation = clean_rec;
            }
            for agent in item.reported_by {
                if !existing.reported_by.contains(&agent) {
                    existing.reported_by.push(agent);
                }
            }
        } else {
            map.insert(
                key,
                AuditFinding {
                    severity: sev,
                    finding: clean_finding,
                    file: item.file.trim().to_string(),
                    recommendation: clean_rec,
                    reported_by: item.reported_by,
                },
            );
        }
    }

    let mut list: Vec<AuditFinding> = map.into_values().collect();
    list.sort_by(|a, b| {
        severity_rank(&b.severity)
            .cmp(&severity_rank(&a.severity))
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.finding.cmp(&b.finding))
    });
    list
}

/// Writes consolidated Markdown and JSON audit reports under `artifacts/audits/`.
pub fn save_audit_report(
    artifacts_dir: &Path,
    task_id: &str,
    plan: &ExecutionPlan,
    findings: &[AuditFinding],
) -> Result<(PathBuf, String), OrchestratorError> {
    let audits_dir = artifacts_dir.join("audits");
    fs::create_dir_all(&audits_dir)?;

    let mut md = String::new();
    md.push_str(&format!("# {}\n\n", redact(&plan.title)));
    md.push_str(&format!("- **Project:** {}\n", redact(&plan.project_name)));
    md.push_str(&format!(
        "- **Workspace Policy:** `{}`\n",
        plan.workspace_access.as_str()
    ));
    md.push_str(&format!("- **Planner Model:** `{}`\n", plan.model_used));
    md.push_str(&format!(
        "- **Deduplicated Findings:** {}\n\n",
        findings.len()
    ));

    if findings.is_empty() {
        md.push_str("No security findings were reported.\n");
    } else {
        md.push_str("| Severity | Finding | File | Recommendation | Reported By |\n");
        md.push_str("| --- | --- | --- | --- | --- |\n");
        for f in findings {
            md.push_str(&format!(
                "| {} | {} | `{}` | {} | {} |\n",
                f.severity,
                f.finding.replace('|', "\\|"),
                f.file.replace('|', "\\|"),
                f.recommendation.replace('|', "\\|"),
                f.reported_by.join(", ")
            ));
        }
    }

    let safe_md = redact(&md).into_owned();
    let md_path = audits_dir.join(format!("{task_id}-report.md"));
    fs::write(&md_path, &safe_md)?;

    let json_path = audits_dir.join(format!("{task_id}-report.json"));
    let json_body = serde_json::to_string_pretty(&json!({
        "taskId": task_id,
        "title": redact(&plan.title),
        "project": redact(&plan.project_name),
        "workspaceAccess": plan.workspace_access.as_str(),
        "findings": findings,
    }))
    .unwrap_or_else(|_| "{}".into());
    fs::write(json_path, redact(&json_body).as_ref())?;

    Ok((md_path, safe_md))
}

/// Submits a Google Sheets `append_rows` pending approval (`High Risk · External Write`)
/// containing redacted `DATA PREVIEW` rows with zero raw code or credentials.
pub fn queue_sheets_export_approval(
    db: &Mutex<Database>,
    task_id: &str,
    project_name: &str,
    findings: &[AuditFinding],
) -> Result<ApprovalRecord, DbError> {
    let mut rows = vec![json!([
        "Severity",
        "Finding",
        "File",
        "Recommendation",
        "Reported By"
    ])];
    for f in findings {
        rows.push(json!([
            f.severity,
            redact(&f.finding),
            redact(&f.file),
            redact(&f.recommendation),
            f.reported_by.join(", ")
        ]));
    }

    let spreadsheet = format!("{project_name} Security Audit");
    let args = json!({
        "spreadsheetId": spreadsheet,
        "range": "Audit Findings!A1",
        "values": rows,
    });
    let payload_json = build_approval_payload("google-sheets", "append_rows", &args);

    let guard = db.lock().unwrap_or_else(|e| e.into_inner());
    create_approval(
        &guard,
        NewApproval {
            run_id: task_id.to_string(),
            agent_id: "nexus-orchestrator".to_string(),
            project_name: project_name.to_string(),
            server_id: "google-sheets".to_string(),
            tool_name: "append_rows".to_string(),
            action_label: "Export Security Audit Findings to Google Sheets".to_string(),
            destination: format!("Google Sheets · {spreadsheet} (Audit Findings!A1)"),
            risk_level: RiskLevel::High,
            payload_json,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::WorkspaceAccess;
    use tempfile::TempDir;

    #[test]
    fn deduplicates_promotes_severity_sorts_and_queues_sheets_approval() {
        let dir = TempDir::new().unwrap();
        let findings = vec![
            AuditFinding {
                severity: "Low".into(),
                finding: "Debug header".into(),
                file: "src/http.rs".into(),
                recommendation: "Strip header".into(),
                reported_by: vec!["antigravity".into()],
            },
            AuditFinding {
                severity: "High".into(),
                finding: "Missing CSRF check".into(),
                file: "src/auth.rs".into(),
                recommendation: "Validate token".into(),
                reported_by: vec!["codex".into()],
            },
            AuditFinding {
                severity: "Critical".into(),
                finding: "Missing CSRF check".into(),
                file: "src/auth.rs".into(),
                recommendation: "".into(),
                reported_by: vec!["claude_code".into()],
            },
        ];

        let merged = deduplicate_and_sort_findings(findings);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].severity, "Critical");
        assert_eq!(merged[0].reported_by, ["codex", "claude_code"]);
        assert_eq!(merged[1].severity, "Low");

        let plan = ExecutionPlan {
            goal_prompt: "Audit Proovexa and export to Google Sheets".into(),
            title: "Security Audit & Export · Proovexa".into(),
            project_id: Some("proovexa".into()),
            project_name: "Proovexa".into(),
            workspace_path: dir.path().display().to_string(),
            workspace_access: WorkspaceAccess::ReadOnly,
            export_to_sheets: true,
            model_used: "openai/gpt-6.2-sol".into(),
            brain_sources: vec![],
            sub_tasks: vec![],
        };
        let (md_path, md) = save_audit_report(dir.path(), "task-001", &plan, &merged).unwrap();
        assert!(md_path.is_file());
        assert!(md.contains("Critical"));
        assert!(md.contains("Missing CSRF check"));

        let db = Mutex::new(Database::open_in_memory().unwrap());
        let approval = queue_sheets_export_approval(&db, "task-001", "Proovexa", &merged).unwrap();
        assert_eq!(approval.risk_level, RiskLevel::High);
        assert_eq!(approval.server_id, "google-sheets");
        assert_eq!(approval.tool_name, "append_rows");
        assert!(approval.payload_json.contains("previewRows"));
        assert!(approval.payload_json.contains("excludedSecrets"));
    }
}
