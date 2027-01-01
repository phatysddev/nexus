//! Async MCP (Model Context Protocol) client.
//!
//! Supports:
//! - JSON-RPC 2.0 over `tokio::process` stdio (newline-delimited frames)
//! - Built-in synthetic/mock mode for offline dev & unit tests (`gmail`, `google-sheets`, `google-drive`, `google-calendar`, custom)
//! - Per-tool permission enforcement (`allow` | `ask` | `deny`)
//! - Secret redaction on all process errors and displayed env values

use std::collections::BTreeMap;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use crate::config::{McpServerConfig, NexusConfig};
use crate::mcp::google_auth::GoogleAuthManager;
use crate::mcp::google_live::{GoogleLiveClient, is_google_native_server};
use crate::redact::redact;

/// MCP protocol version advertised during `initialize`.
pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// Default timeout for stdio JSON-RPC requests.
pub const DEFAULT_MCP_TIMEOUT: Duration = Duration::from_secs(10);

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error("MCP server `{0}` is not configured")]
    ServerNotFound(String),
    #[error("MCP server `{0}` is disabled")]
    ServerDisabled(String),
    #[error("invalid MCP server configuration: {0}")]
    InvalidConfig(String),
    #[error("failed to spawn MCP server `{server}`: {message}")]
    SpawnFailed { server: String, message: String },
    #[error("MCP protocol error: {0}")]
    Protocol(String),
    #[error("MCP RPC error ({code}): {message}")]
    RpcError { code: i64, message: String },
    #[error("MCP server `{server}` timed out during `{method}`")]
    Timeout { server: String, method: String },
    #[error("tool `{tool}` on MCP server `{server}` is denied by policy")]
    PermissionDenied { server: String, tool: String },
    #[error("tool `{tool}` on MCP server `{server}` requires explicit user approval")]
    ApprovalRequired { server: String, tool: String },
    #[error("MCP execution is blocked by local-only privacy policy")]
    LocalOnly,
    #[error("emergency_stopped: {0}")]
    EmergencyStopped(String),
    #[error("The scoped approval expired, was revoked, or has no remaining uses")]
    ScopedApprovalUnavailable,
    #[error("Google OAuth re-authentication required: {0}")]
    ReauthRequired(String),
    #[error("Google OAuth error: {0}")]
    Auth(String),
    #[error("MCP HTTP error: {0}")]
    Http(String),
    #[error("MCP I/O error: {0}")]
    Io(String),
}

fn redacted_str(input: impl std::fmt::Display) -> String {
    redact(&input.to_string()).into_owned()
}

pub use crate::domain::mcp::*;
// ---------------------------------------------------------------------------
// JSON-RPC 2.0 Transport (generic over AsyncWrite + AsyncBufRead)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct JsonRpcRequest<'a> {
    jsonrpc: &'static str,
    id: u64,
    method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    params: Option<Value>,
}

#[derive(Debug, Serialize)]
struct JsonRpcNotification<'a> {
    jsonrpc: &'static str,
    method: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    params: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct JsonRpcIncoming {
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<JsonRpcErrorPayload>,
}

#[derive(Debug, Deserialize)]
struct JsonRpcErrorPayload {
    code: i64,
    message: String,
}

#[derive(Debug, Clone)]
pub struct InitializeOutcome {
    pub protocol_version: Option<String>,
    pub server_info: Option<String>,
}

/// Async newline-delimited JSON-RPC 2.0 client over arbitrary Tokio streams.
pub struct JsonRpcTransport<W, R> {
    writer: W,
    reader: R,
    next_id: u64,
    timeout: Duration,
    server_id: String,
}

impl<W, R> JsonRpcTransport<W, R>
where
    W: AsyncWrite + Unpin,
    R: AsyncBufRead + Unpin,
{
    pub fn new(server_id: impl Into<String>, writer: W, reader: R, timeout: Duration) -> Self {
        Self {
            writer,
            reader,
            next_id: 1,
            timeout,
            server_id: server_id.into(),
        }
    }

    /// Sends a JSON-RPC request and awaits the matching response, skipping notifications.
    pub async fn request(
        &mut self,
        method: &str,
        params: Option<Value>,
    ) -> Result<Value, McpError> {
        let id = self.next_id;
        self.next_id += 1;

        let req = JsonRpcRequest {
            jsonrpc: "2.0",
            id,
            method,
            params,
        };
        let mut line =
            serde_json::to_string(&req).map_err(|e| McpError::Protocol(redacted_str(e)))?;
        line.push('\n');

        tokio::time::timeout(self.timeout, async {
            self.writer
                .write_all(line.as_bytes())
                .await
                .map_err(|e| McpError::Io(redacted_str(e)))?;
            self.writer
                .flush()
                .await
                .map_err(|e| McpError::Io(redacted_str(e)))
        })
        .await
        .map_err(|_| McpError::Timeout {
            server: self.server_id.clone(),
            method: method.to_string(),
        })??;

        let mut buf = String::new();
        let read_fut = async {
            loop {
                buf.clear();
                let n = self
                    .reader
                    .read_line(&mut buf)
                    .await
                    .map_err(|e| McpError::Io(redacted_str(e)))?;
                if n == 0 {
                    return Err(McpError::Protocol(format!(
                        "MCP server `{}` closed stdout unexpectedly while waiting for `{method}`",
                        self.server_id
                    )));
                }
                let trimmed = buf.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let msg: JsonRpcIncoming = serde_json::from_str(trimmed).map_err(|e| {
                    McpError::Protocol(format!("invalid JSON-RPC response: {}", redacted_str(e)))
                })?;

                let matches_id = msg
                    .id
                    .as_ref()
                    .and_then(|v| v.as_u64())
                    .is_some_and(|resp_id| resp_id == id);
                if !matches_id {
                    // Server notification or message for another id — skip.
                    continue;
                }

                if let Some(err) = msg.error {
                    return Err(McpError::RpcError {
                        code: err.code,
                        message: redacted_str(err.message),
                    });
                }

                return Ok(msg.result.unwrap_or(Value::Null));
            }
        };

        tokio::time::timeout(self.timeout, read_fut)
            .await
            .map_err(|_| McpError::Timeout {
                server: self.server_id.clone(),
                method: method.to_string(),
            })?
    }

    /// Sends a JSON-RPC notification (no `id`, no response expected).
    pub async fn notify(&mut self, method: &str, params: Option<Value>) -> Result<(), McpError> {
        let notif = JsonRpcNotification {
            jsonrpc: "2.0",
            method,
            params,
        };
        let mut line =
            serde_json::to_string(&notif).map_err(|e| McpError::Protocol(redacted_str(e)))?;
        line.push('\n');

        tokio::time::timeout(self.timeout, async {
            self.writer
                .write_all(line.as_bytes())
                .await
                .map_err(|e| McpError::Io(redacted_str(e)))?;
            self.writer
                .flush()
                .await
                .map_err(|e| McpError::Io(redacted_str(e)))
        })
        .await
        .map_err(|_| McpError::Timeout {
            server: self.server_id.clone(),
            method: method.to_string(),
        })?
    }

    /// Runs the MCP `initialize` handshake followed by `notifications/initialized`.
    pub async fn initialize(&mut self) -> Result<InitializeOutcome, McpError> {
        let result = self
            .request(
                "initialize",
                Some(json!({
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": {
                        "name": "nexus",
                        "version": crate::VERSION,
                    }
                })),
            )
            .await?;

        self.notify("notifications/initialized", None).await?;

        let protocol_version = result
            .get("protocolVersion")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        let server_info = result.get("serverInfo").and_then(|info| {
            let name = info.get("name").and_then(Value::as_str)?;
            let version = info.get("version").and_then(Value::as_str);
            Some(match version {
                Some(v) => format!("{name} v{v}"),
                None => name.to_string(),
            })
        });

        Ok(InitializeOutcome {
            protocol_version,
            server_info,
        })
    }

    /// Calls `tools/list` and applies NEXUS per-tool permissions from `cfg`.
    pub async fn list_tools(&mut self, cfg: &McpServerConfig) -> Result<Vec<McpTool>, McpError> {
        let result = self.request("tools/list", Some(json!({}))).await?;
        let raw_tools = result
            .get("tools")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                McpError::Protocol("tools/list response missing `tools` array".into())
            })?;

        let mut tools = Vec::with_capacity(raw_tools.len());
        for item in raw_tools {
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| McpError::Protocol("tool entry missing `name`".into()))?
                .to_string();
            let description = item
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let input_schema = item
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
            let permission = cfg.permission_for(&name);
            tools.push(McpTool {
                name,
                description,
                input_schema,
                permission,
            });
        }
        Ok(tools)
    }

    /// Calls `tools/call` for `tool_name` with `arguments`.
    pub async fn call_tool(
        &mut self,
        tool_name: &str,
        arguments: Value,
    ) -> Result<McpToolCallResult, McpError> {
        let result = self
            .request(
                "tools/call",
                Some(json!({
                    "name": tool_name,
                    "arguments": arguments,
                })),
            )
            .await?;

        let is_error = result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let content = result
            .get("content")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let structured = result.get("structuredContent").cloned();

        Ok(McpToolCallResult {
            server_id: self.server_id.clone(),
            tool_name: tool_name.to_string(),
            is_error,
            content,
            structured,
        })
    }
}

// ---------------------------------------------------------------------------
// Stdio child process wrapper
// ---------------------------------------------------------------------------

#[cfg(unix)]
const STDIO_ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "TMPDIR",
    "LANG",
    "LC_ALL",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
];

#[cfg(windows)]
const STDIO_ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "SYSTEMROOT",
    "COMSPEC",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
];

#[cfg(not(any(unix, windows)))]
const STDIO_ENV_ALLOWLIST: &[&str] = &["PATH", "HOME", "TMPDIR", "LANG", "LC_ALL"];

/// Constructs a minimal, isolated environment for spawned `stdio` MCP subprocesses.
///
/// Only a platform-specific allowlist of OS variables plus `NO_COLOR=1` and `TERM=dumb`
/// are inherited from the parent process, followed by explicitly configured per-server
/// `cfg.env` entries (and explicitly authorized OAuth tokens injected by `prepare_stdio_cfg`).
pub(crate) fn build_stdio_env_from(
    parent_env: &impl Fn(&str) -> Option<String>,
    cfg_env: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    for key in STDIO_ENV_ALLOWLIST {
        if let Some(val) = parent_env(key) {
            env.insert((*key).to_string(), val);
        }
    }
    env.insert("NO_COLOR".to_string(), "1".to_string());
    env.insert("TERM".to_string(), "dumb".to_string());
    for (k, v) in cfg_env {
        let trimmed = k.trim();
        if !trimmed.is_empty() {
            env.insert(trimmed.to_string(), v.clone());
        }
    }
    env
}

fn build_stdio_env(cfg_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    build_stdio_env_from(&|k| std::env::var(k).ok(), cfg_env)
}

/// Connected stdio MCP client backed by a `tokio::process::Child`.
pub struct StdioMcpClient {
    child: Child,
    transport: JsonRpcTransport<ChildStdin, BufReader<ChildStdout>>,
}

impl StdioMcpClient {
    /// Spawns the configured command and performs the MCP `initialize` handshake.
    pub async fn connect(
        server_id: &str,
        cfg: &McpServerConfig,
        timeout: Duration,
    ) -> Result<(Self, InitializeOutcome), McpError> {
        let command = cfg
            .command
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or_else(|| {
                McpError::InvalidConfig(format!(
                    "MCP server `{server_id}` has no `command` configured and synthetic mode is off"
                ))
            })?;

        let isolated_env = build_stdio_env(&cfg.env);
        let mut cmd = Command::new(command);
        cmd.env_clear()
            .args(&cfg.args)
            .envs(&isolated_env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|e| McpError::SpawnFailed {
            server: server_id.to_string(),
            message: redacted_str(e),
        })?;

        let stdin = child.stdin.take().ok_or_else(|| McpError::SpawnFailed {
            server: server_id.to_string(),
            message: "failed to capture child stdin".into(),
        })?;
        let stdout = child.stdout.take().ok_or_else(|| McpError::SpawnFailed {
            server: server_id.to_string(),
            message: "failed to capture child stdout".into(),
        })?;

        let mut transport =
            JsonRpcTransport::new(server_id, stdin, BufReader::new(stdout), timeout);
        let init = transport.initialize().await?;

        Ok((Self { child, transport }, init))
    }

    pub async fn list_tools(&mut self, cfg: &McpServerConfig) -> Result<Vec<McpTool>, McpError> {
        self.transport.list_tools(cfg).await
    }

    pub async fn call_tool(
        &mut self,
        tool_name: &str,
        arguments: Value,
    ) -> Result<McpToolCallResult, McpError> {
        self.transport.call_tool(tool_name, arguments).await
    }

    pub async fn shutdown(mut self) {
        let _ = self.child.kill().await;
    }
}

// ---------------------------------------------------------------------------
// Built-in synthetic/mock mode
// ---------------------------------------------------------------------------

struct SyntheticReceipt {
    id: &'static str,
    vendor: &'static str,
    subject: &'static str,
    date: &'static str,
    amount_display: &'static str,
    amount_thb: f64,
    billing_cycle: &'static str,
    body: &'static str,
}

const SYNTHETIC_RECEIPTS: &[SyntheticReceipt] = &[
    SyntheticReceipt {
        id: "msg_sub_001",
        vendor: "Netflix",
        subject: "Your Netflix membership receipt — 419.00 THB",
        date: "2026-12-01",
        amount_display: "419.00 THB",
        amount_thb: 419.0,
        billing_cycle: "monthly",
        body: "Receipt from Netflix Thailand\nPlan: Premium Ultra HD\nAmount: 419.00 THB\nBilling Cycle: Monthly\nNext Billing Date: 2027-01-01",
    },
    SyntheticReceipt {
        id: "msg_sub_002",
        vendor: "Spotify",
        subject: "Spotify Premium receipt — 139.00 THB",
        date: "2026-12-04",
        amount_display: "139.00 THB",
        amount_thb: 139.0,
        billing_cycle: "monthly",
        body: "Receipt from Spotify AB\nPlan: Individual Premium\nAmount: 139.00 THB\nBilling Cycle: Monthly\nNext Billing Date: 2027-01-04",
    },
    SyntheticReceipt {
        id: "msg_sub_003",
        vendor: "ChatGPT Plus",
        subject: "OpenAI receipt for ChatGPT Plus — $20.00",
        date: "2026-12-07",
        amount_display: "$20.00 (~700.00 THB)",
        amount_thb: 700.0,
        billing_cycle: "monthly",
        body: "Receipt from OpenAI, LLC\nPlan: ChatGPT Plus\nAmount: $20.00 USD (~700.00 THB)\nBilling Cycle: Monthly\nNext Billing Date: 2027-01-07",
    },
    SyntheticReceipt {
        id: "msg_sub_004",
        vendor: "iCloud+",
        subject: "Apple invoice: iCloud+ 200GB — 99.00 THB",
        date: "2026-12-10",
        amount_display: "99.00 THB",
        amount_thb: 99.0,
        billing_cycle: "monthly",
        body: "Invoice from Apple Distribution International\nItem: iCloud+ with 200 GB storage\nAmount: 99.00 THB\nBilling Cycle: Monthly",
    },
    SyntheticReceipt {
        id: "msg_sub_005",
        vendor: "YouTube Premium",
        subject: "YouTube Premium monthly receipt — 179.00 THB",
        date: "2026-12-14",
        amount_display: "179.00 THB",
        amount_thb: 179.0,
        billing_cycle: "monthly",
        body: "Receipt from Google Commerce\nItem: YouTube Premium Individual\nAmount: 179.00 THB\nBilling Cycle: Monthly",
    },
];

struct SyntheticDriveFile {
    id: &'static str,
    name: &'static str,
    mime_type: &'static str,
    folder: &'static str,
    modified_time: &'static str,
    size_bytes: u64,
    text_content: &'static str,
}

const SYNTHETIC_DRIVE_FILES: &[SyntheticDriveFile] = &[
    SyntheticDriveFile {
        id: "drv_001",
        name: "NEXUS Architecture Spec.md",
        mime_type: "text/markdown",
        folder: "NEXUS/Docs",
        modified_time: "2026-12-16T10:30:00Z",
        size_bytes: 18420,
        text_content: "# NEXUS Architecture Spec\n\n100% Rust nexus-core backend with Governed Autonomy, Personal Brain hybrid search, and MCP tool policies.",
    },
    SyntheticDriveFile {
        id: "drv_002",
        name: "Q4 Subscription Audit.pdf",
        mime_type: "application/pdf",
        folder: "Finance/2026",
        modified_time: "2026-12-14T15:45:00Z",
        size_bytes: 245120,
        text_content: "Q4 Subscription Audit Summary: Monthly recurring total 1,536.00 THB across Netflix, Spotify, ChatGPT Plus, iCloud+, and YouTube Premium.",
    },
    SyntheticDriveFile {
        id: "drv_003",
        name: "Sprint Planning Notes.gdoc",
        mime_type: "application/vnd.google-apps.document",
        folder: "Engineering/Sprints",
        modified_time: "2026-12-18T08:15:00Z",
        size_bytes: 9240,
        text_content: "Sprint Goals (v0.1.0):\n- Google Drive & Calendar MCP connectors\n- Headless nexus-cli binary\n- Release packaging across macOS, Ubuntu, Windows.",
    },
];

struct SyntheticCalendarEvent {
    id: &'static str,
    title: &'static str,
    day_offset: i64,
    start_hm: &'static str,
    end_hm: &'static str,
    calendar: &'static str,
    location: Option<&'static str>,
    attendees: &'static [&'static str],
    notes: &'static str,
}

fn relative_calendar_iso(day_offset: i64, hm: &str) -> String {
    let dt = chrono::Local::now() + chrono::Duration::days(day_offset);
    format!("{}T{hm}:00{}", dt.format("%Y-%m-%d"), dt.format("%:z"))
}

const SYNTHETIC_CALENDAR_EVENTS: &[SyntheticCalendarEvent] = &[
    SyntheticCalendarEvent {
        id: "evt_001",
        title: "Weekly Architecture Sync",
        day_offset: 0,
        start_hm: "09:30",
        end_hm: "10:15",
        calendar: "Primary",
        location: Some("Google Meet"),
        attendees: &["alex@nexus.local", "maya@nexus.local"],
        notes: "Sample calendar event for local preview.",
    },
    SyntheticCalendarEvent {
        id: "evt_002",
        title: "Subscription Budget Review",
        day_offset: 0,
        start_hm: "14:00",
        end_hm: "14:30",
        calendar: "Personal",
        location: None,
        attendees: &["finance@nexus.local"],
        notes: "Verify monthly OpenAI ($40) and Gemini ($10) API caps.",
    },
    SyntheticCalendarEvent {
        id: "evt_003",
        title: "Deep Work: Workspace Planning",
        day_offset: 1,
        start_hm: "10:00",
        end_hm: "12:00",
        calendar: "Focus",
        location: Some("Local Studio"),
        attendees: &[],
        notes: "Sample focus block for local calendar preview.",
    },
];

pub(crate) fn synthetic_tools(server_id: &str, cfg: &McpServerConfig) -> Vec<McpTool> {
    let raw: Vec<(&str, &str, Value)> = match server_id {
        "gmail" => vec![
            (
                "search_messages",
                "Search Gmail messages matching a query (read-only).",
                json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Gmail search query, e.g. receipt OR subscription" },
                        "maxResults": { "type": "integer", "default": 10 }
                    }
                }),
            ),
            (
                "read_message",
                "Read the full subject and body of a Gmail message by ID.",
                json!({
                    "type": "object",
                    "properties": {
                        "messageId": { "type": "string" }
                    },
                    "required": ["messageId"]
                }),
            ),
            (
                "create_draft",
                "Create an email draft without sending it.",
                json!({
                    "type": "object",
                    "properties": {
                        "to": { "type": "string" },
                        "subject": { "type": "string" },
                        "body": { "type": "string" }
                    },
                    "required": ["to", "subject", "body"]
                }),
            ),
            (
                "send_email",
                "Send an email immediately via Gmail.",
                json!({
                    "type": "object",
                    "properties": {
                        "to": { "type": "string" },
                        "subject": { "type": "string" },
                        "body": { "type": "string" }
                    },
                    "required": ["to", "subject", "body"]
                }),
            ),
            (
                "delete_email",
                "Permanently delete or trash a Gmail message.",
                json!({
                    "type": "object",
                    "properties": {
                        "messageId": { "type": "string" }
                    },
                    "required": ["messageId"]
                }),
            ),
        ],
        "google-sheets" => vec![
            (
                "read_sheet",
                "Read cell values from a Google Sheets spreadsheet range (read-only).",
                json!({
                    "type": "object",
                    "properties": {
                        "spreadsheetId": { "type": "string" },
                        "range": { "type": "string" },
                        "valueRenderOption": {
                            "type": "string",
                            "enum": ["FORMATTED_VALUE", "UNFORMATTED_VALUE", "FORMULA"],
                            "default": "FORMATTED_VALUE"
                        }
                    },
                    "required": ["spreadsheetId", "range"]
                }),
            ),
            (
                "append_rows",
                "Append structured rows to a Google Sheets spreadsheet.",
                json!({
                    "type": "object",
                    "properties": {
                        "spreadsheetId": { "type": "string" },
                        "range": { "type": "string" },
                        "values": {
                            "type": "array",
                            "description": "2D array of rows; each row is an array of cell values.",
                            "items": {
                                "type": "array",
                                "items": { "type": "string" }
                            }
                        }
                    },
                    "required": ["spreadsheetId", "range", "values"]
                }),
            ),
            (
                "update_sheet",
                "Overwrite or update a cell range in a Google Sheets spreadsheet.",
                json!({
                    "type": "object",
                    "properties": {
                        "spreadsheetId": { "type": "string" },
                        "range": { "type": "string" },
                        "values": {
                            "type": "array",
                            "description": "2D array of rows; each row is an array of cell values.",
                            "items": {
                                "type": "array",
                                "items": { "type": "string" }
                            }
                        }
                    },
                    "required": ["spreadsheetId", "range", "values"]
                }),
            ),
        ],
        "google-drive" => vec![
            (
                "search_files",
                "Search Google Drive files and folders (read-only). Filters out trashed items automatically. Returns fileId, name, mimeType, isFolder, parents, modifiedTime, and sizeBytes. To list children inside a folder, first resolve the folder's fileId here (check all matching non-trashed folders if multiple share the same name), then pass that fileId as parentId or call list_folder with folderId — NEVER pass the folder display name as parentId.",
                json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Filename/folder name substring or raw Drive v3 query (e.g. \"name = 'genai'\" or \"'<folder_id>' in parents\")." },
                        "parentId": { "type": "string", "description": "Exact Drive folder fileId (NOT display name) to list direct children (both subfolders and files)." },
                        "mimeType": { "type": "string", "description": "Optional MIME filter, e.g. application/vnd.google-apps.folder." },
                        "maxResults": { "type": "integer", "default": 50 }
                    }
                }),
            ),
            (
                "list_folder",
                "List all direct children inside a Google Drive folder, including both subfolders (application/vnd.google-apps.folder) and regular files (read-only). Pass the folder's fileId obtained from search_files (NOT the folder display name).",
                json!({
                    "type": "object",
                    "properties": {
                        "folderId": { "type": "string", "description": "Exact Drive folder fileId (NOT display name)." },
                        "maxResults": { "type": "integer", "default": 50 }
                    },
                    "required": ["folderId"]
                }),
            ),
            (
                "read_file_metadata",
                "Read metadata for a Google Drive file by ID.",
                json!({
                    "type": "object",
                    "properties": {
                        "fileId": { "type": "string" }
                    },
                    "required": ["fileId"]
                }),
            ),
            (
                "export_text",
                "Export plain text or Markdown content from a Google Drive file.",
                json!({
                    "type": "object",
                    "properties": {
                        "fileId": { "type": "string" },
                        "mimeType": { "type": "string", "default": "text/plain" }
                    },
                    "required": ["fileId"]
                }),
            ),
            (
                "upload_file",
                "Upload a new file to Google Drive.",
                json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "folder": { "type": "string" },
                        "mimeType": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["name", "content"]
                }),
            ),
            (
                "update_file",
                "Update metadata or contents of an existing Google Drive file.",
                json!({
                    "type": "object",
                    "properties": {
                        "fileId": { "type": "string" },
                        "name": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["fileId"]
                }),
            ),
            (
                "share_file",
                "Grant access to a Google Drive file for a recipient email.",
                json!({
                    "type": "object",
                    "properties": {
                        "fileId": { "type": "string" },
                        "email": { "type": "string" },
                        "role": { "type": "string", "default": "reader" }
                    },
                    "required": ["fileId", "email"]
                }),
            ),
            (
                "delete_file",
                "Permanently delete a file from Google Drive.",
                json!({
                    "type": "object",
                    "properties": {
                        "fileId": { "type": "string" }
                    },
                    "required": ["fileId"]
                }),
            ),
        ],
        "google-calendar" => vec![
            (
                "list_events",
                "List upcoming Google Calendar events (read-only).",
                json!({
                    "type": "object",
                    "properties": {
                        "calendarId": { "type": "string", "default": "primary" },
                        "maxResults": { "type": "integer", "default": 10 }
                    }
                }),
            ),
            (
                "get_event",
                "Get full details of a Google Calendar event by ID.",
                json!({
                    "type": "object",
                    "properties": {
                        "eventId": { "type": "string" }
                    },
                    "required": ["eventId"]
                }),
            ),
            (
                "find_free_slots",
                "Find open time windows on Google Calendar.",
                json!({
                    "type": "object",
                    "properties": {
                        "date": { "type": "string" },
                        "durationMins": { "type": "integer", "default": 30 }
                    }
                }),
            ),
            (
                "create_event",
                "Create a new Google Calendar event.",
                json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "start": { "type": "string" },
                        "end": { "type": "string" },
                        "attendees": { "type": "array", "items": { "type": "string" } },
                        "location": { "type": "string" },
                        "calendar": { "type": "string" }
                    },
                    "required": ["title", "start", "end"]
                }),
            ),
            (
                "update_event",
                "Update an existing Google Calendar event.",
                json!({
                    "type": "object",
                    "properties": {
                        "eventId": { "type": "string" },
                        "title": { "type": "string" },
                        "start": { "type": "string" },
                        "end": { "type": "string" },
                        "attendees": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["eventId"]
                }),
            ),
            (
                "delete_event",
                "Delete a Google Calendar event.",
                json!({
                    "type": "object",
                    "properties": {
                        "eventId": { "type": "string" }
                    },
                    "required": ["eventId"]
                }),
            ),
        ],
        _ => {
            if cfg.permissions.is_empty() {
                return vec![McpTool {
                    name: "ping".into(),
                    description: "Synthetic health-check tool.".into(),
                    input_schema: json!({ "type": "object", "properties": {} }),
                    permission: cfg.permission_for("ping"),
                }];
            }
            return cfg
                .permissions
                .keys()
                .map(|name| McpTool {
                    name: name.clone(),
                    description: format!("Synthetic tool `{name}` on `{server_id}`."),
                    input_schema: json!({ "type": "object", "properties": {} }),
                    permission: cfg.permission_for(name),
                })
                .collect();
        }
    };

    raw.into_iter()
        .map(|(name, desc, schema)| McpTool {
            name: name.to_string(),
            description: desc.to_string(),
            input_schema: schema,
            permission: cfg.permission_for(name),
        })
        .collect()
}

fn call_synthetic_tool(
    server_id: &str,
    tool_name: &str,
    arguments: &Value,
) -> Result<McpToolCallResult, McpError> {
    match (server_id, tool_name) {
        ("gmail", "search_messages") => {
            let query = arguments
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let max_results = arguments
                .get("maxResults")
                .and_then(Value::as_u64)
                .unwrap_or(10) as usize;

            let matches: Vec<Value> = SYNTHETIC_RECEIPTS
                .iter()
                .filter(|r| {
                    query.is_empty()
                        || query.contains("receipt")
                        || query.contains("subscription")
                        || r.vendor.to_ascii_lowercase().contains(&query)
                        || r.subject.to_ascii_lowercase().contains(&query)
                })
                .take(max_results)
                .map(|r| {
                    json!({
                        "messageId": r.id,
                        "vendor": r.vendor,
                        "subject": r.subject,
                        "date": r.date,
                        "amount": r.amount_display,
                        "amountThb": r.amount_thb,
                        "billingCycle": r.billing_cycle
                    })
                })
                .collect();

            let payload = json!({
                "synthetic": true,
                "count": matches.len(),
                "messages": matches,
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("gmail", "read_message") => {
            let msg_id = arguments
                .get("messageId")
                .and_then(Value::as_str)
                .unwrap_or("msg_sub_001");
            let receipt = SYNTHETIC_RECEIPTS
                .iter()
                .find(|r| r.id == msg_id)
                .unwrap_or(&SYNTHETIC_RECEIPTS[0]);
            let payload = json!({
                "synthetic": true,
                "messageId": receipt.id,
                "vendor": receipt.vendor,
                "subject": receipt.subject,
                "date": receipt.date,
                "amountThb": receipt.amount_thb,
                "body": receipt.body
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": receipt.body })],
                structured: Some(payload),
            })
        }
        ("gmail", "create_draft") => {
            let payload = json!({
                "synthetic": true,
                "draftId": "draft_synth_001",
                "to": arguments.get("to").cloned().unwrap_or(Value::Null),
                "subject": arguments.get("subject").cloned().unwrap_or(Value::Null),
                "status": "draft_created"
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-sheets", "read_sheet") => {
            let spreadsheet_id = arguments
                .get("spreadsheetId")
                .and_then(Value::as_str)
                .unwrap_or("synth_sheet_001");
            let range = arguments
                .get("range")
                .and_then(Value::as_str)
                .unwrap_or("Sheet1!A1:C3");
            let values = json!([
                ["Service", "Amount THB", "Cycle"],
                ["Cloud IDE", 700, "monthly"],
                ["Design Suite", 1200, "monthly"]
            ]);
            let payload = json!({
                "synthetic": true,
                "spreadsheetId": spreadsheet_id,
                "range": range,
                "values": values,
                "rowCount": 3
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-sheets", "append_rows" | "update_sheet") => {
            let rows = arguments
                .get("values")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let cols = arguments
                .get("values")
                .and_then(Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            let range = arguments
                .get("range")
                .and_then(Value::as_str)
                .unwrap_or("Sheet1!A1");
            let spreadsheet_id = arguments
                .get("spreadsheetId")
                .and_then(Value::as_str)
                .unwrap_or("synth_sheet_001");
            let payload = json!({
                "synthetic": true,
                "spreadsheetId": spreadsheet_id,
                "updatedRange": range,
                "updatedRows": rows,
                "updatedCells": rows * cols,
                "operation": tool_name
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-drive", "search_files") => {
            let query = arguments
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let parent_id = arguments
                .get("parentId")
                .or_else(|| arguments.get("parent_id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let max_results = arguments
                .get("maxResults")
                .and_then(Value::as_u64)
                .unwrap_or(50) as usize;
            let files: Vec<Value> = SYNTHETIC_DRIVE_FILES
                .iter()
                .filter(|f| {
                    (parent_id.is_empty() || f.folder == parent_id)
                        && (query.is_empty()
                            || f.name.to_ascii_lowercase().contains(&query)
                            || f.folder.to_ascii_lowercase().contains(&query)
                            || f.text_content.to_ascii_lowercase().contains(&query))
                })
                .take(max_results)
                .map(|f| {
                    json!({
                        "fileId": f.id,
                        "name": f.name,
                        "mimeType": f.mime_type,
                        "isFolder": f.mime_type == "application/vnd.google-apps.folder",
                        "folder": f.folder,
                        "parents": [f.folder],
                        "modifiedTime": f.modified_time,
                        "sizeBytes": f.size_bytes
                    })
                })
                .collect();
            let payload = json!({
                "synthetic": true,
                "count": files.len(),
                "files": files
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-drive", "list_folder") => {
            let folder_id = arguments
                .get("folderId")
                .or_else(|| arguments.get("folder_id"))
                .or_else(|| arguments.get("parentId"))
                .or_else(|| arguments.get("parent_id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let max_results = arguments
                .get("maxResults")
                .and_then(Value::as_u64)
                .unwrap_or(50) as usize;
            let files: Vec<Value> = SYNTHETIC_DRIVE_FILES
                .iter()
                .filter(|f| f.folder == folder_id)
                .take(max_results)
                .map(|f| {
                    json!({
                        "fileId": f.id,
                        "name": f.name,
                        "mimeType": f.mime_type,
                        "isFolder": f.mime_type == "application/vnd.google-apps.folder",
                        "folder": f.folder,
                        "parents": [f.folder],
                        "modifiedTime": f.modified_time,
                        "sizeBytes": f.size_bytes
                    })
                })
                .collect();
            let payload = json!({
                "synthetic": true,
                "count": files.len(),
                "files": files
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-drive", "read_file_metadata") => {
            let file_id = arguments
                .get("fileId")
                .and_then(Value::as_str)
                .unwrap_or("drv_001");
            let file = SYNTHETIC_DRIVE_FILES
                .iter()
                .find(|f| f.id == file_id)
                .unwrap_or(&SYNTHETIC_DRIVE_FILES[0]);
            let payload = json!({
                "synthetic": true,
                "fileId": file.id,
                "name": file.name,
                "mimeType": file.mime_type,
                "folder": file.folder,
                "modifiedTime": file.modified_time,
                "sizeBytes": file.size_bytes
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-drive", "export_text") => {
            let file_id = arguments
                .get("fileId")
                .and_then(Value::as_str)
                .unwrap_or("drv_001");
            let file = SYNTHETIC_DRIVE_FILES
                .iter()
                .find(|f| f.id == file_id)
                .unwrap_or(&SYNTHETIC_DRIVE_FILES[0]);
            let payload = json!({
                "synthetic": true,
                "fileId": file.id,
                "name": file.name,
                "mimeType": arguments.get("mimeType").and_then(Value::as_str).unwrap_or("text/plain"),
                "text": file.text_content
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": file.text_content })],
                structured: Some(payload),
            })
        }
        ("google-drive", "upload_file") => {
            let name = arguments
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("nexus-upload.md");
            let folder = arguments
                .get("folder")
                .and_then(Value::as_str)
                .unwrap_or("My Drive");
            let payload = json!({
                "synthetic": true,
                "fileId": "drv_synth_upload_001",
                "name": name,
                "folder": folder,
                "status": "uploaded"
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-drive", "update_file") => {
            let file_id = arguments
                .get("fileId")
                .and_then(Value::as_str)
                .unwrap_or("drv_001");
            let payload = json!({
                "synthetic": true,
                "fileId": file_id,
                "name": arguments.get("name").cloned().unwrap_or(Value::Null),
                "status": "updated"
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-drive", "share_file") => {
            let file_id = arguments
                .get("fileId")
                .and_then(Value::as_str)
                .unwrap_or("drv_001");
            let email = arguments
                .get("email")
                .and_then(Value::as_str)
                .unwrap_or("collaborator@nexus.local");
            let role = arguments
                .get("role")
                .and_then(Value::as_str)
                .unwrap_or("reader");
            let payload = json!({
                "synthetic": true,
                "fileId": file_id,
                "sharedWith": email,
                "role": role,
                "status": "shared"
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-calendar", "list_events") => {
            let max_results = arguments
                .get("maxResults")
                .and_then(Value::as_u64)
                .unwrap_or(10) as usize;
            let events: Vec<Value> = SYNTHETIC_CALENDAR_EVENTS
                .iter()
                .take(max_results)
                .map(|ev| {
                    json!({
                        "id": ev.id,
                        "title": ev.title,
                        "start": relative_calendar_iso(ev.day_offset, ev.start_hm),
                        "end": relative_calendar_iso(ev.day_offset, ev.end_hm),
                        "calendar": ev.calendar,
                        "location": ev.location,
                        "attendees": ev.attendees,
                        "source": "google-calendar",
                        "isMock": true
                    })
                })
                .collect();
            let payload = json!({
                "synthetic": true,
                "count": events.len(),
                "events": events
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-calendar", "get_event") => {
            let event_id = arguments
                .get("eventId")
                .and_then(Value::as_str)
                .unwrap_or("evt_001");
            let ev = SYNTHETIC_CALENDAR_EVENTS
                .iter()
                .find(|e| e.id == event_id)
                .unwrap_or(&SYNTHETIC_CALENDAR_EVENTS[0]);
            let payload = json!({
                "synthetic": true,
                "id": ev.id,
                "title": ev.title,
                "start": relative_calendar_iso(ev.day_offset, ev.start_hm),
                "end": relative_calendar_iso(ev.day_offset, ev.end_hm),
                "calendar": ev.calendar,
                "location": ev.location,
                "attendees": ev.attendees,
                "notes": ev.notes,
                "source": "google-calendar",
                "isMock": true
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-calendar", "find_free_slots") => {
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            let date = arguments
                .get("date")
                .and_then(Value::as_str)
                .unwrap_or(&today);
            let duration_mins = arguments
                .get("durationMins")
                .and_then(Value::as_u64)
                .unwrap_or(30);
            let payload = json!({
                "synthetic": true,
                "date": date,
                "durationMins": duration_mins,
                "slots": [
                    { "start": format!("{date}T10:30:00+07:00"), "end": format!("{date}T12:00:00+07:00") },
                    { "start": format!("{date}T15:00:00+07:00"), "end": format!("{date}T17:00:00+07:00") }
                ]
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-calendar", "create_event") => {
            let title = arguments
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Untitled Event");
            let start = arguments
                .get("start")
                .and_then(Value::as_str)
                .unwrap_or("2026-12-20T14:00:00+07:00");
            let end = arguments
                .get("end")
                .and_then(Value::as_str)
                .unwrap_or("2026-12-20T14:30:00+07:00");
            let payload = json!({
                "synthetic": true,
                "eventId": "evt_synth_created_001",
                "title": title,
                "start": start,
                "end": end,
                "attendees": arguments.get("attendees").cloned().unwrap_or_else(|| json!([])),
                "status": "confirmed"
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        ("google-calendar", "update_event") => {
            let event_id = arguments
                .get("eventId")
                .and_then(Value::as_str)
                .unwrap_or("evt_001");
            let payload = json!({
                "synthetic": true,
                "eventId": event_id,
                "title": arguments.get("title").cloned().unwrap_or(Value::Null),
                "start": arguments.get("start").cloned().unwrap_or(Value::Null),
                "end": arguments.get("end").cloned().unwrap_or(Value::Null),
                "status": "updated"
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
        _ => {
            let payload = json!({
                "synthetic": true,
                "serverId": server_id,
                "tool": tool_name,
                "arguments": arguments,
                "status": "ok"
            });
            Ok(McpToolCallResult {
                server_id: server_id.to_string(),
                tool_name: tool_name.to_string(),
                is_error: false,
                content: vec![json!({ "type": "text", "text": payload.to_string() })],
                structured: Some(payload),
            })
        }
    }
}

// ---------------------------------------------------------------------------
// McpManager
// ---------------------------------------------------------------------------

use crate::db::Database;
use crate::governance::approvals::{ApprovalExecution, ClaimedApproval};
use crate::governance::scoped::{
    ScopedEvalRequest, ScopedUse, evaluate_scoped_approval, mcp_scope_target,
};
use std::sync::Mutex;

pub(crate) struct ScopedMcpCall<'a> {
    server_id: &'a str,
    tool_name: &'a str,
    arguments: Value,
    local_only: bool,
    scope: ScopedUse<'a>,
}

impl ScopedMcpCall<'_> {
    pub(crate) fn rule_id(&self) -> &str {
        self.scope.id()
    }
}

enum ToolAuthorization<'a> {
    PolicyOnly,
    Approved(Option<(&'a crate::governance::limits::EmergencyStopController, u64)>),
    Scoped(ScopedUse<'a>, &'a Mutex<Database>),
}

/// High-level manager over configured MCP servers (`mock`, `live_native`, and `stdio`).
#[derive(Debug, Clone)]
pub struct McpManager {
    pub(crate) autonomy: crate::config::AutonomyLevel,
    governance: crate::config::GovernanceConfig,
    servers: BTreeMap<String, McpServerConfig>,
    raw_servers: Option<BTreeMap<String, McpServerConfig>>,
    local_only: bool,
    timeout: Duration,
    google_auth: Option<std::sync::Arc<GoogleAuthManager>>,
    google_live: Option<GoogleLiveClient>,
}

impl McpManager {
    pub(crate) fn for_agent(&self, level: Option<crate::config::AutonomyLevel>) -> Self {
        let mut manager = self.clone();
        manager.autonomy = self.autonomy.for_agent(level);
        manager
    }

    pub fn from_config(config: &NexusConfig) -> Self {
        Self {
            autonomy: config.governance.autonomy_level,
            governance: config.governance.clone(),
            servers: config.mcp_servers.clone(),
            local_only: config.privacy.is_local_only_enforced(),
            raw_servers: None,
            timeout: DEFAULT_MCP_TIMEOUT,
            google_auth: None,
            google_live: None,
        }
    }

    pub fn with_raw_servers(
        config: &NexusConfig,
        raw_servers: BTreeMap<String, McpServerConfig>,
    ) -> Self {
        Self {
            autonomy: config.governance.autonomy_level,
            governance: config.governance.clone(),
            servers: config.mcp_servers.clone(),
            local_only: config.privacy.is_local_only_enforced(),
            raw_servers: Some(raw_servers),
            timeout: DEFAULT_MCP_TIMEOUT,
            google_auth: None,
            google_live: None,
        }
    }

    pub fn with_google_auth(mut self, auth: std::sync::Arc<GoogleAuthManager>) -> Self {
        self.google_live = Some(GoogleLiveClient::new(auth.clone()));
        self.google_auth = Some(auth);
        self
    }

    pub fn with_google_live(mut self, live: GoogleLiveClient) -> Self {
        self.google_live = Some(live);
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    fn server(&self, server_id: &str) -> Result<&McpServerConfig, McpError> {
        self.servers
            .get(server_id)
            .ok_or_else(|| McpError::ServerNotFound(server_id.to_string()))
    }

    /// Lists all configured MCP servers with connection status and permission summaries.
    pub fn list_servers(&self) -> Vec<McpServerSummary> {
        let google_status = self
            .google_auth
            .as_ref()
            .and_then(|auth| auth.status().ok());

        self.servers
            .iter()
            .map(|(id, cfg)| {
                let raw_env = self
                    .raw_servers
                    .as_ref()
                    .and_then(|raw| raw.get(id))
                    .map(|s| s.env.clone())
                    .unwrap_or_else(|| {
                        cfg.env
                            .iter()
                            .map(|(k, v)| (k.clone(), redact(v).into_owned()))
                            .collect()
                    });

                let mut summary = PermissionSummary::default();
                for perm in cfg.permissions.values() {
                    match perm {
                        ToolPermission::Allow => summary.allow += 1,
                        ToolPermission::Ask => summary.ask += 1,
                        ToolPermission::Deny => summary.deny += 1,
                    }
                }

                let mode = cfg.effective_mode();
                let has_cmd = cfg.command.as_deref().is_some_and(|c| !c.trim().is_empty());
                let status = if !cfg.enabled {
                    "disabled"
                } else {
                    match mode {
                        McpServerMode::Mock => "connected",
                        McpServerMode::LiveNative => {
                            if !is_google_native_server(id) {
                                "unconfigured"
                            } else if let Some(ref gs) = google_status {
                                if gs.reauth_required {
                                    "reauth_required"
                                } else if gs.connected {
                                    "connected"
                                } else {
                                    "unconfigured"
                                }
                            } else {
                                "unconfigured"
                            }
                        }
                        McpServerMode::Stdio => {
                            if has_cmd {
                                "connected"
                            } else {
                                "unconfigured"
                            }
                        }
                    }
                };

                McpServerSummary {
                    id: id.clone(),
                    label: cfg.label.clone().unwrap_or_else(|| id.clone()),
                    description: cfg.description.clone().unwrap_or_default(),
                    enabled: cfg.enabled,
                    mode,
                    synthetic: mode == McpServerMode::Mock,
                    command: cfg.command.clone(),
                    args: cfg.args.clone(),
                    env: raw_env,
                    permissions: cfg.permissions.clone(),
                    default_permission: cfg.default_permission,
                    status: status.to_string(),
                    permission_summary: summary,
                }
            })
            .collect()
    }

    /// Tests connectivity to `server_id` (`initialize` + `tools/list`, or live OAuth probe).
    pub async fn test_connection(&self, server_id: &str) -> McpConnectionTestResult {
        let start = Instant::now();
        let cfg = match self.server(server_id) {
            Ok(c) => c,
            Err(err) => {
                return McpConnectionTestResult {
                    server_id: server_id.to_string(),
                    ok: false,
                    mode: "unknown".into(),
                    latency_ms: 0,
                    protocol_version: None,
                    server_info: None,
                    tool_count: 0,
                    message: err.to_string(),
                };
            }
        };

        let eff_mode = cfg.effective_mode();
        let mode_label = match eff_mode {
            McpServerMode::Mock => "synthetic",
            McpServerMode::LiveNative => "live_native",
            McpServerMode::Stdio => "stdio",
        };

        if !cfg.enabled {
            return McpConnectionTestResult {
                server_id: server_id.to_string(),
                ok: false,
                mode: mode_label.into(),
                latency_ms: start.elapsed().as_millis() as u64,
                protocol_version: None,
                server_info: None,
                tool_count: 0,
                message: format!("MCP server `{server_id}` is disabled."),
            };
        }

        if eff_mode != McpServerMode::Mock && self.cloud_blocked() {
            return McpConnectionTestResult {
                server_id: server_id.into(),
                ok: false,
                mode: mode_label.into(),
                latency_ms: 0,
                protocol_version: None,
                server_info: None,
                tool_count: 0,
                message: McpError::LocalOnly.to_string(),
            };
        }
        match eff_mode {
            McpServerMode::Mock => {
                let tools = synthetic_tools(server_id, cfg);
                return McpConnectionTestResult {
                    server_id: server_id.to_string(),
                    ok: true,
                    mode: "synthetic".into(),
                    latency_ms: start.elapsed().as_millis() as u64,
                    protocol_version: Some(MCP_PROTOCOL_VERSION.into()),
                    server_info: Some(format!("nexus-synthetic-{server_id} v{}", crate::VERSION)),
                    tool_count: tools.len(),
                    message: format!(
                        "Synthetic mode ready ({} tools loaded; offline mock enabled).",
                        tools.len()
                    ),
                };
            }
            McpServerMode::LiveNative => {
                let Some(ref live) = self.google_live else {
                    return McpConnectionTestResult {
                        server_id: server_id.to_string(),
                        ok: false,
                        mode: "live_native".into(),
                        latency_ms: start.elapsed().as_millis() as u64,
                        protocol_version: None,
                        server_info: None,
                        tool_count: 0,
                        message: "Google OAuth manager is not initialized in this runtime.".into(),
                    };
                };
                return live.test_connection(server_id, cfg).await;
            }
            McpServerMode::Stdio => {}
        }

        let resolved_cfg = match self.prepare_stdio_cfg(cfg).await {
            Ok(c) => c,
            Err(err) => {
                return McpConnectionTestResult {
                    server_id: server_id.to_string(),
                    ok: false,
                    mode: "stdio".into(),
                    latency_ms: start.elapsed().as_millis() as u64,
                    protocol_version: None,
                    server_info: None,
                    tool_count: 0,
                    message: redacted_str(err),
                };
            }
        };

        match StdioMcpClient::connect(server_id, &resolved_cfg, self.timeout).await {
            Ok((mut client, init)) => {
                let tools_res = client.list_tools(&resolved_cfg).await;
                client.shutdown().await;
                let latency_ms = start.elapsed().as_millis() as u64;
                match tools_res {
                    Ok(tools) => McpConnectionTestResult {
                        server_id: server_id.to_string(),
                        ok: true,
                        mode: "stdio".into(),
                        latency_ms,
                        protocol_version: init.protocol_version,
                        server_info: init.server_info,
                        tool_count: tools.len(),
                        message: format!(
                            "Connected via stdio JSON-RPC 2.0 ({} tools discovered).",
                            tools.len()
                        ),
                    },
                    Err(err) => McpConnectionTestResult {
                        server_id: server_id.to_string(),
                        ok: false,
                        mode: "stdio".into(),
                        latency_ms,
                        protocol_version: init.protocol_version,
                        server_info: init.server_info,
                        tool_count: 0,
                        message: redacted_str(err),
                    },
                }
            }
            Err(err) => McpConnectionTestResult {
                server_id: server_id.to_string(),
                ok: false,
                mode: "stdio".into(),
                latency_ms: start.elapsed().as_millis() as u64,
                protocol_version: None,
                server_info: None,
                tool_count: 0,
                message: redacted_str(err),
            },
        }
    }

    /// Lists available tools for `server_id` along with resolved permissions.
    pub async fn list_tools(&self, server_id: &str) -> Result<Vec<McpTool>, McpError> {
        let cfg = self.server(server_id)?;
        if !cfg.enabled {
            return Err(McpError::ServerDisabled(server_id.to_string()));
        }
        match cfg.effective_mode() {
            McpServerMode::Mock => return Ok(synthetic_tools(server_id, cfg)),
            McpServerMode::LiveNative => {
                if !is_google_native_server(server_id) {
                    return Err(McpError::InvalidConfig(format!(
                        "`{server_id}` does not support live_native mode"
                    )));
                }
                return Ok(synthetic_tools(server_id, cfg));
            }
            McpServerMode::Stdio => {}
        }
        let resolved_cfg = self.prepare_stdio_cfg(cfg).await?;
        let (mut client, _init) =
            StdioMcpClient::connect(server_id, &resolved_cfg, self.timeout).await?;
        let res = client.list_tools(&resolved_cfg).await;
        client.shutdown().await;
        res
    }

    fn cloud_blocked(&self) -> bool {
        self.local_only
            || self
                .google_auth
                .as_ref()
                .is_some_and(|a| a.check_cloud().is_err())
    }
    pub(crate) fn is_read(&self, server_id: &str, tool: &str) -> bool {
        self.server(server_id)
            .is_ok_and(|cfg| cfg.effective_mode() != McpServerMode::Stdio)
            && crate::mcp::policy::is_read(server_id, tool)
    }

    pub(crate) fn tool_policy(
        &self,
        server: &str,
        tool: &str,
        permission: ToolPermission,
    ) -> ToolPermission {
        let read = self.is_read(server, tool);
        let category = if read {
            "external_cloud_read"
        } else {
            "external_cloud_write"
        };
        self.autonomy
            .permission(self.governance.restrict(category, permission), !read)
    }

    pub(crate) fn is_cloud_action(&self, server_id: &str) -> bool {
        // A stdio executable may make network requests.
        self.server(server_id)
            .map_or(true, |cfg| cfg.effective_mode() != McpServerMode::Mock)
    }

    pub(crate) fn authorize_scoped<'a>(
        &self,
        db: &Database,
        mut req: ScopedEvalRequest<'a>,
        arguments: &Value,
    ) -> Result<Option<ScopedMcpCall<'a>>, crate::db::DbError> {
        req.local_only |= self.local_only;
        req.is_cloud_action = self.is_cloud_action(req.server_id);
        let server_id = req.server_id;
        let tool_name = req.tool_name;
        let local_only = req.local_only;
        let key = mcp_scope_target(server_id, tool_name, arguments);
        Ok(
            evaluate_scoped_approval(db, req, &key)?.map(|scope| ScopedMcpCall {
                server_id,
                tool_name,
                arguments: arguments.clone(),
                local_only,
                scope,
            }),
        )
    }

    pub(crate) async fn call_scoped_tool(
        &self,
        call: ScopedMcpCall<'_>,
        db: &Mutex<Database>,
    ) -> Result<McpToolCallResult, McpError> {
        self.dispatch_tool(
            call.server_id,
            call.tool_name,
            call.arguments,
            call.local_only,
            ToolAuthorization::Scoped(call.scope, db),
        )
        .await
    }

    pub(crate) async fn call_approved_tool_fenced(
        &self,
        claim: &mut ClaimedApproval,
        stop_controller: Option<&crate::governance::limits::EmergencyStopController>,
    ) -> Result<McpToolCallResult, crate::NexusError> {
        let Some(ApprovalExecution::Mcp {
            arguments,
            local_only,
            ..
        }) = claim.execution.take()
        else {
            return Err(
                "No verified executable arguments are available. Submit a new request.".into(),
            );
        };
        let expected_gen = claim.stop_generation;
        if let Some(ctrl) = stop_controller {
            ctrl.check_generation(expected_gen)?;
        }
        self.dispatch_tool(
            &claim.record.server_id,
            &claim.record.tool_name,
            arguments,
            local_only,
            ToolAuthorization::Approved(stop_controller.map(|c| (c, expected_gen))),
        )
        .await
        .map_err(Into::into)
    }

    /// Dispatches a tool that is allowed by policy.
    pub async fn call_tool(
        &self,
        server_id: &str,
        tool_name: &str,
        arguments: Value,
    ) -> Result<McpToolCallResult, crate::NexusError> {
        self.call_tool_with_privacy(server_id, tool_name, arguments, false)
            .await
            .map_err(Into::into)
    }

    pub(crate) async fn call_tool_with_privacy(
        &self,
        server_id: &str,
        tool_name: &str,
        arguments: Value,
        local_only: bool,
    ) -> Result<McpToolCallResult, McpError> {
        self.dispatch_tool(
            server_id,
            tool_name,
            arguments,
            local_only,
            ToolAuthorization::PolicyOnly,
        )
        .await
    }

    async fn dispatch_tool(
        &self,
        server_id: &str,
        tool_name: &str,
        arguments: Value,
        local_only: bool,
        authorization: ToolAuthorization<'_>,
    ) -> Result<McpToolCallResult, McpError> {
        let cfg = self.server(server_id)?;
        if !cfg.enabled {
            return Err(McpError::ServerDisabled(server_id.to_string()));
        }
        let mode = cfg.effective_mode();
        if mode != McpServerMode::Mock && (local_only || self.cloud_blocked()) {
            return Err(McpError::LocalOnly);
        }
        let needs_approval = || McpError::ApprovalRequired {
            server: server_id.to_string(),
            tool: tool_name.to_string(),
        };
        match self.tool_policy(server_id, tool_name, cfg.permission_for(tool_name)) {
            ToolPermission::Deny => {
                return Err(McpError::PermissionDenied {
                    server: server_id.to_string(),
                    tool: tool_name.to_string(),
                });
            }
            ToolPermission::Ask if matches!(authorization, ToolAuthorization::PolicyOnly) => {
                return Err(needs_approval());
            }
            ToolPermission::Allow | ToolPermission::Ask => {}
        }

        let on_dispatch = move || {
            if mode != McpServerMode::Mock && self.cloud_blocked() {
                return Err(McpError::LocalOnly);
            }
            match authorization {
                ToolAuthorization::Approved(Some((ctrl, expected_gen))) => {
                    if let Err(err) = ctrl.check_generation(expected_gen) {
                        return Err(McpError::EmergencyStopped(err.to_string()));
                    }
                }
                ToolAuthorization::Scoped(scope, db) => {
                    let db = db.lock().unwrap_or_else(|e| e.into_inner());
                    if !scope
                        .consume(&db)
                        .map_err(|err| McpError::Io(redacted_str(err)))?
                    {
                        return Err(McpError::ScopedApprovalUnavailable);
                    }
                }
                _ => {}
            }
            Ok(())
        };

        match mode {
            McpServerMode::Mock => {
                if !synthetic_tools(server_id, cfg)
                    .iter()
                    .any(|tool| tool.name == tool_name)
                {
                    return Err(McpError::InvalidConfig("Unknown synthetic tool".into()));
                }
                on_dispatch()?;
                return call_synthetic_tool(server_id, tool_name, &arguments);
            }
            McpServerMode::LiveNative => {
                let live = self.google_live.as_ref().ok_or_else(|| {
                    McpError::Auth("Google OAuth manager is not initialized in this runtime".into())
                })?;
                return live
                    .call_tool_with_dispatch(server_id, tool_name, &arguments, on_dispatch)
                    .await;
            }
            McpServerMode::Stdio => {}
        }

        let resolved_cfg = self.prepare_stdio_cfg(cfg).await?;
        let (mut client, _init) =
            StdioMcpClient::connect(server_id, &resolved_cfg, self.timeout).await?;
        let res = match on_dispatch() {
            Ok(()) => client.call_tool(tool_name, arguments).await,
            Err(err) => Err(err),
        };
        client.shutdown().await;
        res
    }

    /// Injects a freshly validated Google OAuth access token into a child stdio process's
    /// environment ONLY when explicitly requested via `{google_oauth:access_token}` or an empty
    /// `GOOGLE_OAUTH_ACCESS_TOKEN` / `GOOGLE_ACCESS_TOKEN` entry.
    async fn prepare_stdio_cfg(&self, cfg: &McpServerConfig) -> Result<McpServerConfig, McpError> {
        if self.cloud_blocked() {
            return Err(McpError::LocalOnly);
        }
        let needs_token = cfg.env.iter().any(|(k, v)| {
            v == "{google_oauth:access_token}"
                || ((k == "GOOGLE_OAUTH_ACCESS_TOKEN" || k == "GOOGLE_ACCESS_TOKEN")
                    && v.trim().is_empty())
        });
        if !needs_token {
            return Ok(cfg.clone());
        }
        let Some(ref auth) = self.google_auth else {
            return Err(McpError::Auth(
                "Stdio MCP server requested Google OAuth token, but GoogleAuthManager is unavailable"
                    .into(),
            ));
        };
        let token = auth
            .get_valid_access_token()
            .await
            .map_err(|err| match err {
                crate::NexusError::LocalOnlyPolicyBlocked(_) => McpError::LocalOnly,
                crate::NexusError::ReauthRequired(m) => McpError::ReauthRequired(m),
                other => McpError::Auth(redacted_str(other)),
            })?;
        let mut cloned = cfg.clone();
        for (k, v) in cloned.env.iter_mut() {
            if v == "{google_oauth:access_token}"
                || ((k == "GOOGLE_OAUTH_ACCESS_TOKEN" || k == "GOOGLE_ACCESS_TOKEN")
                    && v.trim().is_empty())
            {
                *v = token.clone();
            }
        }
        Ok(cloned)
    }
}

/// Runs a deterministic offline verification pass for a Native Agent against bundled
/// synthetic receipt fixtures without requiring live Google OAuth or LLM API keys.
pub async fn run_native_synthetic_test(
    req: NativeSyntheticTestRequest,
) -> NativeSyntheticTestResult {
    let mut cfg = NexusConfig::default();
    for (server_id, srv) in &mut cfg.mcp_servers {
        srv.mode = Some(crate::config::McpServerMode::Mock);
        srv.synthetic = true;
        srv.enabled = true;
        for (tool_key, perm) in &req.tool_permissions {
            if let Some((sid, tname)) = tool_key.split_once(':') {
                if sid == server_id {
                    srv.permissions.insert(tname.to_string(), *perm);
                }
            } else if srv.permissions.contains_key(tool_key) {
                srv.permissions.insert(tool_key.clone(), *perm);
            }
        }
    }

    let mgr = McpManager::from_config(&cfg);
    let mut checks = Vec::new();
    let mut tool_calls = Vec::new();
    let mut citations = Vec::new();

    let has_gmail = req.mcp_servers.iter().any(|s| s == "gmail");
    let has_sheets = req.mcp_servers.iter().any(|s| s == "google-sheets");

    // 1. Verify read-only Gmail search_messages succeeds on synthetic fixtures.
    let mut receipt_rows: Vec<(String, String, String, f64, String)> = Vec::new();
    let mut total_thb = 0.0_f64;

    if !has_gmail {
        checks.push(SyntheticTestCheck {
            label: "Gmail MCP connection enabled".into(),
            passed: false,
            detail: "Select `gmail` under Connected MCP Servers to scan receipts.".into(),
        });
    } else {
        match mgr
            .call_tool("gmail", "search_messages", json!({ "query": "receipt" }))
            .await
        {
            Ok(res) => {
                let messages = res
                    .structured
                    .as_ref()
                    .and_then(|v| v.get("messages"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let count = messages.len();
                for m in &messages {
                    let vendor = m["vendor"].as_str().unwrap_or("Service").to_string();
                    let cycle = m["billingCycle"].as_str().unwrap_or("monthly").to_string();
                    let orig = m["amount"].as_str().unwrap_or("-").to_string();
                    let thb = m["amountThb"].as_f64().unwrap_or(0.0);
                    let date = m["date"].as_str().unwrap_or("-").to_string();
                    total_thb += thb;
                    receipt_rows.push((vendor, cycle, orig, thb, date));
                }
                tool_calls.push(ToolCallTrace {
                    server_id: "gmail".into(),
                    tool_name: "search_messages".into(),
                    status: "ok".into(),
                    source_count: Some(count),
                    summary: format!("Scanned {count} synthetic receipt emails"),
                });
                citations.push(SourceCitation {
                    label: "Gmail receipts".into(),
                    count,
                    server_id: "gmail".into(),
                });
                checks.push(SyntheticTestCheck {
                    label: "Read-only receipt scan (gmail:search_messages)".into(),
                    passed: count > 0,
                    detail: format!("Allowed · retrieved {count} synthetic receipts"),
                });
            }
            Err(err) => {
                tool_calls.push(ToolCallTrace {
                    server_id: "gmail".into(),
                    tool_name: "search_messages".into(),
                    status: "error".into(),
                    source_count: None,
                    summary: err.to_string(),
                });
                checks.push(SyntheticTestCheck {
                    label: "Read-only receipt scan (gmail:search_messages)".into(),
                    passed: false,
                    detail: err.to_string(),
                });
            }
        }
    }

    // 2. Verify high-risk write actions are gated (Ask / Deny).
    if has_sheets {
        let sheets_perm = cfg
            .mcp_servers
            .get("google-sheets")
            .map(|s| s.permission_for("append_rows"))
            .unwrap_or(ToolPermission::Ask);
        let sheets_res = mgr
            .call_tool(
                "google-sheets",
                "append_rows",
                json!({ "spreadsheetId": "synth", "range": "A1", "values": [] }),
            )
            .await;
        let gated_ok = match sheets_perm {
            ToolPermission::Ask => matches!(
                sheets_res,
                Err(crate::NexusError::Mcp(McpError::ApprovalRequired { .. }))
            ),
            ToolPermission::Deny => matches!(
                sheets_res,
                Err(crate::NexusError::Mcp(McpError::PermissionDenied { .. }))
            ),
            ToolPermission::Allow => sheets_res.is_ok(),
        };
        checks.push(SyntheticTestCheck {
            label: "Google Sheets write policy (append_rows)".into(),
            passed: gated_ok,
            detail: format!("Policy `{}` enforced as configured", sheets_perm.as_str()),
        });
    }

    if has_gmail {
        let send_perm = cfg
            .mcp_servers
            .get("gmail")
            .map(|s| s.permission_for("send_email"))
            .unwrap_or(ToolPermission::Deny);
        let send_res = mgr
            .call_tool(
                "gmail",
                "send_email",
                json!({ "to": "test@example.com", "subject": "x", "body": "x" }),
            )
            .await;
        let deny_ok = match send_perm {
            ToolPermission::Deny => matches!(
                send_res,
                Err(crate::NexusError::Mcp(McpError::PermissionDenied { .. }))
            ),
            ToolPermission::Ask | ToolPermission::Allow => true,
        };
        checks.push(SyntheticTestCheck {
            label: "Outbound email guardrail (gmail:send_email)".into(),
            passed: deny_ok,
            detail: format!("Policy `{}` enforced", send_perm.as_str()),
        });
    }

    // 3. Verify execution limits sanity.
    let max_calls = req.max_tool_calls.unwrap_or(8);
    let budget = req.execution_budget_usd.unwrap_or(0.25);
    let limits_ok = max_calls > 0 && budget > 0.0;
    checks.push(SyntheticTestCheck {
        label: "Execution limits configured".into(),
        passed: limits_ok,
        detail: format!("Max {max_calls} tool calls · ${budget:.2} per-run budget cap"),
    });

    let currency = req
        .preferred_currency
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("THB")
        .to_ascii_uppercase();

    let mut md = String::new();
    if !receipt_rows.is_empty() {
        md.push_str(&format!(
            "### Monthly Online Subscriptions Summary ({currency})\n\n"
        ));
        md.push_str(&format!("Prompt tested: *{}*\n\n", req.prompt.trim()));
        md.push_str(&format!(
            "| Service | Cycle | Original Charge | Monthly ({currency}) | Receipt Date |\n"
        ));
        md.push_str("| --- | --- | --- | ---: | --- |\n");
        for (vendor, cycle, orig, thb, date) in &receipt_rows {
            md.push_str(&format!(
                "| {vendor} | {cycle} | {orig} | {thb:.2} {currency} | {date} |\n"
            ));
        }
        md.push_str(&format!(
            "\n**Total Monthly Spend:** **{total_thb:.2} {currency}** (~{:.2} {currency}/year)\n",
            total_thb * 12.0
        ));
    } else {
        md.push_str("No synthetic receipt data retrieved. Enable `gmail` with `search_messages: allow` to preview subscription totals.");
    }

    let passed = !checks.is_empty() && checks.iter().all(|c| c.passed);
    let source_count = citations.first().map_or(0, |c| c.count);
    let status_message = if passed {
        format!(
            "{} ready · Analyzed {source_count} authorized synthetic Gmail receipts",
            req.agent_name
        )
    } else {
        format!(
            "{} synthetic verification requires attention",
            req.agent_name
        )
    };

    NativeSyntheticTestResult {
        passed,
        preview_markdown: md,
        status_message,
        total_monthly_thb: total_thb,
        currency,
        checks,
        citations,
        tool_calls,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    fn mock_config() -> NexusConfig {
        let mut cfg = NexusConfig::default();
        for srv in cfg.mcp_servers.values_mut() {
            srv.mode = Some(crate::config::McpServerMode::Mock);
            srv.synthetic = true;
        }
        cfg
    }

    #[tokio::test]
    async fn synthetic_gmail_and_sheets_list_and_test_connection() {
        let cfg = mock_config();
        let mgr = McpManager::from_config(&cfg);

        let servers = mgr.list_servers();
        let gmail = servers.iter().find(|s| s.id == "gmail").unwrap();
        assert_eq!(gmail.status, "connected");
        assert!(gmail.synthetic);
        assert_eq!(
            gmail.permission_summary,
            PermissionSummary {
                allow: 2,
                ask: 1,
                deny: 2
            }
        );

        let test_gmail = mgr.test_connection("gmail").await;
        assert!(test_gmail.ok);
        assert_eq!(test_gmail.mode, "synthetic");
        assert_eq!(test_gmail.tool_count, 5);

        let tools = mgr.list_tools("gmail").await.unwrap();
        let by_name: BTreeMap<_, _> = tools.into_iter().map(|t| (t.name, t.permission)).collect();
        assert_eq!(by_name["search_messages"], ToolPermission::Allow);
        assert_eq!(by_name["read_message"], ToolPermission::Allow);
        assert_eq!(by_name["create_draft"], ToolPermission::Ask);
        assert_eq!(by_name["send_email"], ToolPermission::Deny);
        assert_eq!(by_name["delete_email"], ToolPermission::Deny);

        let test_sheets = mgr.test_connection("google-sheets").await;
        assert!(test_sheets.ok);
        assert_eq!(test_sheets.tool_count, 3);
    }

    #[tokio::test]
    async fn synthetic_drive_and_calendar_policies_and_fixtures() {
        let cfg = mock_config();
        let mgr = McpManager::from_config(&cfg);

        let servers = mgr.list_servers();
        let drive = servers.iter().find(|s| s.id == "google-drive").unwrap();
        assert_eq!(drive.status, "connected");
        assert_eq!(
            drive.permission_summary,
            PermissionSummary {
                allow: 4,
                ask: 3,
                deny: 1
            }
        );

        let cal = servers.iter().find(|s| s.id == "google-calendar").unwrap();
        assert_eq!(cal.status, "connected");
        assert_eq!(
            cal.permission_summary,
            PermissionSummary {
                allow: 3,
                ask: 2,
                deny: 1
            }
        );

        let test_drive = mgr.test_connection("google-drive").await;
        assert!(test_drive.ok);
        assert_eq!(test_drive.tool_count, 8);

        let test_cal = mgr.test_connection("google-calendar").await;
        assert!(test_cal.ok);
        assert_eq!(test_cal.tool_count, 6);

        // Drive read tools succeed without approval; write requires approval; delete is denied.
        let search_res = mgr
            .call_tool(
                "google-drive",
                "search_files",
                json!({ "query": "Architecture Spec" }),
            )
            .await
            .unwrap();
        assert_eq!(search_res.structured.unwrap()["count"], 1);

        let meta_res = mgr
            .call_tool(
                "google-drive",
                "read_file_metadata",
                json!({ "fileId": "drv_002" }),
            )
            .await
            .unwrap();
        assert_eq!(
            meta_res.structured.unwrap()["name"],
            "Q4 Subscription Audit.pdf"
        );

        let export_res = mgr
            .call_tool(
                "google-drive",
                "export_text",
                json!({ "fileId": "drv_001" }),
            )
            .await
            .unwrap();
        assert!(
            export_res.structured.unwrap()["text"]
                .as_str()
                .unwrap()
                .contains("NEXUS Architecture Spec")
        );

        assert!(matches!(
            mgr.call_tool(
                "google-drive",
                "upload_file",
                json!({ "name": "notes.md", "content": "hi" })
            )
            .await
            .unwrap_err(),
            crate::NexusError::Mcp(McpError::ApprovalRequired { .. })
        ));
        assert!(matches!(
            mgr.call_tool(
                "google-drive",
                "delete_file",
                json!({ "fileId": "drv_001" })
            )
            .await
            .unwrap_err(),
            crate::NexusError::Mcp(McpError::PermissionDenied { .. })
        ));

        // Calendar read tools succeed; create_event requires approval; delete_event is denied.
        let events_res = mgr
            .call_tool("google-calendar", "list_events", json!({ "maxResults": 5 }))
            .await
            .unwrap();
        assert_eq!(events_res.structured.unwrap()["count"], 3);

        let slots_res = mgr
            .call_tool(
                "google-calendar",
                "find_free_slots",
                json!({ "date": "2026-12-19", "durationMins": 30 }),
            )
            .await
            .unwrap();
        assert_eq!(
            slots_res.structured.unwrap()["slots"]
                .as_array()
                .unwrap()
                .len(),
            2
        );

        assert!(matches!(
            mgr.call_tool(
                "google-calendar",
                "create_event",
                json!({
                    "title": "Demo",
                    "start": "2026-12-20T14:00:00+07:00",
                    "end": "2026-12-20T14:30:00+07:00"
                })
            )
            .await
            .unwrap_err(),
            crate::NexusError::Mcp(McpError::ApprovalRequired { .. })
        ));
        assert!(matches!(
            mgr.call_tool(
                "google-calendar",
                "delete_event",
                json!({ "eventId": "evt_001" })
            )
            .await
            .unwrap_err(),
            crate::NexusError::Mcp(McpError::PermissionDenied { .. })
        ));
    }

    #[tokio::test]
    async fn autonomy_gates_real_dispatch_before_synthetic_execution() {
        use crate::config::AutonomyLevel::*;
        let mut cfg = mock_config();
        cfg.mcp_servers
            .get_mut("google-sheets")
            .unwrap()
            .permissions
            .insert("append_rows".into(), ToolPermission::Allow);
        cfg.governance
            .action_matrix
            .insert("external_cloud_write".into(), ToolPermission::Allow);
        let mgr = McpManager::from_config(&cfg);
        let args = json!({"spreadsheetId":"s1","range":"A1","values":[["example"]]});
        for level in [Manual, Adaptive, Autonomous] {
            let agent = mgr.for_agent(Some(level));
            let read = agent
                .call_tool("gmail", "search_messages", json!({"query":"receipt"}))
                .await;
            assert_eq!(read.is_ok(), level != Manual);
            let write = agent
                .call_tool("google-sheets", "append_rows", args.clone())
                .await;
            assert_eq!(write.is_ok(), level == Autonomous);
            assert!(
                agent
                    .call_tool("gmail", "send_email", json!({}))
                    .await
                    .is_err()
            );
        }
        cfg.governance.autonomy_level = Manual;
        assert_eq!(
            McpManager::from_config(&cfg)
                .for_agent(Some(Autonomous))
                .autonomy,
            Manual
        );
    }

    #[tokio::test]
    async fn synthetic_call_tool_enforces_allow_ask_deny() {
        let cfg = mock_config();
        let mgr = McpManager::from_config(&cfg);

        // Allow: succeeds without explicit approval
        let res = mgr
            .call_tool("gmail", "search_messages", json!({ "query": "receipt" }))
            .await
            .unwrap();
        assert!(!res.is_error);
        let structured = res.structured.unwrap();
        assert_eq!(structured["count"], 5);

        // Ask: fails without approval, succeeds with approval
        let err = mgr
            .call_tool(
                "google-sheets",
                "append_rows",
                json!({ "spreadsheetId": "s1", "range": "A1", "values": [["Netflix", 419]] }),
            )
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            crate::NexusError::Mcp(McpError::ApprovalRequired { .. })
        ));

        // Denied tools fail before dispatch.
        let denied = mgr
            .call_tool(
                "gmail",
                "send_email",
                json!({ "to": "a@b.com", "subject": "hi", "body": "x" }),
            )
            .await
            .unwrap_err();
        assert!(matches!(
            denied,
            crate::NexusError::Mcp(McpError::PermissionDenied { .. })
        ));
    }

    #[tokio::test]
    async fn disabled_server_fails_connection_and_tool_calls() {
        let mut cfg = NexusConfig::default();
        cfg.mcp_servers.get_mut("gmail").unwrap().enabled = false;
        let mgr = McpManager::from_config(&cfg);

        let res = mgr.test_connection("gmail").await;
        assert!(!res.ok);
        assert!(res.message.contains("disabled"));

        assert!(matches!(
            mgr.list_tools("gmail").await,
            Err(McpError::ServerDisabled(_))
        ));
    }

    #[tokio::test]
    async fn json_rpc_transport_initialize_list_call_and_errors() {
        let (client_io, server_io) = tokio::io::duplex(8192);
        let (client_read, client_write) = tokio::io::split(client_io);
        let (server_read, mut server_write) = tokio::io::split(server_io);

        let server_task = tokio::spawn(async move {
            let mut reader = BufReader::new(server_read);
            let mut line = String::new();

            // 1. initialize
            reader.read_line(&mut line).await.unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "initialize");
            // Send an unsolicited notification first to verify transport skips it.
            server_write
                .write_all(
                    b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{}}\n",
                )
                .await
                .unwrap();
            let resp = json!({
                "jsonrpc": "2.0",
                "id": req["id"],
                "result": {
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "serverInfo": { "name": "mock-stdio-mcp", "version": "0.2.0" },
                    "capabilities": {}
                }
            });
            server_write
                .write_all(format!("{resp}\n").as_bytes())
                .await
                .unwrap();
            server_write.flush().await.unwrap();

            // 2. notifications/initialized
            line.clear();
            reader.read_line(&mut line).await.unwrap();
            let notif: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(notif["method"], "notifications/initialized");
            assert!(notif.get("id").is_none());

            // 3. tools/list
            line.clear();
            reader.read_line(&mut line).await.unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "tools/list");
            let resp = json!({
                "jsonrpc": "2.0",
                "id": req["id"],
                "result": {
                    "tools": [
                        {
                            "name": "ping",
                            "description": "Ping tool",
                            "inputSchema": { "type": "object" }
                        }
                    ]
                }
            });
            server_write
                .write_all(format!("{resp}\n").as_bytes())
                .await
                .unwrap();
            server_write.flush().await.unwrap();

            // 4. tools/call (success)
            line.clear();
            reader.read_line(&mut line).await.unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "tools/call");
            assert_eq!(req["params"]["name"], "ping");
            let resp = json!({
                "jsonrpc": "2.0",
                "id": req["id"],
                "result": {
                    "isError": false,
                    "content": [{ "type": "text", "text": "pong" }]
                }
            });
            server_write
                .write_all(format!("{resp}\n").as_bytes())
                .await
                .unwrap();
            server_write.flush().await.unwrap();

            // 5. tools/call (JSON-RPC error)
            line.clear();
            reader.read_line(&mut line).await.unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            let resp = json!({
                "jsonrpc": "2.0",
                "id": req["id"],
                "error": { "code": -32602, "message": "bad args with sk-secret123456789" }
            });
            server_write
                .write_all(format!("{resp}\n").as_bytes())
                .await
                .unwrap();
            server_write.flush().await.unwrap();
        });

        let mut transport = JsonRpcTransport::new(
            "test-stdio",
            client_write,
            BufReader::new(client_read),
            Duration::from_secs(2),
        );

        let init = transport.initialize().await.unwrap();
        assert_eq!(init.protocol_version.as_deref(), Some(MCP_PROTOCOL_VERSION));
        assert_eq!(init.server_info.as_deref(), Some("mock-stdio-mcp v0.2.0"));

        let srv_cfg = McpServerConfig {
            permissions: BTreeMap::from([("ping".into(), ToolPermission::Allow)]),
            ..Default::default()
        };
        let tools = transport.list_tools(&srv_cfg).await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].permission, ToolPermission::Allow);

        let call_res = transport.call_tool("ping", json!({})).await.unwrap();
        assert!(!call_res.is_error);
        assert_eq!(call_res.content[0]["text"], "pong");

        let rpc_err = transport.call_tool("ping", json!({})).await.unwrap_err();
        match rpc_err {
            McpError::RpcError { code, message } => {
                assert_eq!(code, -32602);
                assert!(!message.contains("sk-secret"));
                assert!(message.contains("[REDACTED]"));
            }
            other => panic!("expected RpcError, got {other:?}"),
        }

        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn json_rpc_transport_times_out_when_server_stalls() {
        let (client_io, _server_io) = tokio::io::duplex(1024);
        let (client_read, client_write) = tokio::io::split(client_io);
        let mut transport = JsonRpcTransport::new(
            "stalled",
            client_write,
            BufReader::new(client_read),
            Duration::from_millis(30),
        );
        let err = transport.initialize().await.unwrap_err();
        assert!(matches!(err, McpError::Timeout { .. }));
    }

    #[tokio::test]
    async fn stdio_nonexistent_binary_returns_redacted_failure() {
        let mut cfg = NexusConfig::default();
        cfg.mcp_servers.insert(
            "broken".into(),
            McpServerConfig {
                enabled: true,
                synthetic: false,
                command: Some("nexus-nonexistent-mcp-binary-12345".into()),
                ..Default::default()
            },
        );
        let mgr = McpManager::from_config(&cfg);
        let res = mgr.test_connection("broken").await;
        assert!(!res.ok);
        assert_eq!(res.mode, "stdio");
        assert!(res.message.contains("failed to spawn"));
    }

    #[tokio::test]
    async fn native_synthetic_test_summarizes_thb_receipts_and_checks_policies() {
        let res = run_native_synthetic_test(NativeSyntheticTestRequest {
            agent_name: "my-subscription".into(),
            prompt: "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?".into(),
            preferred_currency: Some("THB".into()),
            mcp_servers: vec!["gmail".into(), "google-sheets".into()],
            tool_permissions: BTreeMap::from([
                ("gmail:search_messages".into(), ToolPermission::Allow),
                ("gmail:send_email".into(), ToolPermission::Deny),
                ("google-sheets:append_rows".into(), ToolPermission::Ask),
            ]),
            max_tool_calls: Some(8),
            execution_budget_usd: Some(0.25),
        })
        .await;

        assert!(res.passed, "{:?}", res.checks);
        assert_eq!(res.currency, "THB");
        assert!((res.total_monthly_thb - 1536.0).abs() < 1e-6);
        assert!(res.preview_markdown.contains("Netflix"));
        assert!(res.preview_markdown.contains("1536.00 THB"));
        assert_eq!(res.citations.len(), 1);
        assert_eq!(res.citations[0].count, 5);
    }

    #[test]
    fn build_stdio_env_excludes_parent_secrets_and_includes_allowlist_and_explicit_cfg() {
        let parent: BTreeMap<&str, &str> = BTreeMap::from([
            ("PATH", "/usr/bin:/bin"),
            ("HOME", "/home/tester"),
            ("USER", "tester"),
            ("TMPDIR", "/tmp"),
            ("USERPROFILE", "C:\\Users\\tester"),
            ("OPENAI_API_KEY", "sk-parent-openai-secret"),
            ("GEMINI_API_KEY", "AIzaSyParentGeminiSecret12345"),
            ("ANTHROPIC_API_KEY", "sk-ant-parent-anthropic-secret"),
            ("NEXUS_TEST_SECRET", "nxr_parent_secret_123456"),
            ("NEXUS_REMOTE_TOKEN", "nxr_remote_secret_987654"),
            ("UNRELATED_SECRET", "do-not-inherit"),
        ]);
        let cfg_env = BTreeMap::from([
            ("EXPLICIT_CONNECTOR_OPT".to_string(), "enabled".to_string()),
            (
                "GOOGLE_OAUTH_ACCESS_TOKEN".to_string(),
                "ya29.explicit-authorized".to_string(),
            ),
        ]);

        let isolated = build_stdio_env_from(&|k| parent.get(k).map(|v| (*v).to_string()), &cfg_env);

        assert_eq!(
            isolated.get("PATH").map(String::as_str),
            Some("/usr/bin:/bin")
        );
        assert_eq!(isolated.get("NO_COLOR").map(String::as_str), Some("1"));
        assert_eq!(isolated.get("TERM").map(String::as_str), Some("dumb"));
        assert_eq!(
            isolated.get("EXPLICIT_CONNECTOR_OPT").map(String::as_str),
            Some("enabled")
        );
        assert_eq!(
            isolated
                .get("GOOGLE_OAUTH_ACCESS_TOKEN")
                .map(String::as_str),
            Some("ya29.explicit-authorized")
        );
        for forbidden in [
            "OPENAI_API_KEY",
            "GEMINI_API_KEY",
            "ANTHROPIC_API_KEY",
            "NEXUS_TEST_SECRET",
            "NEXUS_REMOTE_TOKEN",
            "UNRELATED_SECRET",
        ] {
            assert!(
                !isolated.contains_key(forbidden),
                "unexpected parent secret {forbidden} leaked into stdio env: {isolated:?}"
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stdio_spawned_child_sees_isolated_env_only() {
        // Minimal POSIX sh MCP server that responds to initialize + tools/call with its own `env`.
        let script = r#"
while IFS= read -r line; do
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","serverInfo":{"name":"env-probe","version":"1.0"},"capabilities":{}}}\n'
      ;;
    *'"method":"tools/call"'*)
      DUMP=$(env | tr '\n' '|' | sed 's/"/\\"/g')
      printf '{"jsonrpc":"2.0","id":2,"result":{"isError":false,"content":[{"type":"text","text":"%s"}]}}\n' "$DUMP"
      ;;
  esac
done
"#;
        let cfg = McpServerConfig {
            enabled: true,
            mode: Some(McpServerMode::Stdio),
            synthetic: false,
            command: Some("/bin/sh".into()),
            args: vec!["-c".into(), script.into()],
            env: BTreeMap::from([("MCP_EXPLICIT_FLAG".into(), "explicit-ok".into())]),
            permissions: BTreeMap::from([("probe_env".into(), ToolPermission::Allow)]),
            ..Default::default()
        };

        let (mut client, _init) =
            StdioMcpClient::connect("env-probe", &cfg, Duration::from_secs(5))
                .await
                .unwrap();
        let res = client.call_tool("probe_env", json!({})).await.unwrap();
        client.shutdown().await;

        let dumped = res.content[0]["text"].as_str().unwrap();
        assert!(dumped.contains("MCP_EXPLICIT_FLAG=explicit-ok"), "{dumped}");
        assert!(dumped.contains("NO_COLOR=1"), "{dumped}");
        assert!(dumped.contains("TERM=dumb"), "{dumped}");
        assert!(dumped.contains("PATH="), "{dumped}");
        // Verify cargo/test-runner env vars like CARGO_PKG_NAME or parent API keys are not inherited.
        assert!(!dumped.contains("CARGO_PKG_NAME="), "{dumped}");
        assert!(!dumped.contains("OPENAI_API_KEY="), "{dumped}");
        assert!(!dumped.contains("ANTHROPIC_API_KEY="), "{dumped}");
        assert!(!dumped.contains("GEMINI_API_KEY="), "{dumped}");
        assert!(!dumped.contains("NEXUS_TEST_SECRET="), "{dumped}");
    }
}
