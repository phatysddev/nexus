use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Deserialize;
use serde_json::json;

use crate::db::{Database, DbError};
use crate::domain::approval::{ApprovalRecord, NewApproval, RiskLevel};
use crate::domain::task::{AuditFinding, ExecutionPlan};
use crate::governance::approvals::{build_approval_payload, queue_mcp_approval_in_generation};
use crate::redact::{redact, strip_ansi};

use super::isolation::OrchestratorError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractionResult {
    pub findings: Vec<AuditFinding>,
    pub strategy: String,
    pub warning: Option<String>,
}

#[derive(Deserialize)]
struct RawFindingPayload {
    #[serde(default)]
    findings: Vec<RawFindingItem>,
}

#[derive(Deserialize)]
struct RawFindingItem {
    #[serde(default = "default_finding_severity")]
    severity: String,
    finding: String,
    #[serde(default = "default_finding_file")]
    file: String,
    #[serde(default)]
    recommendation: String,
}

fn default_finding_severity() -> String {
    "Medium".into()
}

fn default_finding_file() -> String {
    "workspace".into()
}

fn to_audit_findings(items: Vec<RawFindingItem>, agent_id: &str) -> Vec<AuditFinding> {
    items
        .into_iter()
        .filter(|f| !f.finding.trim().is_empty())
        .map(|f| AuditFinding {
            severity: normalize_severity(&f.severity),
            finding: redact(f.finding.trim()).into_owned(),
            file: f.file.trim().to_string(),
            recommendation: redact(f.recommendation.trim()).into_owned(),
            reported_by: vec![agent_id.to_string()],
        })
        .collect()
}

fn parse_json_candidate(candidate: &str, agent_id: &str) -> Option<Vec<AuditFinding>> {
    if let Ok(parsed) = serde_json::from_str::<RawFindingPayload>(candidate) {
        let items = to_audit_findings(parsed.findings, agent_id);
        if !items.is_empty() {
            return Some(items);
        }
    }
    if let Ok(items) = serde_json::from_str::<Vec<RawFindingItem>>(candidate) {
        let mapped = to_audit_findings(items, agent_id);
        if !mapped.is_empty() {
            return Some(mapped);
        }
    }
    None
}

fn extract_fenced_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut current = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_fence {
                if !current.trim().is_empty() {
                    blocks.push(std::mem::take(&mut current));
                }
                in_fence = false;
            } else {
                in_fence = true;
                current.clear();
            }
            continue;
        }
        if in_fence {
            current.push_str(line);
            current.push('\n');
        }
    }
    blocks
}

fn scan_balanced_json_candidates(text: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let open = bytes[i];
        if open != b'{' && open != b'[' {
            i += 1;
            continue;
        }
        let close = if open == b'{' { b'}' } else { b']' };
        let mut depth = 0usize;
        let mut in_str = false;
        let mut escaped = false;
        let mut j = i;
        while j < bytes.len() {
            let b = bytes[j];
            if in_str {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_str = false;
                }
            } else if b == b'"' {
                in_str = true;
            } else if b == open {
                depth += 1;
            } else if b == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    if let Some(slice) = text.get(i..=j) {
                        candidates.push(slice.to_string());
                    }
                    break;
                }
            }
            j += 1;
        }
        i += 1;
    }
    candidates
}

fn parse_markdown_table(text: &str, agent_id: &str) -> Vec<AuditFinding> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cols: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cols.len() < 4 {
            continue;
        }
        if cols[0].eq_ignore_ascii_case("severity") || cols[0].chars().all(|c| c == '-' || c == ':')
        {
            continue;
        }
        if cols[1].is_empty() {
            continue;
        }
        out.push(AuditFinding {
            severity: normalize_severity(cols[0]),
            finding: redact(cols[1]).into_owned(),
            file: cols[2].to_string(),
            recommendation: redact(cols[3]).into_owned(),
            reported_by: vec![agent_id.to_string()],
        });
    }
    out
}

fn parse_markdown_bullets(text: &str, agent_id: &str) -> Vec<AuditFinding> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let body = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("### "))
            .or_else(|| trimmed.strip_prefix("## "));
        let Some(rest) = body else {
            continue;
        };
        let lower = rest.to_ascii_lowercase();
        let matched_sev = ["critical", "high", "medium", "low", "info"]
            .into_iter()
            .find(|sev| {
                lower.contains(&format!("[{sev}]"))
                    || lower.starts_with(&format!("{sev}:"))
                    || lower.contains(&format!("**{sev}**"))
                    || lower.contains(&format!("severity: {sev}"))
            });
        let Some(sev) = matched_sev else {
            continue;
        };

        let cleaned = rest
            .replace("**", "")
            .replace("[Critical]", "")
            .replace("[High]", "")
            .replace("[Medium]", "")
            .replace("[Low]", "")
            .replace("[Info]", "")
            .replace("[critical]", "")
            .replace("[high]", "")
            .replace("[medium]", "")
            .replace("[low]", "")
            .replace("[info]", "");
        let cleaned = cleaned.trim().trim_start_matches(':').trim();
        if cleaned.is_empty() {
            continue;
        }
        let (finding_part, rec_part) = match cleaned
            .split_once(" — ")
            .or_else(|| cleaned.split_once(" -> "))
        {
            Some((f, r)) => (f.trim(), r.trim()),
            None => (cleaned, "Review and remediate finding."),
        };

        out.push(AuditFinding {
            severity: normalize_severity(sev),
            finding: redact(finding_part).into_owned(),
            file: "workspace".into(),
            recommendation: redact(rec_part).into_owned(),
            reported_by: vec![agent_id.to_string()],
        });
    }
    out
}

/// Resiliently extracts structured audit findings from noisy external CLI output:
/// 1. Fenced JSON code blocks (```` ```json ... ``` ````)
/// 2. Balanced JSON objects/arrays embedded in noisy text
/// 3. Structured Markdown tables (with warning)
/// 4. Structured Markdown bullet/heading findings (with warning)
pub fn extract_structured_findings(raw_output: &str, agent_id: &str) -> ExtractionResult {
    let no_ansi = strip_ansi(raw_output);
    let clean = redact(no_ansi.as_ref());

    for block in extract_fenced_blocks(clean.as_ref()) {
        if let Some(findings) = parse_json_candidate(block.trim(), agent_id) {
            return ExtractionResult {
                findings,
                strategy: "fenced_json".into(),
                warning: None,
            };
        }
    }

    for candidate in scan_balanced_json_candidates(clean.as_ref()) {
        if let Some(findings) = parse_json_candidate(&candidate, agent_id) {
            return ExtractionResult {
                findings,
                strategy: "balanced_json".into(),
                warning: None,
            };
        }
    }

    let table = parse_markdown_table(clean.as_ref(), agent_id);
    if !table.is_empty() {
        return ExtractionResult {
            findings: table,
            strategy: "markdown_table".into(),
            warning: Some(
                "Extracted findings from Markdown table fallback (no valid JSON block found)."
                    .into(),
            ),
        };
    }

    let bullets = parse_markdown_bullets(clean.as_ref(), agent_id);
    if !bullets.is_empty() {
        return ExtractionResult {
            findings: bullets,
            strategy: "markdown_bullets".into(),
            warning: Some(
                "Extracted findings from unstructured Markdown fallback; verify results.".into(),
            ),
        };
    }

    ExtractionResult {
        findings: Vec::new(),
        strategy: "none".into(),
        warning: Some("No structured findings extracted from CLI output.".into()),
    }
}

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
    queue_sheets_export_in_generation(db, task_id, project_name, findings, 0)
}

pub(crate) fn queue_sheets_export_in_generation(
    db: &Mutex<Database>,
    task_id: &str,
    project_name: &str,
    findings: &[AuditFinding],
    stop_generation: u64,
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
    queue_mcp_approval_in_generation(
        &guard,
        NewApproval {
            origin: crate::domain::approval::ApprovalOrigin::Autonomous,
            source_label: Some("Background task".into()),
            run_id: task_id.to_string(),
            agent_id: "nexus-orchestrator".to_string(),
            project_name: project_name.to_string(),
            server_id: "google-sheets".to_string(),
            tool_name: "append_rows".to_string(),
            action_label: "Append rows to Google Sheets".to_string(),
            destination: format!("Google Sheets · {spreadsheet} (Audit Findings!A1)"),
            risk_level: RiskLevel::High,
            payload_json,
        },
        args,
        guard.get_task(task_id)?.and_then(|task| task.project_id),
        false,
        stop_generation,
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

    #[test]
    fn extracts_fenced_and_balanced_json_from_noisy_cli_banners() {
        let noisy_fenced = "\x1b[36mCodex CLI v1.2.3\x1b[0m\n{banner_noise}\n```json\n{\"findings\":[{\"severity\":\"High\",\"finding\":\"Token sk-proj-secret123456 in logs\",\"file\":\"src/log.rs\",\"recommendation\":\"Mask tokens\"}]}\n```\nDone.";
        let res = extract_structured_findings(noisy_fenced, "codex");
        assert_eq!(res.strategy, "fenced_json");
        assert!(res.warning.is_none());
        assert_eq!(res.findings.len(), 1);
        assert!(res.findings[0].finding.contains("[REDACTED]"));

        let noisy_balanced = "Init {\"status\":\"ok\"} ... payload: {\"findings\":[{\"severity\":\"Critical\",\"finding\":\"SQL injection\",\"file\":\"src/db.rs\",\"recommendation\":\"Use params\"}]} trailing [1,2,3]";
        let res2 = extract_structured_findings(noisy_balanced, "claude_code");
        assert_eq!(res2.strategy, "balanced_json");
        assert!(res2.warning.is_none());
        assert_eq!(res2.findings.len(), 1);
        assert_eq!(res2.findings[0].severity, "Critical");
    }

    #[test]
    fn falls_back_to_markdown_table_and_bullets_with_warning() {
        let md_table = "Summary:\n| Severity | Finding | File | Recommendation |\n| --- | --- | --- | --- |\n| High | Weak hash | src/hash.rs | Use Argon2 |";
        let res_table = extract_structured_findings(md_table, "antigravity");
        assert_eq!(res_table.strategy, "markdown_table");
        assert!(res_table.warning.is_some());
        assert_eq!(res_table.findings.len(), 1);

        let md_bullets =
            "Audit complete:\n- **[High]** Missing CSRF protection — Enforce anti-CSRF token";
        let res_bullets = extract_structured_findings(md_bullets, "codex");
        assert_eq!(res_bullets.strategy, "markdown_bullets");
        assert!(res_bullets.warning.is_some());
        assert_eq!(res_bullets.findings.len(), 1);
        assert_eq!(res_bullets.findings[0].severity, "High");
    }
}
