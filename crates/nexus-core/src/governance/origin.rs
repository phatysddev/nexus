//! Task-scoped approval origin context.
//!
//! Entry points that drive an interactive chat turn scope `ApprovalOrigin::ChatInline`;
//! scheduled jobs and background orchestration scope `ApprovalOrigin::Autonomous`. Any
//! approval enqueued inside the scope (including secondary reviews triggered while resolving
//! an approval) inherits that classification, so user-initiated chat commands never leak into
//! the global notification inbox.

use crate::domain::approval::{ApprovalOrigin, NewApproval};
use std::future::Future;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalContext {
    pub origin: ApprovalOrigin,
    pub source_label: Option<String>,
}

impl ApprovalContext {
    pub fn chat_inline() -> Self {
        Self {
            origin: ApprovalOrigin::ChatInline,
            source_label: Some("Chat".into()),
        }
    }

    pub fn autonomous(label: impl Into<String>) -> Self {
        Self {
            origin: ApprovalOrigin::Autonomous,
            source_label: Some(label.into()),
        }
    }

    pub fn from_record(origin: ApprovalOrigin, source_label: Option<String>) -> Self {
        Self {
            origin,
            source_label,
        }
    }
}

tokio::task_local! {
    static CONTEXT: ApprovalContext;
}

/// Returns the innermost active approval context, if any.
pub fn current() -> Option<ApprovalContext> {
    CONTEXT.try_with(Clone::clone).ok()
}

/// Runs `fut` with `ctx` as the approval origin for every approval it enqueues.
pub async fn scope<F: Future>(ctx: ApprovalContext, fut: F) -> F::Output {
    CONTEXT.scope(ctx, fut).await
}

/// Applies the active scope to a new approval. The scope is authoritative for the origin;
/// the producer's own source label is kept when it is more specific.
pub(crate) fn apply(input: &mut NewApproval) {
    if let Some(ctx) = current() {
        if input.origin != ctx.origin {
            input.origin = ctx.origin;
            input.source_label = ctx.source_label;
        } else if input.source_label.is_none() {
            input.source_label = ctx.source_label;
        }
    }
    input.source_label = input
        .source_label
        .take()
        .map(|label| crate::redact::redact(label.trim()).into_owned())
        .filter(|label| !label.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::NexusConfig;
    use crate::db::Database;
    use crate::domain::approval::{ApprovalDecision, ApprovalStatus, RiskLevel};
    use crate::governance::approvals::{build_approval_payload, queue_mcp_approval_in_generation};
    use crate::governance::limits::EmergencyStopController;
    use crate::mcp::McpManager;
    use crate::storage::approval_repo::{
        get_approval, list_approvals, list_approvals_by_origin, pending_approval_count,
        pending_autonomous_count, recent_audit_logs,
    };
    use serde_json::json;
    use std::sync::Mutex;
    use tempfile::TempDir;

    fn sheet_args() -> serde_json::Value {
        json!({
            "spreadsheetId": "sub_tracker",
            "range": "Sheet1!A1",
            "values": [["Netflix", "419.00 THB"]],
            "token": "AIzaSySecretOrigin12345678"
        })
    }

    fn input(origin: ApprovalOrigin, label: Option<&str>) -> NewApproval {
        NewApproval {
            run_id: "Run #origin".into(),
            agent_id: "my-subscription".into(),
            project_name: "Personal Workspace".into(),
            server_id: "google-sheets".into(),
            tool_name: "append_rows".into(),
            action_label: "Append rows to Google Sheets".into(),
            destination: "Google Sheets · Subscriptions".into(),
            risk_level: RiskLevel::High,
            payload_json: build_approval_payload("google-sheets", "append_rows", &sheet_args()),
            origin,
            source_label: label.map(Into::into),
        }
    }

    fn queue(db: &Database, origin: ApprovalOrigin, label: Option<&str>, generation: u64) -> i64 {
        queue_mcp_approval_in_generation(
            db,
            input(origin, label),
            sheet_args(),
            None,
            false,
            generation,
        )
        .unwrap()
        .id
    }

    #[test]
    fn migration_adds_origin_and_preserves_existing_rows() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("v16.db");
        let (autonomous_id, chat_id) = {
            let db = Database::open(&path).unwrap();
            (
                queue(&db, ApprovalOrigin::Autonomous, None, 0),
                queue(&db, ApprovalOrigin::Autonomous, None, 0),
            )
        };
        // Roll the file back to a v16 layout (no origin columns) with one chat-linked row.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(&format!(
            "PRAGMA foreign_keys = OFF;
             DROP INDEX idx_approvals_origin_status;
             ALTER TABLE approvals DROP COLUMN source_label;
             ALTER TABLE approvals DROP COLUMN origin;
             INSERT INTO chat_approval_messages (approval_id, message_id) VALUES ({chat_id}, 999);
             PRAGMA user_version = 16;"
        ))
        .unwrap();
        drop(conn);

        let db = Database::open(&path).unwrap();
        let all = list_approvals(&db, None).unwrap();
        assert_eq!(all.len(), 2);
        let auto = get_approval(&db, autonomous_id).unwrap().unwrap();
        assert_eq!(auto.origin, ApprovalOrigin::Autonomous);
        assert_eq!(auto.status, ApprovalStatus::Pending);
        let chat = get_approval(&db, chat_id).unwrap().unwrap();
        assert_eq!(chat.origin, ApprovalOrigin::ChatInline);
        assert_eq!(chat.payload_json, auto.payload_json);
        assert_eq!(pending_autonomous_count(&db).unwrap(), 1);
        drop(db);
        // Reopening is a no-op.
        let db = Database::open(&path).unwrap();
        assert_eq!(list_approvals(&db, None).unwrap().len(), 2);
    }

    #[tokio::test]
    async fn chat_inline_scope_is_excluded_from_autonomous_inbox() {
        let db = Database::open_in_memory().unwrap();
        // Producer literal claims autonomous, but the interactive chat scope is authoritative.
        let id = scope(ApprovalContext::chat_inline(), async {
            queue(&db, ApprovalOrigin::Autonomous, Some("Worktree review"), 0)
        })
        .await;
        let record = get_approval(&db, id).unwrap().unwrap();
        assert_eq!(record.origin, ApprovalOrigin::ChatInline);
        assert_eq!(record.source_label.as_deref(), Some("Chat"));
        assert_eq!(
            list_approvals_by_origin(&db, Some("pending"), Some(ApprovalOrigin::ChatInline))
                .unwrap()
                .len(),
            1
        );
        assert!(
            list_approvals_by_origin(&db, Some("pending"), Some(ApprovalOrigin::Autonomous))
                .unwrap()
                .is_empty()
        );
        assert_eq!(pending_autonomous_count(&db).unwrap(), 0);
        assert_eq!(pending_approval_count(&db).unwrap(), 1);

        // Secondary approvals raised while resolving a chat approval stay inline.
        let secondary = scope(
            ApprovalContext::from_record(record.origin, record.source_label.clone()),
            async { queue(&db, ApprovalOrigin::Autonomous, Some("Worktree review"), 0) },
        )
        .await;
        assert_eq!(
            get_approval(&db, secondary).unwrap().unwrap().origin,
            ApprovalOrigin::ChatInline
        );
        assert_eq!(pending_autonomous_count(&db).unwrap(), 0);
    }

    #[tokio::test]
    async fn autonomous_approval_counts_and_resolves_with_payload_separation() {
        let db = Mutex::new(Database::open_in_memory().unwrap());
        let stop = EmergencyStopController::new();
        let id = scope(ApprovalContext::autonomous("Scheduled job"), async {
            let guard = db.lock().unwrap();
            let id = queue(
                &guard,
                ApprovalOrigin::Autonomous,
                None,
                stop.current_generation(),
            );
            let record = get_approval(&guard, id).unwrap().unwrap();
            assert_eq!(record.origin, ApprovalOrigin::Autonomous);
            assert_eq!(record.source_label.as_deref(), Some("Scheduled job"));
            assert!(!record.payload_json.contains("AIzaSySecretOrigin"));
            assert_eq!(pending_autonomous_count(&guard).unwrap(), 1);
            id
        })
        .await;

        let mut cfg = NexusConfig::default();
        for srv in cfg.mcp_servers.values_mut() {
            srv.mode = Some(crate::config::McpServerMode::Mock);
            srv.synthetic = true;
        }
        let mcp = McpManager::from_config(&cfg);
        let res = crate::governance::approvals::resolve_mcp_approval(
            &db,
            &mcp,
            id,
            ApprovalDecision::ApproveOnce,
            None,
            false,
            Some(&stop),
        )
        .await
        .unwrap();
        assert!(res.executed);
        assert_eq!(res.approval.status, ApprovalStatus::ApprovedOnce);
        assert_eq!(res.approval.origin, ApprovalOrigin::Autonomous);
        // Executed from the stored execution args, not the redacted preview.
        assert_eq!(
            res.tool_result.unwrap().structured.unwrap()["updatedRows"],
            1
        );

        let guard = db.lock().unwrap();
        assert_eq!(pending_autonomous_count(&guard).unwrap(), 0);
        let logs = recent_audit_logs(&guard, 10).unwrap();
        assert!(
            logs.iter()
                .any(|l| l.approval_id == Some(id) && l.outcome == "executed")
        );
        assert!(
            logs.iter()
                .all(|l| !l.detail.contains("AIzaSySecretOrigin"))
        );
    }

    #[tokio::test]
    async fn emergency_stop_fences_both_origins() {
        let db = Mutex::new(Database::open_in_memory().unwrap());
        let stop = EmergencyStopController::new();
        let generation = stop.current_generation();
        let auto_id = {
            let guard = db.lock().unwrap();
            queue(
                &guard,
                ApprovalOrigin::Autonomous,
                Some("Background task"),
                generation,
            )
        };
        let chat_id = scope(ApprovalContext::chat_inline(), async {
            let guard = db.lock().unwrap();
            queue(&guard, ApprovalOrigin::ChatInline, None, generation)
        })
        .await;
        stop.trigger_emergency_stop();
        let mcp = McpManager::from_config(&NexusConfig::default());
        for id in [auto_id, chat_id] {
            let res = crate::governance::approvals::resolve_mcp_approval(
                &db,
                &mcp,
                id,
                ApprovalDecision::ApproveOnce,
                None,
                false,
                Some(&stop),
            )
            .await;
            assert!(res.is_err());
            let guard = db.lock().unwrap();
            let record = get_approval(&guard, id).unwrap().unwrap();
            assert_eq!(record.status, ApprovalStatus::EmergencyStopped);
        }
        let guard = db.lock().unwrap();
        assert_eq!(pending_autonomous_count(&guard).unwrap(), 0);
        assert_eq!(pending_approval_count(&guard).unwrap(), 0);
    }

    #[test]
    fn origin_filter_parsing() {
        assert_eq!(ApprovalOrigin::parse_filter("all").unwrap(), None);
        assert_eq!(
            ApprovalOrigin::parse_filter("chat_inline").unwrap(),
            Some(ApprovalOrigin::ChatInline)
        );
        assert!(ApprovalOrigin::parse_filter("bogus").is_err());
        assert_eq!(ApprovalOrigin::parse("legacy"), ApprovalOrigin::Autonomous);
        assert!(current().is_none());
    }
}
