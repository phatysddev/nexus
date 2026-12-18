use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
/// Transport/execution mode for an MCP server (`mock` | `live_native` | `stdio`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum McpServerMode {
    Mock,
    LiveNative,
    Stdio,
}

impl McpServerMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::LiveNative => "live_native",
            Self::Stdio => "stdio",
        }
    }
}

/// Safe metadata snapshot of Google OAuth 2.0 connection state (never contains raw tokens).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleAuthStatus {
    pub connected: bool,
    pub reauth_required: bool,
    pub client_id_configured: bool,
    pub client_id: Option<String>,
    pub has_client_secret: bool,
    pub account_email: Option<String>,
    pub granted_scopes: Vec<String>,
    pub expires_at: Option<i64>,
    pub is_expired: bool,
}

/// Input to start a browser-based Google OAuth 2.0 PKCE loopback flow.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartGoogleOAuthInput {
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

/// Immediate response after binding the loopback listener and constructing the consent URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartGoogleOAuthResponse {
    pub authorization_url: String,
    pub redirect_uri: String,
    pub scopes: Vec<String>,
}

/// Event payload emitted on `mcp:oauth_completed` when the loopback OAuth flow finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleOAuthCompletedEvent {
    pub ok: bool,
    pub status: GoogleAuthStatus,
    pub error: Option<String>,
}

/// Per-tool execution permission policy for an MCP server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ToolPermission {
    Allow,
    #[default]
    Ask,
    Deny,
}

impl ToolPermission {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
}

/// Summary counts of configured per-tool permissions on an MCP server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionSummary {
    pub allow: usize,
    pub ask: usize,
    pub deny: usize,
}

/// UI-facing summary of a configured MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerSummary {
    pub id: String,
    pub label: String,
    pub description: String,
    pub enabled: bool,
    pub mode: McpServerMode,
    pub synthetic: bool,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub permissions: BTreeMap<String, ToolPermission>,
    pub default_permission: ToolPermission,
    /// `"connected"` | `"disabled"` | `"unconfigured"` | `"reauth_required"`
    pub status: String,
    pub permission_summary: PermissionSummary,
}

/// Tool advertised by an MCP server, annotated with its NEXUS permission policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub permission: ToolPermission,
}

/// Result of executing a tool on an MCP server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolCallResult {
    pub server_id: String,
    pub tool_name: String,
    pub is_error: bool,
    pub content: Vec<Value>,
    pub structured: Option<Value>,
}

/// Result of testing an MCP server connection (`initialize` + `tools/list`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConnectionTestResult {
    pub server_id: String,
    pub ok: bool,
    /// `"synthetic"` | `"stdio"`
    pub mode: String,
    pub latency_ms: u64,
    pub protocol_version: Option<String>,
    pub server_info: Option<String>,
    pub tool_count: usize,
    pub message: String,
}

/// Trace record of a single MCP tool invocation during an agent run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallTrace {
    pub server_id: String,
    pub tool_name: String,
    /// `"ok"` | `"approval_required"` | `"denied"` | `"error"`
    pub status: String,
    pub source_count: Option<usize>,
    pub summary: String,
}

/// Source citation chip displayed below an agent response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCitation {
    pub label: String,
    pub count: usize,
    pub server_id: String,
}

/// Request payload for Step 4 ("Test & Activate") of the Native Agent wizard.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSyntheticTestRequest {
    pub agent_name: String,
    pub prompt: String,
    pub preferred_currency: Option<String>,
    #[serde(default)]
    pub mcp_servers: Vec<String>,
    #[serde(default)]
    pub tool_permissions: BTreeMap<String, ToolPermission>,
    pub max_tool_calls: Option<u32>,
    pub execution_budget_usd: Option<f64>,
}

/// Individual verification item in the synthetic test checklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyntheticTestCheck {
    pub label: String,
    pub passed: bool,
    pub detail: String,
}

/// Result of running a Native Agent against bundled synthetic receipt fixtures.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSyntheticTestResult {
    pub passed: bool,
    pub preview_markdown: String,
    pub status_message: String,
    pub total_monthly_thb: f64,
    pub currency: String,
    pub checks: Vec<SyntheticTestCheck>,
    pub citations: Vec<SourceCitation>,
    pub tool_calls: Vec<ToolCallTrace>,
}
