//! Phase 1 safe built-in core tools for General Chat and Native Agents.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::process::Command;

use crate::config::{Config, McpServerMode, NexusConfig, NexusPaths, ToolPermission};
use crate::domain::approval::ApprovalRecord;
use crate::domain::brain::{BrainCitation, BrainMatchMode, BrainScope};
use crate::domain::prompt_boundary::wrap_untrusted_context;
use crate::domain::task::{AcceptanceStatus, AssigneeType, TaskPriority, TaskRecord, TaskStatus};
use crate::mcp::McpManager;
use crate::providers::ollama::list_ollama_models;
use crate::providers::router::Router;
use crate::redact::{collapse_home_path, redact, sanitize_brain_text};
use crate::services::chat_service::RecentArtifactSummary;
use crate::storage::agent_store::AgentRegistry;
use crate::storage::approval_repo::{list_approvals, pending_approval_count};
use crate::storage::brain_index::{
    brain_root_has_markdown, search_brain_with_contents, sync_brain_index_with_privacy,
};
use crate::storage::brain_store::Brain;
use crate::storage::sqlite::{Database, now_unix};

use super::project_fs::{
    check_project_path, is_secret_or_blocked_path, read_project_file_bounded, resolve_project_root,
    search_project_files, validate_relative_path,
};

pub const BUILTIN_SERVER_ID: &str = "builtin";
pub const BUILTIN_FN_PREFIX: &str = "builtin__";
pub const MAX_BRAIN_READ_CHARS: usize = 12_000;
pub const MAX_BRAIN_WRITE_BYTES: usize = 32 * 1024;
pub const MAX_GIT_OUTPUT_BYTES: usize = 16 * 1024;
const GIT_TIMEOUT: Duration = Duration::from_secs(5);
const OLLAMA_PROBE_TIMEOUT: Duration = Duration::from_millis(1500);

/// Error returned by built-in tool execution, distinguishing Local-only blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuiltinToolError {
    /// Argument rejection before enhancement or any paid request.
    InvalidArguments(String),
    LocalOnly(String),
    Message(String),
}

impl std::fmt::Display for BuiltinToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidArguments(msg) | Self::LocalOnly(msg) | Self::Message(msg) => {
                f.write_str(msg)
            }
        }
    }
}

impl std::error::Error for BuiltinToolError {}

impl From<String> for BuiltinToolError {
    fn from(msg: String) -> Self {
        Self::Message(msg)
    }
}

impl From<&str> for BuiltinToolError {
    fn from(msg: &str) -> Self {
        Self::Message(msg.to_string())
    }
}

/// Image artifact returned directly by `builtin__image_generate` or `builtin__image_edit`.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltinImageArtifact {
    pub artifact_id: String,
    pub run_id: String,
    pub parent_artifact_id: Option<String>,
    pub edited_from: Option<String>,
    pub artifact_path: String,
    pub image_model: String,
    pub image_mime_type: String,
    pub enhanced_prompt: Option<String>,
    pub image_data_url: String,
    pub exif_stripped: bool,
    pub cost_usd: f64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

/// Static metadata and schema for a built-in core tool.
#[derive(Debug, Clone)]
pub struct BuiltinToolSpec {
    pub name: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub input_schema: fn() -> Value,
    pub default_permission: ToolPermission,
    pub mutating: bool,
}

/// Serializable descriptor exposed to Settings & Plugins UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinToolInfo {
    pub name: String,
    pub label: String,
    pub category: String,
    pub description: String,
    pub default_permission: ToolPermission,
    pub permission: ToolPermission,
    pub mutating: bool,
}

/// Runtime dependencies passed into built-in tool execution.
pub struct BuiltinToolContext<'a> {
    pub db: &'a Arc<Mutex<Database>>,
    pub brain: &'a Brain,
    pub brain_index_events: Option<(&'a dyn crate::scheduler::EventEmitter, bool)>,
    pub events: Option<&'a dyn crate::scheduler::EventEmitter>,
    pub router: &'a Arc<Router>,
    pub mcp: &'a Arc<McpManager>,
    pub paths: &'a NexusPaths,
    pub config: &'a Config,
    pub local_only: bool,
    pub temporary: bool,
    pub thread_id: Option<&'a str>,
    pub user_prompt: Option<&'a str>,
    pub explicit_source_artifact_id: Option<&'a str>,
    pub(crate) recent_artifacts: &'a [RecentArtifactSummary],
    pub run_id: Option<&'a str>,
    pub stop_generation: u64,
    pub scoped_project: Option<crate::domain::project::Project>,
    pub stop_controller: Option<&'a Arc<crate::governance::limits::EmergencyStopController>>,
}

/// Structured result produced by executing a built-in tool.
#[derive(Debug, Clone, Default)]
pub struct BuiltinToolOutput {
    pub payload: Value,
    pub source_count: Option<usize>,
    pub summary: String,
    pub brain_sources: Vec<String>,
    pub brain_citations: Vec<BrainCitation>,
    pub created_task: Option<TaskRecord>,
    pub generated_image: Option<BuiltinImageArtifact>,
    pub pending_approval: Option<ApprovalRecord>,
    pub edit_source_choices: Vec<String>,
}

fn empty_schema() -> Value {
    json!({
        "type": "object",
        "properties": {}
    })
}

fn brain_search_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "query": { "type": "string", "description": "Search query (keywords or natural language question)" },
            "scope": { "type": "string", "enum": ["personal", "agents", "projects"] },
            "top_k": { "type": "integer", "description": "1-8 (default 5)" }
        },
        "required": ["query"]
    })
}

fn brain_read_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Relative .md path in brain/" }
        },
        "required": ["path"]
    })
}

fn tasks_list_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "status": { "type": "string" },
            "project_id": { "type": "string" },
            "limit": { "type": "integer", "description": "1-30 (default 15)" }
        }
    })
}

fn tasks_create_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "title": { "type": "string" },
            "description": { "type": "string" },
            "priority": { "type": "string", "enum": ["high", "medium", "normal"] },
            "project_id": { "type": "string" }
        },
        "required": ["title"]
    })
}

fn approvals_list_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "status": { "type": "string", "enum": ["pending", "all"] },
            "limit": { "type": "integer", "description": "1-20 (default 10)" }
        }
    })
}

fn project_read_file_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "project_id": { "type": "string" },
            "path": { "type": "string", "description": "Relative path inside project" },
            "start_line": { "type": "integer" },
            "end_line": { "type": "integer" }
        },
        "required": ["project_id", "path"]
    })
}

fn project_search_files_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "project_id": { "type": "string" },
            "query": { "type": "string" },
            "path_prefix": { "type": "string" },
            "max_results": { "type": "integer", "description": "1-30 (default 15)" }
        },
        "required": ["project_id", "query"]
    })
}

fn git_status_diff_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "project_id": { "type": "string" },
            "mode": { "type": "string", "enum": ["status", "diff_stat", "diff"] }
        },
        "required": ["project_id"]
    })
}

fn brain_write_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "Relative .md path" },
            "content": { "type": "string", "description": "Markdown content (max 32KB)" },
            "mode": { "type": "string", "enum": ["create", "append", "overwrite"] },
            "scope": { "type": "string", "enum": ["personal", "agents", "projects"] }
        },
        "required": ["path", "content"]
    })
}

fn tasks_update_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "task_id": { "type": "string" },
            "status": { "type": "string", "enum": ["todo", "in_progress", "blocked", "in_review", "done", "cancelled"] },
            "priority": { "type": "string", "enum": ["high", "medium", "normal"] },
            "title": { "type": "string" },
            "description": { "type": "string" }
        },
        "required": ["task_id"]
    })
}

fn image_generate_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "prompt": { "type": "string", "description": "Required non-empty visual description. Include style and quality in this text." },
            "aspect_ratio": { "type": "string", "enum": ["1:1", "16:9", "4:3", "9:16"] },
            "format": { "type": "string", "enum": ["png", "webp"] }
        },
        "additionalProperties": false,
        "required": ["prompt"]
    })
}

fn image_edit_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "prompt": { "type": "string", "description": "Required non-empty visual description. Include style and quality in this text." },
            "target_artifact_id": { "type": "string" }
        },
        "additionalProperties": false,
        "required": ["prompt"]
    })
}

const BUILTIN_SPECS: &[BuiltinToolSpec] = &[
    BuiltinToolSpec {
        name: "time_now",
        label: "Current Time",
        category: "System",
        description: "Current local/UTC timestamp, weekday, timezone offset.",
        input_schema: empty_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "brain_search",
        label: "Brain Search",
        category: "Personal Brain",
        description: "Search Personal Brain Markdown notes. On zero matches for a personal fact or preference, inspect relevant notes from availableNotes with brain_read before answering.",
        input_schema: brain_search_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "brain_read",
        label: "Brain Read",
        category: "Personal Brain",
        description: "Read a Markdown note by relative path in brain/.",
        input_schema: brain_read_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "tasks_list",
        label: "List Tasks",
        category: "Tasks & Approvals",
        description: "List local NEXUS tasks filtered by status or project.",
        input_schema: tasks_list_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "tasks_create",
        label: "Create Task",
        category: "Tasks & Approvals",
        description: "Create a local NEXUS todo task (governed).",
        input_schema: tasks_create_schema,
        default_permission: ToolPermission::Ask,
        mutating: true,
    },
    BuiltinToolSpec {
        name: "approvals_list",
        label: "List Approvals",
        category: "Tasks & Approvals",
        description: "List redacted pending or recent approval requests.",
        input_schema: approvals_list_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "runtime_status",
        label: "Runtime Status",
        category: "System",
        description: "Local runtime health, Ollama, MCP, agent, approval counts.",
        input_schema: empty_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "budget_status",
        label: "Budget Status",
        category: "System",
        description: "Billing-cycle spend, caps, and Budget Guard level per provider.",
        input_schema: empty_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "projects_list",
        label: "List Projects",
        category: "Projects & Git",
        description: "List registered NEXUS projects with branch hints.",
        input_schema: empty_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "project_read_file",
        label: "Project Read File",
        category: "Projects & Git",
        description: "Read bounded text lines inside a registered project root.",
        input_schema: project_read_file_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "project_search_files",
        label: "Project Search Files",
        category: "Projects & Git",
        description: "Search filenames/text inside a registered project root.",
        input_schema: project_search_files_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "git_status_diff",
        label: "Git Status / Diff",
        category: "Projects & Git",
        description: "Read-only git status, diff_stat, or diff for a project.",
        input_schema: git_status_diff_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    // --- Phase 2A: Internal Write & Creative (appended to preserve prompt-cache prefix) ---
    BuiltinToolSpec {
        name: "brain_write",
        label: "Brain Write",
        category: "Personal Brain",
        description: "Create, append, or overwrite a Markdown note in brain/ (governed).",
        input_schema: brain_write_schema,
        default_permission: ToolPermission::Ask,
        mutating: true,
    },
    BuiltinToolSpec {
        name: "tasks_update",
        label: "Update Task",
        category: "Tasks & Approvals",
        description: "Update status, priority, title, or description of an existing task (governed).",
        input_schema: tasks_update_schema,
        default_permission: ToolPermission::Ask,
        mutating: true,
    },
    BuiltinToolSpec {
        name: "image_generate",
        label: "Generate Image",
        category: "Creative",
        description: "Generate one image. Send prompt, optionally aspect_ratio and format. Omit size, count, quality and style. Only report success after receiving an artifactId.",
        input_schema: image_generate_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "image_edit",
        label: "Edit Image",
        category: "Creative",
        description: "Edit an image from this chat thread via configured image model (governed).",
        input_schema: image_edit_schema,
        default_permission: ToolPermission::Ask,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "usage_summary",
        label: "Usage Summary",
        category: "System",
        description: "Read recorded token, image, and cost totals per provider for the current billing cycle.",
        input_schema: empty_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
    BuiltinToolSpec {
        name: "agents_list",
        label: "List Agents",
        category: "System",
        description: "Read installed agent IDs, display names, types, and enabled status.",
        input_schema: empty_schema,
        default_permission: ToolPermission::Allow,
        mutating: false,
    },
];

/// Returns Phase 1 and Phase 2A built-in specs in deterministic static order.
pub fn builtin_tool_specs() -> &'static [BuiltinToolSpec] {
    BUILTIN_SPECS
}

/// Finds a built-in tool spec by its bare tool name (e.g. `"brain_search"`).
pub fn find_builtin_tool(name: &str) -> Option<&'static BuiltinToolSpec> {
    BUILTIN_SPECS
        .iter()
        .chain(super::coding::SPECS)
        .find(|s| s.name == name)
}

/// Returns the LLM function name for a built-in tool (`builtin__<name>`).
pub fn builtin_fn_name(name: &str) -> String {
    format!("{BUILTIN_FN_PREFIX}{name}")
}

/// Resolves the effective permission for a built-in tool given user policy overrides.
pub fn effective_builtin_permission(
    spec: &BuiltinToolSpec,
    overrides: &BTreeMap<String, ToolPermission>,
) -> ToolPermission {
    let scoped_key = format!("{BUILTIN_SERVER_ID}:{}", spec.name);
    let scoped = overrides.get(&scoped_key);
    let bare = overrides.get(spec.name);
    if super::coding::is_coding_tool(spec.name)
        && scoped
            .into_iter()
            .chain(bare)
            .any(|policy| *policy != ToolPermission::Ask)
    {
        return ToolPermission::Deny;
    }
    scoped.or(bare).copied().unwrap_or(spec.default_permission)
}

/// Resolves the effective permission for a built-in tool given user policy overrides
/// and full config (inheriting `transferPrivateReferenceImages` for `image_edit`).
pub fn effective_builtin_permission_with_config(
    spec: &BuiltinToolSpec,
    config: &NexusConfig,
    overrides: &BTreeMap<String, ToolPermission>,
) -> ToolPermission {
    if spec.name == "image_edit" {
        let transfer_policy = config
            .governance
            .action_matrix
            .get("transferPrivateReferenceImages")
            .copied()
            .unwrap_or(ToolPermission::Ask);
        if transfer_policy == ToolPermission::Deny {
            return ToolPermission::Deny;
        }
        let scoped_key = format!("{BUILTIN_SERVER_ID}:{}", spec.name);
        return overrides
            .get(&scoped_key)
            .or_else(|| overrides.get(spec.name))
            .copied()
            .unwrap_or(transfer_policy);
    }
    effective_builtin_permission(spec, overrides)
}

fn truncate_chars(s: &str, max_chars: usize) -> (String, bool) {
    let mut chars = s.chars();
    let out: String = chars.by_ref().take(max_chars).collect();
    let truncated = chars.next().is_some();
    (out, truncated)
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> (&str, bool) {
    if s.len() <= max_bytes {
        return (s, false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (&s[..end], true)
}

fn parse_scope(raw: Option<&str>) -> Option<Vec<BrainScope>> {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("personal") => Some(vec![BrainScope::Personal]),
        Some("agents") => Some(vec![BrainScope::Agents]),
        Some("projects") => Some(vec![BrainScope::Projects]),
        _ => None,
    }
}

pub(super) fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn arg_usize(args: &Value, key: &str) -> Option<usize> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
}

/// Executes a Phase 1 or Phase 2A built-in tool strictly within NEXUS's governance and containment rules.
pub async fn execute_builtin_tool(
    ctx: &BuiltinToolContext<'_>,
    tool_name: &str,
    args: &Value,
) -> Result<BuiltinToolOutput, BuiltinToolError> {
    if super::coding::is_coding_tool(tool_name) {
        return Err(if ctx.temporary {
            super::coding::TEMPORARY_BLOCK
        } else {
            "Coding tools execute only through Approve once."
        }
        .into());
    }
    match tool_name {
        "time_now" => Ok(exec_time_now()),
        "brain_search" => exec_brain_search(ctx, args).await.map_err(Into::into),
        "brain_read" => exec_brain_read(ctx, args).map_err(Into::into),
        "tasks_list" => exec_tasks_list(ctx, args).map_err(Into::into),
        "tasks_create" => exec_tasks_create(ctx, args).map_err(Into::into),
        "approvals_list" => exec_approvals_list(ctx, args).map_err(Into::into),
        "runtime_status" => exec_runtime_status(ctx).await.map_err(Into::into),
        "budget_status" => exec_budget_status(ctx).map_err(Into::into),
        "usage_summary" => exec_usage_summary(ctx).map_err(Into::into),
        "agents_list" => exec_agents_list(ctx).map_err(Into::into),
        "projects_list" => exec_projects_list(ctx).map_err(Into::into),
        "project_read_file" => exec_project_read_file(ctx, args).map_err(Into::into),
        "project_search_files" => exec_project_search_files(ctx, args).map_err(Into::into),
        "git_status_diff" => exec_git_status_diff(ctx, args).await.map_err(Into::into),
        "brain_write" => exec_brain_write(ctx, args).await.map_err(Into::into),
        "tasks_update" => exec_tasks_update(ctx, args).map_err(Into::into),
        "image_generate" => super::creative::exec_image_generate(ctx, args).await,
        "image_edit" => super::creative::exec_image_edit(ctx, args).await,
        other => Err(BuiltinToolError::Message(format!(
            "unknown built-in tool `{other}`"
        ))),
    }
}

fn exec_time_now() -> BuiltinToolOutput {
    let local = Local::now();
    let utc = Utc::now();
    let payload = json!({
        "local": local.to_rfc3339(),
        "utc": utc.to_rfc3339(),
        "weekday": local.format("%A").to_string(),
        "timezoneOffset": local.format("%:z").to_string(),
        "unix": utc.timestamp(),
    });
    BuiltinToolOutput {
        payload,
        summary: local.format("%Y-%m-%d %H:%M %:z").to_string(),
        ..Default::default()
    }
}

async fn exec_brain_search(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    let query = arg_str(args, "query").ok_or("missing required argument `query`")?;
    let scopes = parse_scope(arg_str(args, "scope"));
    let top_k = arg_usize(args, "top_k").unwrap_or(5).clamp(1, 8);

    // Ensure brain index is up to date before querying; strictly honor `local_only`.
    if brain_root_has_markdown(ctx.brain.root()) {
        let watcher_running = ctx.brain_index_events.is_some_and(|(_, running)| running);
        if let Ok(report) = sync_brain_index_with_privacy(
            ctx.brain,
            ctx.db,
            ctx.router,
            &ctx.config.config,
            watcher_running,
            ctx.local_only,
        )
        .await
            && (report.files_updated > 0 || report.files_removed > 0 || report.vector_rebuilt)
            && let Some((events, _)) = ctx.brain_index_events
        {
            events.emit(crate::scheduler::RuntimeEvent::BrainIndexUpdated(&report));
        }
    }

    let hits = search_brain_with_contents(
        ctx.db,
        ctx.router,
        &ctx.config.config,
        query,
        scopes.as_deref(),
        Some(top_k),
        ctx.local_only,
    )
    .await
    .map_err(|e| format!("brain search failed: {}", redact(&e.to_string())))?;

    let mut source_set = BTreeSet::new();
    let mut brain_citations = Vec::with_capacity(hits.len());
    let mut items = Vec::with_capacity(hits.len());
    for item in hits {
        source_set.insert(item.hit.file_path.clone());
        let (snippet, _) = truncate_chars(item.content.trim(), 600);
        items.push(json!({
            "path": redact(&item.hit.file_path),
            "heading": redact(&item.hit.heading),
            "matchMode": match item.hit.match_mode {
                crate::domain::brain::BrainMatchMode::Hybrid => "hybrid",
                crate::domain::brain::BrainMatchMode::Vector => "vector",
                crate::domain::brain::BrainMatchMode::Keyword => "keyword",
            },
            "score": (item.hit.score * 1000.0).round() / 1000.0,
            "snippet": snippet,
        }));
        brain_citations.push(item.hit);
    }

    let count = items.len();
    let wrapped_matches = wrap_untrusted_context(
        "brain_search",
        &serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".into()),
    );
    let mut payload = json!({
        "query": sanitize_brain_text(query),
        "count": count,
        "localOnly": ctx.local_only,
        "matches": wrapped_matches,
    });
    if count == 0
        && let Ok(mut docs) = ctx.brain.list()
    {
        docs.sort_by_key(|doc| doc.scope != BrainScope::Personal);
        let notes: Vec<_> = docs
            .into_iter()
            .filter(|doc| {
                scopes
                    .as_ref()
                    .is_none_or(|scopes| scopes.contains(&doc.scope))
            })
            .take(20)
            .map(|doc| {
                json!({
                    "path": sanitize_brain_text(&doc.path),
                    "title": sanitize_brain_text(&doc.title),
                })
            })
            .collect();
        if !notes.is_empty() {
            payload["availableNotes"] = json!(wrap_untrusted_context(
                "brain_search",
                &json!(notes).to_string()
            ));
        }
    }
    Ok(BuiltinToolOutput {
        payload,
        source_count: Some(source_set.len()),
        summary: format!(
            "Matched {count} chunk(s) across {} file(s)",
            source_set.len()
        ),
        brain_sources: source_set.into_iter().collect(),
        brain_citations,
        ..Default::default()
    })
}

fn exec_brain_read(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    let rel = arg_str(args, "path").ok_or("missing required argument `path`")?;
    let raw = ctx
        .brain
        .read(rel)
        .map_err(|e| redact(&e.to_string()).into_owned())?;
    let redacted = sanitize_brain_text(&raw);
    let path = sanitize_brain_text(rel);
    let (bounded, truncated) = truncate_chars(&redacted, MAX_BRAIN_READ_CHARS);
    Ok(BuiltinToolOutput {
        payload: json!({
            "path": path,
            "truncated": truncated,
            "content": wrap_untrusted_context("brain_read", &bounded),
        }),
        source_count: Some(1),
        summary: if truncated {
            format!("Read {path} (truncated)")
        } else {
            format!("Read {path}")
        },
        brain_sources: vec![path],
        brain_citations: Vec::new(),
        ..Default::default()
    })
}

fn exec_tasks_list(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    let status = arg_str(args, "status");
    let project_id = arg_str(args, "project_id");
    let limit = arg_usize(args, "limit").unwrap_or(15).clamp(1, 30);

    let tasks = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        db.list_tasks_filtered(project_id, None, status)
            .map_err(|e| redact(&e.to_string()).into_owned())?
    };
    let total = tasks.len();
    let summaries: Vec<Value> = tasks
        .into_iter()
        .take(limit)
        .map(|t| {
            json!({
                "id": t.id,
                "title": redact(&t.title),
                "status": t.status.as_str(),
                "priority": t.priority.as_str(),
                "projectId": t.project_id,
                "dueDate": t.due_date,
                "scheduledAt": t.scheduled_at,
                "assignedAgentId": t.assigned_agent_id,
            })
        })
        .collect();
    let wrapped = wrap_untrusted_context(
        "tasks_list",
        &serde_json::to_string_pretty(&summaries).unwrap_or_else(|_| "[]".into()),
    );
    Ok(BuiltinToolOutput {
        payload: json!({
            "total": total,
            "returned": summaries.len(),
            "tasks": wrapped,
        }),
        source_count: Some(summaries.len()),
        summary: format!("Returned {} of {total} task(s)", summaries.len()),
        ..Default::default()
    })
}

fn exec_tasks_create(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    if ctx.temporary {
        return Err("tasks_create is disabled while Temporary Chat is active".into());
    }
    let title = arg_str(args, "title").ok_or("missing required argument `title`")?;
    let description = arg_str(args, "description").unwrap_or(title);
    let priority = arg_str(args, "priority")
        .map(TaskPriority::parse)
        .unwrap_or(TaskPriority::Normal);
    let project_id = arg_str(args, "project_id").map(str::to_string);

    let now = now_unix();
    let id = format!("task-{:012x}", rand::random::<u64>() & 0xffff_ffff_ffff);
    let clean_title: String = redact(title).chars().take(200).collect();
    let clean_desc: String = redact(description).chars().take(2_000).collect();

    let created = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref pid) = project_id {
            let exists = db
                .get_project(pid)
                .map_err(|e| redact(&e.to_string()).into_owned())?
                .is_some();
            if !exists {
                return Err(format!("project `{pid}` is not registered in NEXUS"));
            }
        }
        let record = TaskRecord {
            id,
            title: clean_title,
            project_id,
            goal_prompt: clean_desc,
            assigned_agent_id: None,
            participating_agents: Vec::new(),
            status: TaskStatus::Todo,
            priority,
            scheduled_at: None,
            started_at: None,
            completed_at: None,
            output_artifact_path: None,
            approval_id: None,
            summary: None,
            created_at: now,
            updated_at: now,
            sprint_id: None,
            due_date: None,
            assignee_type: AssigneeType::Owner,
            assignee_id: None,
            acceptance_status: AcceptanceStatus::Pending,
            position: 0,
        };
        db.upsert_task(&record)
            .map_err(|e| redact(&e.to_string()).into_owned())?
    };

    Ok(BuiltinToolOutput {
        payload: json!({
            "id": created.id,
            "title": redact(&created.title),
            "status": created.status.as_str(),
            "priority": created.priority.as_str(),
            "projectId": created.project_id,
            "createdAt": created.created_at,
        }),
        summary: format!("Created task {}", created.id),
        created_task: Some(created),
        ..Default::default()
    })
}

fn exec_approvals_list(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    let filter = arg_str(args, "status").unwrap_or("pending");
    let limit = arg_usize(args, "limit").unwrap_or(10).clamp(1, 20);
    let normalized = if filter.eq_ignore_ascii_case("all") {
        None
    } else {
        Some("pending")
    };
    let rows = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        list_approvals(&db, normalized).map_err(|e| redact(&e.to_string()).into_owned())?
    };
    let total = rows.len();
    let summaries: Vec<Value> = rows
        .into_iter()
        .take(limit)
        .map(|a| {
            json!({
                "id": a.id,
                "actionLabel": redact(&a.action_label),
                "serverId": redact(&a.server_id),
                "toolName": redact(&a.tool_name),
                "riskLevel": a.risk_level.as_str(),
                "status": a.status.as_str(),
                "destination": redact(&a.destination),
                "createdAt": a.created_at,
            })
        })
        .collect();
    let wrapped = wrap_untrusted_context(
        "approvals_list",
        &serde_json::to_string_pretty(&summaries).unwrap_or_else(|_| "[]".into()),
    );
    Ok(BuiltinToolOutput {
        payload: json!({
            "filter": normalized.unwrap_or("all"),
            "total": total,
            "returned": summaries.len(),
            "approvals": wrapped,
        }),
        source_count: Some(summaries.len()),
        summary: format!("Returned {} of {total} approval(s)", summaries.len()),
        ..Default::default()
    })
}

async fn exec_runtime_status(ctx: &BuiltinToolContext<'_>) -> Result<BuiltinToolOutput, String> {
    let ollama_enabled = ctx
        .config
        .config
        .providers
        .get("ollama")
        .map(|p| p.is_enabled())
        .unwrap_or(true);
    let (ollama_available, ollama_models_count) = if ollama_enabled {
        match tokio::time::timeout(OLLAMA_PROBE_TIMEOUT, list_ollama_models(ctx.config)).await {
            Ok(res) => (res.available, res.models.len()),
            Err(_) => (false, 0),
        }
    } else {
        (false, 0)
    };

    let servers = ctx.mcp.list_servers();
    let mut mcp_live = 0;
    let mut mcp_unauthenticated = 0;
    let mut mcp_mock = 0;
    let mut mcp_stdio = 0;
    let mut mcp_disabled = 0;
    for server in &servers {
        if !server.enabled {
            mcp_disabled += 1;
            continue;
        }
        match server.mode {
            McpServerMode::LiveNative if server.status == "connected" => mcp_live += 1,
            McpServerMode::LiveNative => mcp_unauthenticated += 1,
            McpServerMode::Mock => mcp_mock += 1,
            McpServerMode::Stdio => mcp_stdio += 1,
        }
    }

    let safe_path =
        |path: &std::path::Path| sanitize_brain_text(&path.to_string_lossy()).replace('\\', "/");
    let backups_dir =
        crate::storage::backup::resolve_backups_dir(ctx.paths, &ctx.config.config.backup);
    let worktrees_dir = ctx.paths.worktrees_dir(&ctx.config.config.orchestrator);

    let agent_count = AgentRegistry::load_dir(&ctx.paths.agents_dir())
        .map(|(reg, _)| reg.list().count())
        .unwrap_or(0);

    let pending_approvals = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        pending_approval_count(&db).unwrap_or(0)
    };

    Ok(BuiltinToolOutput {
        payload: json!({
            "mode": "local_rust",
            "localOnlyRequests": ctx.local_only,
            "ollama": {
                "enabled": ollama_enabled,
                "reachable": ollama_available,
                "modelsCount": ollama_models_count,
            },
            "mcpServers": {
                "configured_total": servers.len(),
                "enabled_count": servers.len() - mcp_disabled,
                "live_native_connected": mcp_live,
                "live_native_unauthenticated": mcp_unauthenticated,
                "stdio_count": mcp_stdio,
                "mock_count": mcp_mock,
                "disabled_count": mcp_disabled,
                "mock_note": (mcp_mock > 0).then_some(
                    "Mock connectors return synthetic offline data and are not connected to live accounts."
                ),
            },
            "storage_layout": {
                "config_root": safe_path(ctx.paths.root()),
                "config_file": safe_path(&ctx.paths.config_file()),
                "database": safe_path(&ctx.paths.database_file()),
                "database_contents": "chat_threads, chat_messages, api_usage, approvals, tasks, audit_log, and derived indexes",
                "agents_dir": safe_path(&ctx.paths.agents_dir()),
                "brain_dir": safe_path(&ctx.paths.brain_dir()),
                "artifacts_dir": safe_path(&ctx.paths.artifacts_dir()),
                "logs_dir": safe_path(&ctx.paths.logs_dir()),
                "backups_dir": safe_path(&backups_dir),
                "worktrees_dir": safe_path(&worktrees_dir),
                "credential_store": safe_path(&ctx.paths.auth_file()),
                "credential_store_access": "Credentials are masked in settings and unreadable by chat tools.",
            },
            "is_temporary_chat": ctx.temporary,
            "chat_history": if ctx.temporary {
                "Temporary Chat is held in memory only. This chat history is not written to the database."
            } else {
                "This chat history persists in chat_threads and chat_messages in the database."
            },
            "installedAgents": agent_count,
            "pendingApprovals": pending_approvals,
        }),
        summary: format!(
            "Ollama: {}, MCP: {mcp_live} live / {mcp_mock} mock / {mcp_stdio} stdio ({mcp_unauthenticated} unauthenticated, {mcp_disabled} disabled), Agents: {agent_count}, Approvals: {pending_approvals}",
            if ollama_available { "ok" } else { "offline" }
        ),
        ..Default::default()
    })
}

fn exec_usage_summary(ctx: &BuiltinToolContext<'_>) -> Result<BuiltinToolOutput, String> {
    let now = now_unix();
    let (start, cycle) = crate::storage::usage_repo::billing_cycle_start_unix(
        now,
        ctx.config.config.budget.billing_cycle_day,
    );
    let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
    let totals = db
        .usage_totals(start, now)
        .map_err(|error| redact(&error.to_string()).into_owned())?;
    Ok(BuiltinToolOutput {
        payload: json!({"cycle": cycle, "cycleStart": start, "providers": totals}),
        summary: format!("Usage for {cycle} across {} providers", totals.len()),
        ..Default::default()
    })
}

fn exec_agents_list(ctx: &BuiltinToolContext<'_>) -> Result<BuiltinToolOutput, String> {
    let (registry, _) = AgentRegistry::load_dir(&ctx.paths.agents_dir())
        .map_err(|error| redact(&error.to_string()).into_owned())?;
    let mut agents: Vec<_> = registry.list().collect();
    agents.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    let total = agents.len();
    let entries: Vec<_> = agents
        .into_iter()
        .take(100)
        .map(|agent| {
            json!({
                "id": redact(&agent.name),
                "displayName": agent.meta.display_name.as_deref().map(redact),
                "archetype": agent.archetype(),
                "enabled": agent.is_enabled(),
            })
        })
        .collect();
    Ok(BuiltinToolOutput {
        payload: json!({"agents": entries, "total": total}),
        summary: format!("Returned {} of {total} installed agents", entries.len()),
        ..Default::default()
    })
}

fn exec_budget_status(ctx: &BuiltinToolContext<'_>) -> Result<BuiltinToolOutput, String> {
    let budget_cfg = &ctx.config.config.budget;
    let mut providers = BTreeSet::from([
        "openai".to_string(),
        "gemini".to_string(),
        "anthropic".to_string(),
        "ollama".to_string(),
    ]);
    for p in budget_cfg.monthly_usd.keys() {
        providers.insert(p.clone());
    }

    let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
    let mut entries = Vec::with_capacity(providers.len());
    for provider in providers {
        let status = db
            .budget_status(&provider, budget_cfg)
            .map_err(|e| redact(&e.to_string()).into_owned())?;
        let cap_value = status
            .cap_usd
            .map(|c| json!(c))
            .unwrap_or_else(|| json!("unlimited"));
        let level_str = match status.level {
            crate::domain::usage::BudgetLevel::Normal => "normal",
            crate::domain::usage::BudgetLevel::Downgrade => "downgrade",
            crate::domain::usage::BudgetLevel::Pause => "pause",
            crate::domain::usage::BudgetLevel::Exhausted => "exhausted",
        };
        entries.push(json!({
            "provider": status.provider,
            "cycle": status.month,
            "spentUsd": (status.spent_usd * 10_000.0).round() / 10_000.0,
            "monthlyBudgetUsd": cap_value,
            "percent": status.cap_usd.map(|_| (status.fraction * 1000.0).round() / 10.0),
            "level": level_str,
        }));
    }

    Ok(BuiltinToolOutput {
        payload: json!({
            "budgetGuardEnabled": budget_cfg.enabled,
            "billingCycleDay": budget_cfg.billing_cycle_day,
            "downgradeAtPercent": budget_cfg.downgrade_at_percent,
            "pauseBackgroundAtPercent": budget_cfg.pause_background_at_percent,
            "providers": entries,
        }),
        summary: format!("Checked {} provider budgets", entries.len()),
        ..Default::default()
    })
}

pub(crate) fn resolve_scoped_project_id(
    args: &Value,
    scoped: Option<&crate::domain::project::Project>,
) -> Result<String, String> {
    let requested = arg_str(args, "project_id");
    match (scoped, requested) {
        (Some(project), None) => Ok(project.id.clone()),
        (Some(project), Some(req)) if req == project.id => Ok(project.id.clone()),
        (Some(project), Some(_)) => Err(format!(
            "This chat is scoped to project '{}' only",
            redact(&project.name)
        )),
        (None, Some(req)) => Ok(req.to_string()),
        (None, None) => Err("missing required argument `project_id`".into()),
    }
}

fn exec_projects_list(ctx: &BuiltinToolContext<'_>) -> Result<BuiltinToolOutput, String> {
    let projects = if let Some(ref project) = ctx.scoped_project {
        vec![project.clone()]
    } else {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        db.list_projects()
            .map_err(|e| redact(&e.to_string()).into_owned())?
    };
    let entries: Vec<Value> = projects
        .into_iter()
        .map(|p| {
            json!({
                "id": p.id,
                "name": redact(&p.name),
                "path": redact(&collapse_home_path(&p.root_path)),
                "gitConnected": p.git_connected,
                "gitBranch": p.git_branch.as_deref().map(|b| redact(b).into_owned()),
                "defaultAccess": p.default_access.as_str(),
                "permissionMode": p.permission_mode.as_str(),
            })
        })
        .collect();
    let count = entries.len();
    Ok(BuiltinToolOutput {
        payload: json!({
            "count": count,
            "projects": entries,
        }),
        source_count: Some(count),
        summary: format!("Listed {count} project(s)"),
        ..Default::default()
    })
}

fn exec_project_read_file(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    let project_id = resolve_scoped_project_id(args, ctx.scoped_project.as_ref())?;
    let rel = arg_str(args, "path").ok_or("missing required argument `path`")?;
    let start_line = arg_usize(args, "start_line");
    let end_line = arg_usize(args, "end_line");

    let (_, canonical_root) = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        resolve_project_root(&db, &project_id)?
    };
    let payload =
        read_project_file_bounded(&canonical_root, &project_id, rel, start_line, end_line)?;
    let truncated = payload["truncated"].as_bool().unwrap_or(false);
    let rel = redact(rel);
    Ok(BuiltinToolOutput {
        payload,
        source_count: Some(1),
        summary: if truncated {
            format!("Read {rel} (truncated)")
        } else {
            format!("Read {rel}")
        },
        ..Default::default()
    })
}

fn exec_project_search_files(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    let project_id = resolve_scoped_project_id(args, ctx.scoped_project.as_ref())?;
    let query = arg_str(args, "query").ok_or("missing required argument `query`")?;
    let path_prefix = arg_str(args, "path_prefix");
    let max_results = arg_usize(args, "max_results").unwrap_or(15);

    let (_, canonical_root) = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        resolve_project_root(&db, &project_id)?
    };
    let payload = search_project_files(
        &canonical_root,
        &project_id,
        query,
        path_prefix,
        max_results,
    )?;
    let count = payload["matchCount"].as_u64().unwrap_or(0) as usize;
    Ok(BuiltinToolOutput {
        payload,
        source_count: Some(count),
        summary: format!("Matched {count} file/line hit(s)"),
        ..Default::default()
    })
}

async fn exec_git_status_diff(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    let project_id = resolve_scoped_project_id(args, ctx.scoped_project.as_ref())?;
    let mode = arg_str(args, "mode").unwrap_or("status");

    let (_, canonical_root) = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        resolve_project_root(&db, &project_id)?
    };

    let stdout = tokio::time::timeout(GIT_TIMEOUT, async {
        match mode {
            "status" => {
                run_project_git(
                    &canonical_root,
                    &["status", "--short", "--branch", "--", "."],
                )
                .await
            }
            "diff" | "diff_stat" => safe_project_diff(&canonical_root, mode).await,
            _ => Err("invalid git mode (expected status, diff_stat, or diff)".into()),
        }
    })
    .await
    .map_err(|_| "git command timed out after 5s".to_string())??;
    let stdout = String::from_utf8_lossy(&stdout);
    let redacted = redact(&stdout);
    let (bounded, truncated) = truncate_utf8_bytes(redacted.as_ref(), MAX_GIT_OUTPUT_BYTES);
    Ok(BuiltinToolOutput {
        payload: json!({
            "projectId": project_id,
            "mode": mode,
            "truncated": truncated,
            "output": wrap_untrusted_context("git_status_diff", bounded),
        }),
        summary: if truncated {
            format!("git {mode} (truncated)")
        } else {
            format!("git {mode}")
        },
        ..Default::default()
    })
}

async fn run_project_git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut cmd = Command::new("git");
    cmd.env_clear()
        .env("LC_ALL", "C")
        .env("TERM", "dumb")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", null);
    if let Some(path_env) = std::env::var_os("PATH") {
        cmd.env("PATH", path_env);
    }
    #[cfg(windows)]
    if let Some(sys_root) = std::env::var_os("SystemRoot") {
        cmd.env("SystemRoot", sys_root);
    }
    let output = cmd
        .args(["--literal-pathspecs", "-c", "core.fsmonitor=false"])
        .args(args)
        .current_dir(root)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| format!("failed to run git: {}", redact(&e.to_string())))?;
    if !output.status.success() {
        // Git diagnostics can include the contents or path of a rejected file.
        return Err(format!("git command failed ({})", output.status));
    }
    Ok(output.stdout)
}

async fn safe_project_diff(root: &Path, mode: &str) -> Result<Vec<u8>, String> {
    let options = [
        "diff",
        "--relative",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--ignore-submodules=all",
    ];
    let mut list_args = options.to_vec();
    list_args.extend(["--raw", "-z", "--"]);
    let list = run_project_git(root, &list_args).await?;
    let list = list.strip_suffix(&[0]).unwrap_or(&list);
    let mut fields = list
        .split(|&byte| byte == 0)
        .filter(|field| !field.is_empty());
    let mut diff_args = options.to_vec();
    diff_args.push(if mode == "diff_stat" {
        "--stat"
    } else {
        "--patch"
    });
    diff_args.extend(["--diff-filter=AMD", "--"]);
    let base_arg_count = diff_args.len();
    let mut suppressed = false;

    // Enumerate metadata only. Git receives a literal allowlist after both
    // old/new modes and the live path pass the regular-file policy.
    while let Some(header) = fields.next() {
        let Some(name) = fields.next() else {
            return Err("git returned malformed diff metadata".into());
        };
        let modes_ok = std::str::from_utf8(header).is_ok_and(|header| {
            let mut fields = header.trim_start_matches(':').split_ascii_whitespace();
            matches!(fields.next(), Some("000000" | "100644" | "100755"))
                && matches!(fields.next(), Some("000000" | "100644" | "100755"))
        });
        if modes_ok
            && let Ok(name) = std::str::from_utf8(name)
            && let Ok(rel) = validate_relative_path(name)
            && name == name.trim()
            && check_project_path(root, &rel).is_ok_and(|meta| meta.is_none_or(|m| m.is_file()))
        {
            diff_args.push(name);
        } else {
            suppressed = true;
        }
    }

    let mut output = Vec::new();
    if suppressed {
        output.extend_from_slice(b"[diff suppressed: sensitive file]\n");
    }
    if diff_args.len() > base_arg_count {
        output.extend(run_project_git(root, &diff_args).await?);
    }
    Ok(output)
}

fn parse_brain_write_scope(raw: Option<&str>) -> Result<Option<BrainScope>, String> {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None => Ok(None),
        Some("personal") => Ok(Some(BrainScope::Personal)),
        Some("agents") => Ok(Some(BrainScope::Agents)),
        Some("projects") => Ok(Some(BrainScope::Projects)),
        Some(other) => Err(format!(
            "invalid scope `{other}` (expected personal, agents, or projects)"
        )),
    }
}

fn has_known_brain_scope_prefix(rel: &str) -> bool {
    rel.starts_with("personal/") || rel.starts_with("agents/") || rel.starts_with("projects/")
}

async fn exec_brain_write(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    if ctx.temporary {
        return Err(
            "brain_write is disabled during Temporary Chat. Disable Temporary Chat to save changes to your Personal Brain."
                .into(),
        );
    }
    let raw_path = arg_str(args, "path").ok_or("missing required argument `path`")?;
    if raw_path.contains('\0') || raw_path.contains(['\\', ':']) || raw_path.starts_with('/') {
        return Err("invalid brain path: must be a relative `.md` path inside brain/".into());
    }
    let raw_content = args
        .get("content")
        .and_then(Value::as_str)
        .ok_or("missing required argument `content`")?;
    if raw_content.trim().is_empty() {
        return Err("content cannot be empty".into());
    }
    if raw_content.len() > MAX_BRAIN_WRITE_BYTES {
        return Err(format!(
            "content exceeds maximum size of {} bytes",
            MAX_BRAIN_WRITE_BYTES
        ));
    }

    let mode = arg_str(args, "mode")
        .unwrap_or("create")
        .to_ascii_lowercase();
    if !matches!(mode.as_str(), "create" | "append" | "overwrite") {
        return Err(format!(
            "invalid mode `{mode}` (expected create, append, or overwrite)"
        ));
    }

    let explicit_scope = parse_brain_write_scope(arg_str(args, "scope"))?;
    let rel_path = if let Some(scope) = explicit_scope {
        Brain::scoped_path(scope, raw_path)
    } else if has_known_brain_scope_prefix(raw_path) {
        raw_path.to_string()
    } else {
        Brain::scoped_path(BrainScope::Personal, raw_path)
    };

    if is_secret_or_blocked_path(Path::new(raw_path))
        || is_secret_or_blocked_path(Path::new(&rel_path))
    {
        return Err("access denied: brain path matches secret-file denylist".into());
    }

    // Validate containment, .md extension, and symlink safety via Brain::resolve + safe_fs.
    let _ = ctx
        .brain
        .resolve(&rel_path)
        .map_err(|e| redact(&e.to_string()).into_owned())?;

    let secrets_redacted = redact(raw_content) != raw_content;
    let clean_content = sanitize_brain_text(raw_content);

    match mode.as_str() {
        "create" => {
            if ctx.brain.exists(&rel_path) {
                return Err(format!(
                    "brain note `{rel_path}` already exists; use mode `append` or `overwrite`."
                ));
            }
            ctx.brain
                .write(&rel_path, &clean_content)
                .map_err(|e| redact(&e.to_string()).into_owned())?;
        }
        "append" => {
            ctx.brain
                .append(&rel_path, &clean_content)
                .map_err(|e| redact(&e.to_string()).into_owned())?;
        }
        "overwrite" => {
            ctx.brain
                .write(&rel_path, &clean_content)
                .map_err(|e| redact(&e.to_string()).into_owned())?;
        }
        _ => return Err("invalid write mode".into()),
    }

    let watcher_running = ctx.brain_index_events.is_some_and(|(_, running)| running);
    let report = sync_brain_index_with_privacy(
        ctx.brain,
        ctx.db,
        ctx.router,
        &ctx.config.config,
        watcher_running,
        ctx.local_only,
    )
    .await
    .map_err(|error| {
        format!(
            "Saved {rel_path}, but indexing failed: {}",
            redact(&error.to_string())
        )
    })?;
    if let Some((events, _)) = ctx.brain_index_events {
        events.emit(crate::scheduler::RuntimeEvent::BrainIndexUpdated(&report));
    }

    let heading = clean_content
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| {
            Path::new(&rel_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("note")
                .to_string()
        });
    let (snippet, _) = truncate_chars(clean_content.trim(), 240);
    let scope = BrainScope::from_path(&rel_path);
    let citation = BrainCitation {
        file_path: rel_path.clone(),
        heading,
        scope,
        snippet,
        match_mode: BrainMatchMode::Keyword,
        score: 1.0,
    };

    let vector_indexed = report.status.indexed_chunks > 0
        && report.status.vector_chunks >= report.status.indexed_chunks;
    let mut payload = json!({
        "path": rel_path,
        "mode": mode,
        "scope": scope.dir_name(),
        "bytesWritten": clean_content.len(),
        "secretsRedacted": secrets_redacted,
        "indexed": true,
        "vectorIndexed": vector_indexed,
        "vectorChunks": report.status.vector_chunks,
        "indexedChunks": report.status.indexed_chunks,
        "activeSource": report.status.active_source,
    });
    if let Some(ref reason) = report.status.fallback_reason {
        payload["embeddingWarning"] = json!(reason);
    }
    Ok(BuiltinToolOutput {
        payload,
        source_count: Some(1),
        summary: format!(
            "{} {rel_path}{}",
            match mode.as_str() {
                "append" => "Appended to",
                "overwrite" => "Overwrote",
                _ => "Created",
            },
            if secrets_redacted {
                " (secrets redacted)"
            } else {
                ""
            }
        ),
        brain_sources: vec![rel_path],
        brain_citations: vec![citation],
        ..Default::default()
    })
}

fn parse_strict_task_status(raw: &str) -> Result<TaskStatus, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "todo" => Ok(TaskStatus::Todo),
        "in_progress" => Ok(TaskStatus::InProgress),
        "blocked" => Ok(TaskStatus::Blocked),
        "in_review" => Ok(TaskStatus::InReview),
        "done" => Ok(TaskStatus::Done),
        "cancelled" => Ok(TaskStatus::Cancelled),
        other => Err(format!(
            "invalid task status `{other}` (expected todo, in_progress, blocked, in_review, done, or cancelled)"
        )),
    }
}

fn parse_strict_task_priority(raw: &str) -> Result<TaskPriority, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "high" => Ok(TaskPriority::High),
        "medium" => Ok(TaskPriority::Medium),
        "normal" => Ok(TaskPriority::Normal),
        other => Err(format!(
            "invalid priority `{other}` (expected high, medium, or normal)"
        )),
    }
}

fn exec_tasks_update(
    ctx: &BuiltinToolContext<'_>,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    if ctx.temporary {
        return Err(
            "tasks_update is disabled during Temporary Chat. Disable Temporary Chat to save task updates."
                .into(),
        );
    }
    let task_id = arg_str(args, "task_id").ok_or("missing required argument `task_id`")?;
    let status = arg_str(args, "status")
        .map(parse_strict_task_status)
        .transpose()?;
    let priority = arg_str(args, "priority")
        .map(parse_strict_task_priority)
        .transpose()?;
    let title = arg_str(args, "title");
    let description = arg_str(args, "description");

    if status.is_none() && priority.is_none() && title.is_none() && description.is_none() {
        return Err(
            "at least one field (`status`, `priority`, `title`, or `description`) must be provided"
                .into(),
        );
    }

    let updated = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        let mut task = db
            .get_task(task_id)
            .map_err(|e| redact(&e.to_string()).into_owned())?
            .ok_or_else(|| format!("task `{task_id}` not found"))?;
        if let Some(next_status) = status {
            task.status = next_status;
            if matches!(next_status, TaskStatus::Done | TaskStatus::Cancelled) {
                task.completed_at = Some(now_unix());
            } else {
                task.completed_at = None;
            }
        }
        if let Some(next_priority) = priority {
            task.priority = next_priority;
        }
        if let Some(next_title) = title {
            let clean: String = sanitize_brain_text(next_title).chars().take(200).collect();
            task.title = clean;
        }
        if let Some(next_desc) = description {
            let clean: String = sanitize_brain_text(next_desc).chars().take(2_000).collect();
            task.goal_prompt = clean;
        }
        task.updated_at = now_unix();
        db.upsert_task(&task)
            .map_err(|e| redact(&e.to_string()).into_owned())?
    };

    Ok(BuiltinToolOutput {
        payload: json!({
            "id": updated.id,
            "title": redact(&updated.title),
            "status": updated.status.as_str(),
            "priority": updated.priority.as_str(),
            "projectId": updated.project_id,
            "updatedAt": updated.updated_at,
        }),
        summary: format!(
            "Updated task {} ({}, {})",
            updated.id,
            updated.status.as_str(),
            updated.priority.as_str()
        ),
        created_task: Some(updated),
        ..Default::default()
    })
}
