//! Phase 1 safe built-in core tools for General Chat and Native Agents.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::process::Command;

use crate::config::{Config, NexusPaths, ToolPermission};
use crate::domain::brain::{BrainCitation, BrainScope};
use crate::domain::prompt_boundary::wrap_untrusted_context;
use crate::domain::task::{AcceptanceStatus, AssigneeType, TaskPriority, TaskRecord, TaskStatus};
use crate::mcp::McpManager;
use crate::providers::ollama::list_ollama_models;
use crate::providers::router::Router;
use crate::redact::redact;
use crate::storage::agent_store::AgentRegistry;
use crate::storage::approval_repo::{list_approvals, pending_approval_count};
use crate::storage::brain_index::{
    brain_root_has_markdown, has_brain_index_entries, search_brain_with_contents,
    sync_brain_index_with_privacy,
};
use crate::storage::brain_store::Brain;
use crate::storage::sqlite::{Database, now_unix};

use super::project_fs::{read_project_file_bounded, resolve_project_root, search_project_files};

pub const BUILTIN_SERVER_ID: &str = "builtin";
pub const BUILTIN_FN_PREFIX: &str = "builtin__";
pub const MAX_BRAIN_READ_CHARS: usize = 12_000;
pub const MAX_GIT_OUTPUT_BYTES: usize = 16 * 1024;
const GIT_TIMEOUT: Duration = Duration::from_secs(5);
const OLLAMA_PROBE_TIMEOUT: Duration = Duration::from_millis(1500);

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
    pub router: &'a Arc<Router>,
    pub mcp: &'a Arc<McpManager>,
    pub paths: &'a NexusPaths,
    pub config: &'a Config,
    pub local_only: bool,
    pub temporary: bool,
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
            "query": { "type": "string", "description": "Search query" },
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
        description: "Search Personal Brain Markdown notes (hybrid/FTS5).",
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
];

/// Returns all Phase 1 built-in tool specs in deterministic static order.
pub fn builtin_tool_specs() -> &'static [BuiltinToolSpec] {
    BUILTIN_SPECS
}

/// Finds a built-in tool spec by its bare tool name (e.g. `"brain_search"`).
pub fn find_builtin_tool(name: &str) -> Option<&'static BuiltinToolSpec> {
    BUILTIN_SPECS.iter().find(|s| s.name == name)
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
    overrides
        .get(&scoped_key)
        .or_else(|| overrides.get(spec.name))
        .copied()
        .unwrap_or(spec.default_permission)
}

/// Shortens the user's home directory prefix to `~` for safe display.
fn collapse_home_path(raw: &str) -> String {
    #[cfg(unix)]
    let home = std::env::var("HOME").ok();
    #[cfg(windows)]
    let home = std::env::var("USERPROFILE").ok();
    #[cfg(not(any(unix, windows)))]
    let home: Option<String> = None;

    if let Some(h) = home.filter(|h| !h.is_empty())
        && let Some(rest) = raw.strip_prefix(&h)
    {
        return if rest.is_empty() {
            "~".to_string()
        } else {
            format!("~{rest}")
        };
    }
    raw.to_string()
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

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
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

/// Executes a Phase 1 built-in tool strictly within NEXUS's governance and containment rules.
pub async fn execute_builtin_tool(
    ctx: &BuiltinToolContext<'_>,
    tool_name: &str,
    args: &Value,
) -> Result<BuiltinToolOutput, String> {
    match tool_name {
        "time_now" => Ok(exec_time_now()),
        "brain_search" => exec_brain_search(ctx, args).await,
        "brain_read" => exec_brain_read(ctx, args),
        "tasks_list" => exec_tasks_list(ctx, args),
        "tasks_create" => exec_tasks_create(ctx, args),
        "approvals_list" => exec_approvals_list(ctx, args),
        "runtime_status" => exec_runtime_status(ctx).await,
        "budget_status" => exec_budget_status(ctx),
        "projects_list" => exec_projects_list(ctx),
        "project_read_file" => exec_project_read_file(ctx, args),
        "project_search_files" => exec_project_search_files(ctx, args),
        "git_status_diff" => exec_git_status_diff(ctx, args).await,
        other => Err(format!("unknown built-in tool `{other}`")),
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

    // Ensure brain index exists before querying; strictly honor `local_only`.
    let needs_index = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        !has_brain_index_entries(&db).unwrap_or(false)
    };
    if needs_index && brain_root_has_markdown(ctx.brain.root()) {
        let _ = sync_brain_index_with_privacy(
            ctx.brain,
            ctx.db,
            ctx.router,
            &ctx.config.config,
            false,
            ctx.local_only,
        )
        .await;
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
        let (snippet_raw, _) = truncate_chars(item.content.trim(), 600);
        let snippet = redact(&snippet_raw).into_owned();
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
    Ok(BuiltinToolOutput {
        payload: json!({
            "query": redact(query),
            "count": count,
            "localOnly": ctx.local_only,
            "matches": wrapped_matches,
        }),
        source_count: Some(source_set.len()),
        summary: format!("Matched {count} chunk(s) across {} file(s)", source_set.len()),
        brain_sources: source_set.into_iter().collect(),
        brain_citations,
        created_task: None,
    })
}

fn exec_brain_read(ctx: &BuiltinToolContext<'_>, args: &Value) -> Result<BuiltinToolOutput, String> {
    let rel = arg_str(args, "path").ok_or("missing required argument `path`")?;
    let raw = ctx
        .brain
        .read(rel)
        .map_err(|e| redact(&e.to_string()).into_owned())?;
    let redacted = redact(&raw);
    let (bounded, truncated) = truncate_chars(redacted.as_ref(), MAX_BRAIN_READ_CHARS);
    Ok(BuiltinToolOutput {
        payload: json!({
            "path": redact(rel),
            "truncated": truncated,
            "content": wrap_untrusted_context("brain_read", &bounded),
        }),
        source_count: Some(1),
        summary: if truncated {
            format!("Read {rel} (truncated)")
        } else {
            format!("Read {rel}")
        },
        brain_sources: vec![rel.to_string()],
        brain_citations: Vec::new(),
        created_task: None,
    })
}

fn exec_tasks_list(ctx: &BuiltinToolContext<'_>, args: &Value) -> Result<BuiltinToolOutput, String> {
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
    let mcp_connected = servers.iter().filter(|s| s.status == "connected").count();
    let mcp_mock = servers.iter().filter(|s| s.synthetic).count();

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
                "total": servers.len(),
                "connected": mcp_connected,
                "mock": mcp_mock,
            },
            "installedAgents": agent_count,
            "pendingApprovals": pending_approvals,
        }),
        summary: format!(
            "Ollama: {}, MCP: {mcp_connected}, Agents: {agent_count}, Approvals: {pending_approvals}",
            if ollama_available { "ok" } else { "offline" }
        ),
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

fn exec_projects_list(ctx: &BuiltinToolContext<'_>) -> Result<BuiltinToolOutput, String> {
    let projects = {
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
    let project_id = arg_str(args, "project_id").ok_or("missing required argument `project_id`")?;
    let rel = arg_str(args, "path").ok_or("missing required argument `path`")?;
    let start_line = arg_usize(args, "start_line");
    let end_line = arg_usize(args, "end_line");

    let (_, canonical_root) = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        resolve_project_root(&db, project_id)?
    };
    let payload = read_project_file_bounded(&canonical_root, project_id, rel, start_line, end_line)?;
    let truncated = payload["truncated"].as_bool().unwrap_or(false);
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
    let project_id = arg_str(args, "project_id").ok_or("missing required argument `project_id`")?;
    let query = arg_str(args, "query").ok_or("missing required argument `query`")?;
    let path_prefix = arg_str(args, "path_prefix");
    let max_results = arg_usize(args, "max_results").unwrap_or(15);

    let (_, canonical_root) = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        resolve_project_root(&db, project_id)?
    };
    let payload = search_project_files(&canonical_root, project_id, query, path_prefix, max_results)?;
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
    let project_id = arg_str(args, "project_id").ok_or("missing required argument `project_id`")?;
    let mode = arg_str(args, "mode").unwrap_or("status");

    let (_, canonical_root) = {
        let db = ctx.db.lock().unwrap_or_else(|e| e.into_inner());
        resolve_project_root(&db, project_id)?
    };

    let git_args: &[&str] = match mode {
        "status" => &["status", "--short", "--branch"],
        "diff_stat" => &["diff", "--stat", "--no-color"],
        "diff" => &["diff", "--no-color"],
        other => {
            return Err(format!(
                "invalid git mode `{other}` (expected `status`, `diff_stat`, or `diff`)"
            ));
        }
    };

    let output = tokio::time::timeout(
        GIT_TIMEOUT,
        Command::new("git")
            .args(git_args)
            .current_dir(&canonical_root)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "git command timed out after 5s".to_string())?
    .map_err(|e| format!("failed to run git: {}", redact(&e.to_string())))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "git {} failed: {}",
            mode,
            redact(stderr.trim()).chars().take(300).collect::<String>()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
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
