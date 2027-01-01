use super::mcp::McpToolCallResult;
use serde::{Deserialize, Serialize};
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

/// Where an approval request originated. Interactive chat approvals are resolved inline in
/// their thread; autonomous approvals (scheduled jobs, background runs) go to the global inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalOrigin {
    #[default]
    Autonomous,
    ChatInline,
}

impl ApprovalOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Autonomous => "autonomous",
            Self::ChatInline => "chat_inline",
        }
    }

    /// Lenient parse used for persisted rows: unknown values fall back to `Autonomous`
    /// so legacy or corrupted rows are always surfaced in the global inbox.
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "chat_inline" | "chatinline" | "chat" => Self::ChatInline,
            _ => Self::Autonomous,
        }
    }

    /// Strict parse for user-supplied filters. `all` / empty yields `None`.
    pub fn parse_filter(raw: &str) -> Result<Option<Self>, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "all" => Ok(None),
            "autonomous" => Ok(Some(Self::Autonomous)),
            "chat_inline" | "chatinline" => Ok(Some(Self::ChatInline)),
            other => Err(format!(
                "unknown approval origin `{other}` (expected autonomous, chat_inline or all)"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Executing,
    Failed,
    EmergencyStopped,
    ApprovedOnce,
    ApprovedScoped,
    Denied,
}

impl ApprovalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Executing => "executing",
            Self::Failed => "failed",
            Self::EmergencyStopped => "emergency_stopped",
            Self::ApprovedOnce => "approved_once",
            Self::ApprovedScoped => "approved_scoped",
            Self::Denied => "denied",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "executing" => Self::Executing,
            "failed" => Self::Failed,
            "emergency_stopped" => Self::EmergencyStopped,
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
    #[serde(default)]
    pub execution_error: Option<String>,
    #[serde(default)]
    pub stop_generation: u64,
    #[serde(default)]
    pub origin: ApprovalOrigin,
    #[serde(default)]
    pub source_label: Option<String>,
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
    /// Producer classification. An active approval-origin scope (see
    /// `governance::origin`) takes precedence when present.
    pub origin: ApprovalOrigin,
    pub source_label: Option<String>,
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

/// Redacted receipt for a governed action. Image bytes are hydrated from the artifact store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalDelivery {
    pub approval_id: i64,
    pub status: ApprovalStatus,
    pub thread_id: Option<String>,
    /// Origin of the resolved approval; absent on legacy persisted deliveries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ApprovalOrigin>,
    pub action_label: String,
    pub destination: String,
    pub summary_text: String,
    pub structured_output: Option<serde_json::Value>,
    pub error: Option<String>,
    pub artifacts: Vec<ApprovalArtifact>,
    pub edited_from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enhanced_prompt: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_cost_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_patch: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalArtifact {
    pub artifact_id: String,
    pub parent_artifact_id: Option<String>,
    pub variant_index: u32,
    pub file_path: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub exif_stripped: bool,
    pub cost_usd: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_data_url: Option<String>,
}

impl ApprovalDelivery {
    pub fn new(approval: &ApprovalRecord, summary_text: String) -> Self {
        Self {
            approval_id: approval.id,
            status: approval.status,
            thread_id: None,
            origin: Some(approval.origin),
            action_label: crate::redact::redact(&approval.action_label).into_owned(),
            destination: crate::redact::redact(&approval.destination).into_owned(),
            summary_text: crate::redact::redact(&summary_text).into_owned(),
            structured_output: None,
            error: approval
                .execution_error
                .as_deref()
                .map(|error| crate::redact::redact(error).into_owned()),
            artifacts: Vec::new(),
            edited_from: None,
            enhanced_prompt: None,
            duration_ms: None,
            model: None,
            execution_cost_usd: None,
            steps: Vec::new(),
            message_patch: None,
        }
    }
}

/// Outcome returned when resolving (and optionally executing) an approval.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalResolutionResult {
    pub approval: ApprovalRecord,
    pub executed: bool,
    pub execution_outcome: String,
    pub tool_result: Option<McpToolCallResult>,
    pub delivery: Option<ApprovalDelivery>,
}

/// Persistent scoped approval rule stored in SQLite `scoped_approvals`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopedApprovalRule {
    pub id: String,
    pub agent_id: String,
    pub project_id: Option<String>,
    pub tool_name: String,
    pub action_kind: String,
    pub destination_pattern: String,
    pub max_uses: Option<i64>,
    pub uses_count: i64,
    pub expires_at: Option<String>,
    pub active: bool,
    pub created_at: String,
    pub revoked_at: Option<String>,
    pub created_from_approval_id: Option<i64>,
}

/// Optional scope configuration sent when resolving an approval as `approve_scoped`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScopedApprovalConfigInput {
    pub agent_id: Option<String>,
    pub project_id: Option<String>,
    pub tool_name: Option<String>,
    pub action_kind: Option<String>,
    pub destination_pattern: Option<String>,
    pub max_uses: Option<i64>,
    /// ISO-8601 RFC3339 expiration timestamp, required if no maximum use count is supplied.
    pub expires_at: Option<String>,
}

/// Structured audit log row stored in SQLite `audit_log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntry {
    pub id: i64,
    pub timestamp: String,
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

/// Filter/pagination parameters for querying `audit_log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogQuery {
    pub search: Option<String>,
    pub actor: Option<String>,
    pub risk_level: Option<String>,
    pub outcome: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Paginated response for `query_audit_log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogPage {
    pub entries: Vec<AuditLogEntry>,
    pub total: usize,
    pub limit: usize,
    pub offset: usize,
}
