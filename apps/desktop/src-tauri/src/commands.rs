//! Tauri 2 IPC commands delegating directly to `nexus-core`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use base64::Engine;
use chrono::Timelike;
use nexus_core::agents::{Agent, AgentArchetype, AgentFrontmatter, AgentRegistry, AutonomyLevel};
use nexus_core::approvals::{
    ApprovalDecision, ApprovalRecord, ApprovalResolutionResult, list_approvals as db_list_approvals,
    pending_approval_count, resolve_and_execute_approval,
};
use nexus_core::brain::{Brain, BrainDoc, BrainScope, PROFILE_DOC};
use nexus_core::config::{
    Config, KeySource, McpServerConfig, ModelTiers, NexusConfig, NexusPaths, NotificationsConfig,
    ScheduledJobConfig, ToolPermission, load_raw_mcp_servers, update_mcp_server_in_file,
    update_notifications_in_file,
};
use nexus_core::db::{BudgetStatus, Database, now_unix};
use nexus_core::mcp::{
    McpConnectionTestResult, McpManager, McpServerSummary, McpTool, NativeSyntheticTestRequest,
    NativeSyntheticTestResult, SourceCitation, ToolCallTrace, run_native_synthetic_test,
};
use nexus_core::redact::{mask_key_prefix, redact};
use nexus_core::router::{
    AgenticChatRequest, ChatMessage, ChatRequest, ImageRequest, ProviderTestResult, Router, Tier,
    resolve_model_id, save_image_artifact,
};
use nexus_core::scheduler::{
    ActivityRecord, JobRunRecord, NotificationEventKind, ScheduledJobView, collect_scheduled_jobs,
    format_notification_body, is_within_quiet_hours, list_scheduled_job_views, recent_activity,
    record_activity, record_job_run, should_dispatch_notification, tasks_today_count,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

/// Shared backend state managed by Tauri.
pub struct AppState {
    pub config: Config,
    pub brain: Brain,
    pub db: Arc<Mutex<Database>>,
    pub router: Router,
}

impl AppState {
    pub fn initialize() -> Result<Self, String> {
        let paths = NexusPaths::resolve().map_err(err_str)?;
        let config = Config::init(paths).map_err(err_str)?;

        let brain = Brain::new(config.paths.brain_dir());
        brain.ensure_defaults().map_err(err_str)?;

        AgentRegistry::seed_defaults_with_config(&config.paths.agents_dir(), &config.config)
            .map_err(err_str)?;

        let db = Database::open(&config.paths.database_file()).map_err(err_str)?;
        let db = Arc::new(Mutex::new(db));
        let router = Router::from_config(&config, db.clone()).map_err(err_str)?;

        Ok(Self {
            config,
            brain,
            db,
            router,
        })
    }
}

fn err_str(err: impl std::fmt::Display) -> String {
    redact(&err.to_string()).into_owned()
}

fn sanitize_subdir(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if safe.is_empty() {
        "generated".to_string()
    } else {
        safe
    }
}

fn parse_scope(scope: &str) -> Result<BrainScope, String> {
    match scope.trim().to_ascii_lowercase().as_str() {
        "personal" => Ok(BrainScope::Personal),
        "agents" => Ok(BrainScope::Agents),
        "projects" => Ok(BrainScope::Projects),
        other => Err(format!("unknown brain scope `{other}`")),
    }
}

fn scope_str(scope: BrainScope) -> &'static str {
    match scope {
        BrainScope::Personal => "personal",
        BrainScope::Agents => "agents",
        BrainScope::Projects => "projects",
    }
}

fn archetype_str(archetype: AgentArchetype) -> &'static str {
    match archetype {
        AgentArchetype::Native => "native",
        AgentArchetype::External => "external",
        AgentArchetype::Generative => "generative",
    }
}

fn parse_archetype(raw: &str) -> Result<AgentArchetype, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "native" => Ok(AgentArchetype::Native),
        "external" => Ok(AgentArchetype::External),
        "generative" => Ok(AgentArchetype::Generative),
        other => Err(format!("unknown agent archetype `{other}`")),
    }
}

fn auth_permissions_ok(auth_path: &Path) -> bool {
    if !auth_path.exists() {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(auth_path)
            .map(|m| m.permissions().mode() & 0o077 == 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = auth_path;
        true
    }
}

struct PendingMessage<'a> {
    conversation_id: &'a str,
    role: &'a str,
    content: &'a str,
    model: Option<&'a str>,
    agent: Option<&'a str>,
    cost_usd: f64,
}

fn maybe_store_message(db: &Mutex<Database>, temporary: bool, msg: PendingMessage<'_>) {
    if temporary {
        return;
    }
    let guard = db.lock().unwrap_or_else(|e| e.into_inner());
    if let Err(e) = guard.insert_message(
        msg.conversation_id,
        msg.role,
        msg.content,
        msg.model,
        msg.agent,
        msg.cost_usd,
    ) {
        tracing::warn!(error = %err_str(e), "failed to store chat message");
    }
}

fn build_memory_entry(brain: &Brain, doc: BrainDoc) -> Result<MemoryEntry, String> {
    let content = brain.read(&doc.path).map_err(err_str)?;
    let full_path = brain.resolve(&doc.path).map_err(err_str)?;
    let updated_at_unix = std::fs::metadata(&full_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    Ok(MemoryEntry {
        path: doc.path,
        title: doc.title,
        scope: scope_str(doc.scope).to_string(),
        content,
        updated_at_unix,
    })
}

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSummary {
    pub name: String,
    pub description: String,
    pub archetype: String,
    pub enabled: bool,
    pub provider: Option<String>,
    pub tier: Option<String>,
    pub model: Option<String>,
    pub triage_model: Option<String>,
    pub temperature: Option<f32>,
    pub prompt_enhancer_model: Option<String>,
    pub image_model: Option<String>,
    pub style_prompt: Option<String>,
    pub style_references: Vec<String>,
    pub brain: Vec<String>,
    pub system_prompt: String,
    pub source_path: String,
    pub category: Option<String>,
    pub output_type: Option<String>,
    pub capabilities: Vec<String>,
    pub routing_examples: Vec<String>,
    pub aspect_ratio: Option<String>,
    pub output_format: Option<String>,
    pub preferred_currency: Option<String>,
    pub include_source_references: Option<bool>,
    pub report_uncertainty: Option<bool>,
    pub autonomy: Option<AutonomyLevel>,
    pub max_tool_calls: Option<u32>,
    pub max_duration_mins: Option<u32>,
    pub execution_budget_usd: Option<f64>,
    pub mcp_servers: Vec<String>,
    pub tool_permissions: BTreeMap<String, ToolPermission>,
    pub background: Option<String>,
    pub images_per_run: Option<u8>,
    pub output_destination: Option<String>,
    pub reference_image_policy: Option<String>,
    pub generation_budget_cap: Option<String>,
}

impl AgentSummary {
    fn from_agent(a: &Agent, config: &NexusConfig) -> Self {
        let resolved_model = a
            .meta
            .model
            .as_deref()
            .map(|m| resolve_model_id(config, m).to_string());
        let resolved_triage_model = a
            .meta
            .triage_model
            .as_deref()
            .map(|m| resolve_model_id(config, m).to_string());
        let resolved_enhancer_model = a
            .meta
            .prompt_enhancer_model
            .as_deref()
            .map(|m| resolve_model_id(config, m).to_string());
        let resolved_image_model = a
            .meta
            .image_model
            .as_deref()
            .map(|m| resolve_model_id(config, m).to_string())
            .or_else(|| {
                (a.archetype() == AgentArchetype::Generative).then(|| {
                    resolve_model_id(config, config.effective_image_gen()).to_string()
                })
            });

        Self {
            name: a.name.clone(),
            description: a.meta.description.clone(),
            archetype: archetype_str(a.archetype()).to_string(),
            enabled: a.is_enabled(),
            provider: a.meta.provider.clone(),
            tier: a.meta.tier.clone(),
            model: resolved_model,
            triage_model: resolved_triage_model,
            temperature: a.meta.temperature,
            prompt_enhancer_model: resolved_enhancer_model,
            image_model: resolved_image_model,
            style_prompt: a.meta.style_prompt.clone(),
            style_references: a.meta.style_references.clone(),
            brain: a.meta.brain.clone(),
            system_prompt: a.system_prompt.clone(),
            source_path: a.source.display().to_string(),
            category: a.meta.category.clone(),
            output_type: a.meta.output_type.clone(),
            capabilities: a.meta.capabilities.clone(),
            routing_examples: a.meta.routing_examples.clone(),
            aspect_ratio: a.meta.aspect_ratio.clone(),
            output_format: a.meta.output_format.clone(),
            preferred_currency: a.meta.preferred_currency.clone(),
            include_source_references: a.meta.include_source_references,
            report_uncertainty: a.meta.report_uncertainty,
            autonomy: a.meta.autonomy,
            max_tool_calls: a.meta.max_tool_calls,
            max_duration_mins: a.meta.max_duration_mins,
            execution_budget_usd: a.meta.execution_budget_usd,
            mcp_servers: a.meta.mcp_servers.clone(),
            tool_permissions: a.meta.tool_permissions.clone(),
            background: a.meta.background.clone(),
            images_per_run: a.meta.images_per_run,
            output_destination: a.meta.output_destination.clone(),
            reference_image_policy: a.meta.reference_image_policy.clone(),
            generation_budget_cap: a.meta.generation_budget_cap.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAgentInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub archetype: Option<String>,
    pub provider: Option<String>,
    pub tier: Option<String>,
    pub model: Option<String>,
    pub triage_model: Option<String>,
    pub temperature: Option<f32>,
    pub prompt_enhancer_model: Option<String>,
    pub image_model: Option<String>,
    pub style_prompt: Option<String>,
    #[serde(default)]
    pub style_references: Vec<String>,
    pub enabled: Option<bool>,
    #[serde(default)]
    pub brain: Vec<String>,
    #[serde(default)]
    pub system_prompt: String,
    pub category: Option<String>,
    pub output_type: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub routing_examples: Vec<String>,
    pub aspect_ratio: Option<String>,
    pub output_format: Option<String>,
    pub preferred_currency: Option<String>,
    pub include_source_references: Option<bool>,
    pub report_uncertainty: Option<bool>,
    pub autonomy: Option<AutonomyLevel>,
    pub max_tool_calls: Option<u32>,
    pub max_duration_mins: Option<u32>,
    pub execution_budget_usd: Option<f64>,
    #[serde(default)]
    pub mcp_servers: Vec<String>,
    #[serde(default)]
    pub tool_permissions: BTreeMap<String, ToolPermission>,
    pub background: Option<String>,
    pub images_per_run: Option<u8>,
    pub output_destination: Option<String>,
    pub reference_image_policy: Option<String>,
    pub generation_budget_cap: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryEntry {
    pub path: String,
    pub title: String,
    pub scope: String,
    pub content: String,
    pub updated_at_unix: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMemoryInput {
    pub path: Option<String>,
    pub scope: Option<String>,
    pub filename: Option<String>,
    pub content: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: String,
    pub label: String,
    pub connected: bool,
    pub key_source: Option<String>,
    pub masked_key: Option<String>,
    pub base_url: Option<String>,
    pub monthly_cap_usd: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersStatus {
    pub config_dir: String,
    pub config_path: String,
    pub auth_path: String,
    pub auth_exists: bool,
    pub auth_permissions_ok: bool,
    pub models: ModelTiers,
    pub providers: Vec<ProviderStatus>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatInput {
    pub conversation_id: String,
    pub messages: Vec<ChatMessage>,
    pub tier: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub temporary: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatOutput {
    pub content: String,
    pub model: String,
    pub requested_tier: String,
    pub tier: String,
    pub brain_sources: Vec<String>,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub fell_back: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunAgentInput {
    pub conversation_id: String,
    pub agent_name: String,
    pub prompt: String,
    #[serde(default)]
    pub history: Vec<ChatMessage>,
    #[serde(default)]
    pub temporary: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunGenerativeAgentInput {
    pub conversation_id: Option<String>,
    pub agent_name: Option<String>,
    pub prompt: String,
    #[serde(default)]
    pub history: Vec<ChatMessage>,
    #[serde(default)]
    pub temporary: bool,
    pub system_prompt: Option<String>,
    pub style_prompt: Option<String>,
    pub prompt_enhancer_model: Option<String>,
    pub image_model: Option<String>,
    pub brain: Option<Vec<String>>,
    pub artifact_subdir: Option<String>,
    pub size: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunOutput {
    pub agent: String,
    pub content: String,
    pub model: String,
    pub tier: String,
    pub image_model: Option<String>,
    pub image_mime_type: Option<String>,
    pub enhanced_prompt: Option<String>,
    pub image_data_url: Option<String>,
    pub artifact_path: Option<String>,
    pub brain_sources: Vec<String>,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub fell_back: bool,
    pub status_message: Option<String>,
    pub tool_calls: Vec<ToolCallTrace>,
    pub citations: Vec<SourceCitation>,
    pub pending_approvals: Vec<ApprovalRecord>,
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn core_version() -> String {
    nexus_core::version().to_string()
}

#[tauri::command]
pub fn get_config_dir(state: State<'_, AppState>) -> String {
    state.config.paths.root().display().to_string()
}

#[tauri::command]
pub fn open_config_dir(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.config.paths.root().to_string_lossy().into_owned();
    app.opener()
        .open_path(&dir, None::<&str>)
        .map_err(err_str)?;
    Ok(dir)
}

#[tauri::command]
pub fn reveal_artifact(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let artifacts_root = state
        .config
        .paths
        .artifacts_dir()
        .canonicalize()
        .map_err(err_str)?;
    let target = Path::new(&path).canonicalize().map_err(err_str)?;
    if !target.starts_with(&artifacts_root) {
        return Err("artifact path is outside the NEXUS artifacts directory".into());
    }
    app.opener().reveal_item_in_dir(&target).map_err(err_str)
}

#[tauri::command]
pub fn list_agents(state: State<'_, AppState>) -> Result<Vec<AgentSummary>, String> {
    let (reg, errors) =
        AgentRegistry::load_dir(&state.config.paths.agents_dir()).map_err(err_str)?;
    for err in errors {
        tracing::warn!(error = %err, "skipped invalid agent file");
    }
    Ok(reg
        .list()
        .map(|a| AgentSummary::from_agent(a, &state.config.config))
        .collect())
}

#[tauri::command]
pub fn save_agent(
    state: State<'_, AppState>,
    input: SaveAgentInput,
) -> Result<AgentSummary, String> {
    let archetype = match input.archetype.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(parse_archetype(raw)?),
        _ => None,
    };

    let clean_opt = |opt: Option<String>| -> Option<String> {
        opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    };
    let clean_vec = |items: Vec<String>| -> Vec<String> {
        items
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };

    let name = input.name.trim().to_string();
    let agent = Agent {
        name: name.clone(),
        meta: AgentFrontmatter {
            name: Some(name),
            description: input.description.trim().to_string(),
            archetype,
            provider: clean_opt(input.provider),
            tier: clean_opt(input.tier),
            model: clean_opt(input.model),
            triage_model: clean_opt(input.triage_model),
            temperature: input.temperature,
            prompt_enhancer_model: clean_opt(input.prompt_enhancer_model),
            image_model: clean_opt(input.image_model),
            style_prompt: clean_opt(input.style_prompt),
            style_references: clean_vec(input.style_references),
            enabled: input.enabled,
            brain: clean_vec(input.brain),
            category: clean_opt(input.category),
            output_type: clean_opt(input.output_type),
            capabilities: clean_vec(input.capabilities),
            routing_examples: clean_vec(input.routing_examples),
            aspect_ratio: clean_opt(input.aspect_ratio),
            output_format: clean_opt(input.output_format),
            preferred_currency: clean_opt(input.preferred_currency),
            include_source_references: input.include_source_references,
            report_uncertainty: input.report_uncertainty,
            autonomy: input.autonomy,
            max_tool_calls: input.max_tool_calls,
            max_duration_mins: input.max_duration_mins,
            execution_budget_usd: input.execution_budget_usd,
            mcp_servers: clean_vec(input.mcp_servers),
            tool_permissions: input.tool_permissions,
            background: clean_opt(input.background),
            images_per_run: input.images_per_run,
            output_destination: clean_opt(input.output_destination),
            reference_image_policy: clean_opt(input.reference_image_policy),
            generation_budget_cap: clean_opt(input.generation_budget_cap),
            ..Default::default()
        },
        system_prompt: input.system_prompt.trim().to_string(),
        source: state
            .config
            .paths
            .agents_dir()
            .join(format!("{}.md", input.name.trim())),
    };

    let saved_path =
        AgentRegistry::save_agent(&state.config.paths.agents_dir(), &agent).map_err(err_str)?;
    let raw = std::fs::read_to_string(&saved_path).map_err(err_str)?;
    let reloaded = nexus_core::agents::parse_agent(&raw, &saved_path).map_err(err_str)?;
    Ok(AgentSummary::from_agent(
        &reloaded,
        &state.config.config,
    ))
}

#[tauri::command]
pub fn list_memories(
    state: State<'_, AppState>,
    scope: Option<String>,
) -> Result<Vec<MemoryEntry>, String> {
    let docs = match scope.as_deref() {
        Some(raw) if !raw.trim().is_empty() && raw.trim() != "all" => {
            state.brain.list_by_scope(parse_scope(raw)?).map_err(err_str)?
        }
        _ => state.brain.list().map_err(err_str)?,
    };

    let mut out = Vec::with_capacity(docs.len());
    for doc in docs {
        out.push(build_memory_entry(&state.brain, doc)?);
    }
    Ok(out)
}

#[tauri::command]
pub fn save_memory(
    state: State<'_, AppState>,
    input: SaveMemoryInput,
) -> Result<MemoryEntry, String> {
    let rel_path = if let Some(path) = input.path.as_deref().filter(|p| !p.trim().is_empty()) {
        let trimmed = path.trim().to_string();
        state
            .brain
            .write(&trimmed, &input.content)
            .map_err(err_str)?;
        trimmed
    } else {
        let scope = input
            .scope
            .as_deref()
            .map(parse_scope)
            .transpose()?
            .unwrap_or(BrainScope::Personal);
        let raw_name = input
            .filename
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "memory filename is required".to_string())?;
        let file_name = if raw_name.ends_with(".md") {
            raw_name.to_string()
        } else {
            format!("{raw_name}.md")
        };
        state
            .brain
            .write_scoped(scope, &file_name, &input.content)
            .map_err(err_str)?
    };

    let docs = state.brain.list().map_err(err_str)?;
    let doc = docs
        .into_iter()
        .find(|d| d.path == rel_path)
        .unwrap_or(BrainDoc {
            path: rel_path.clone(),
            title: rel_path
                .rsplit('/')
                .next()
                .unwrap_or("memory")
                .trim_end_matches(".md")
                .to_string(),
            scope: BrainScope::from_path(&rel_path),
        });
    build_memory_entry(&state.brain, doc)
}

#[tauri::command]
pub fn delete_memory(state: State<'_, AppState>, path: String) -> Result<(), String> {
    state.brain.delete(path.trim()).map_err(err_str)
}

#[tauri::command]
pub fn get_budget_status(state: State<'_, AppState>) -> Result<Vec<BudgetStatus>, String> {
    let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
    let budget_cfg = &state.config.config.budget;

    let mut providers = Vec::new();
    let mut seen = BTreeSet::new();
    for p in ["openai", "gemini"] {
        if seen.insert(p.to_string()) {
            providers.push(p.to_string());
        }
    }
    for p in budget_cfg.monthly_usd.keys() {
        if seen.insert(p.clone()) {
            providers.push(p.clone());
        }
    }

    let mut out = Vec::with_capacity(providers.len());
    for provider in providers {
        let status = db.budget_status(&provider, budget_cfg).map_err(err_str)?;
        out.push(status);
    }
    Ok(out)
}

#[tauri::command]
pub fn get_providers_status(state: State<'_, AppState>) -> Result<ProvidersStatus, String> {
    let cfg =
        Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
    let auth_path = cfg.paths.auth_file();
    let auth_exists = auth_path.exists();
    let perms_ok = auth_permissions_ok(&auth_path);

    let known = [
        ("openai", "OpenAI"),
        ("gemini", "Google Gemini AI Studio"),
    ];

    let mut providers = Vec::with_capacity(known.len());
    for (id, label) in known {
        let resolved = cfg.resolve_api_key(id);
        let key_source = resolved.as_ref().map(|r| match r.source {
            KeySource::Env => "Env".to_string(),
            KeySource::AuthFile => "auth.json".to_string(),
            KeySource::ConfigFile => "config.jsonc".to_string(),
        });
        let masked_key = resolved.as_ref().map(|r| mask_key_prefix(&r.value));
        let base_url = cfg
            .config
            .providers
            .get(id)
            .and_then(|p| p.base_url.clone())
            .filter(|u| !u.trim().is_empty());
        let monthly_cap_usd = cfg.config.budget.monthly_usd.get(id).copied();

        providers.push(ProviderStatus {
            id: id.to_string(),
            label: label.to_string(),
            connected: resolved.is_some(),
            key_source,
            masked_key,
            base_url,
            monthly_cap_usd,
        });
    }

    let mut models = cfg.config.models.clone();
    models.image_gen = resolve_model_id(&cfg.config, cfg.config.effective_image_gen()).to_string();

    Ok(ProvidersStatus {
        config_dir: cfg.paths.root().display().to_string(),
        config_path: cfg.paths.config_file().display().to_string(),
        auth_path: auth_path.display().to_string(),
        auth_exists,
        auth_permissions_ok: perms_ok,
        models,
        providers,
    })
}

#[tauri::command]
pub async fn test_provider_connection(
    state: State<'_, AppState>,
    provider: String,
) -> Result<ProviderTestResult, String> {
    let cfg = Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
    Ok(nexus_core::router::test_provider_connection(&cfg, &provider).await)
}

#[tauri::command]
pub async fn chat(state: State<'_, AppState>, input: ChatInput) -> Result<ChatOutput, String> {
    let tier = match input.tier.as_deref() {
        Some(t) => Tier::parse(t).ok_or_else(|| format!("unknown tier `{t}`"))?,
        None => Tier::Primary,
    };

    let mut messages = Vec::new();
    let mut brain_sources = Vec::new();
    if let Ok(profile) = state.brain.read(PROFILE_DOC) {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            brain_sources.push(PROFILE_DOC.to_string());
            messages.push(ChatMessage::system(format!(
                "You are NEXUS, a helpful personal AI assistant.\n\n<brain path=\"{PROFILE_DOC}\">\n{trimmed}\n</brain>"
            )));
        }
    }
    messages.extend(input.messages.iter().cloned());

    if let Some(last_user) = input
        .messages
        .iter()
        .rev()
        .find(|m| matches!(m.role, nexus_core::router::Role::User))
    {
        maybe_store_message(
            &state.db,
            input.temporary,
            PendingMessage {
                conversation_id: &input.conversation_id,
                role: "user",
                content: &last_user.content,
                model: None,
                agent: None,
                cost_usd: 0.0,
            },
        );
    }

    let mut req = ChatRequest::new(tier, messages);
    req.model = input.model.filter(|m| !m.trim().is_empty());

    let resp = state.router.chat(req).await.map_err(err_str)?;

    maybe_store_message(
        &state.db,
        input.temporary,
        PendingMessage {
            conversation_id: &input.conversation_id,
            role: "assistant",
            content: &resp.content,
            model: Some(&resp.model),
            agent: None,
            cost_usd: resp.cost_usd,
        },
    );

    Ok(ChatOutput {
        content: resp.content,
        model: resp.model,
        requested_tier: resp.requested_tier.as_str().to_string(),
        tier: resp.tier.as_str().to_string(),
        brain_sources,
        input_tokens: resp.usage.input_tokens,
        cached_tokens: resp.usage.cached_tokens,
        output_tokens: resp.usage.output_tokens,
        cost_usd: resp.cost_usd,
        fell_back: resp.fell_back,
    })
}

async fn execute_generative_pipeline(
    state: &State<'_, AppState>,
    input: RunGenerativeAgentInput,
) -> Result<AgentRunOutput, String> {
    let loaded_agent = if let Some(name) = input.agent_name.as_deref() {
        let (reg, _errors) =
            AgentRegistry::load_dir(&state.config.paths.agents_dir()).map_err(err_str)?;
        reg.get(name).ok().cloned()
    } else {
        None
    };

    let agent_label = input
        .agent_name
        .clone()
        .or_else(|| loaded_agent.as_ref().map(|a| a.name.clone()))
        .unwrap_or_else(|| "generative-preview".to_string());

    let brain_docs = input
        .brain
        .or_else(|| loaded_agent.as_ref().map(|a| a.meta.brain.clone()))
        .unwrap_or_default();
    let brain_sources: Vec<String> = brain_docs
        .iter()
        .filter(|doc| state.brain.exists(doc))
        .cloned()
        .collect();
    let brain_ctx = state.brain.context_for(&brain_docs).map_err(err_str)?;

    let system_prompt = input
        .system_prompt
        .or_else(|| loaded_agent.as_ref().map(|a| a.system_prompt.clone()))
        .unwrap_or_default();

    let mut sys_parts = Vec::new();
    if !system_prompt.trim().is_empty() {
        sys_parts.push(system_prompt.trim().to_string());
    }
    if !brain_ctx.trim().is_empty() {
        sys_parts.push(brain_ctx.trim().to_string());
    }

    let mut messages = Vec::new();
    if !sys_parts.is_empty() {
        messages.push(ChatMessage::system(sys_parts.join("\n\n")));
    }
    messages.extend(input.history.iter().cloned());
    messages.push(ChatMessage::user(&input.prompt));

    if let Some(conv_id) = input.conversation_id.as_deref() {
        maybe_store_message(
            &state.db,
            input.temporary,
            PendingMessage {
                conversation_id: conv_id,
                role: "user",
                content: &input.prompt,
                model: None,
                agent: Some(&agent_label),
                cost_usd: 0.0,
            },
        );
    }

    let enhancer_model = input
        .prompt_enhancer_model
        .filter(|m| !m.trim().is_empty())
        .or_else(|| {
            loaded_agent
                .as_ref()
                .and_then(|a| a.meta.prompt_enhancer_model.clone())
        });
    let mut enhancer_req = ChatRequest::new(Tier::Primary, messages);
    enhancer_req.model = enhancer_model;
    let enhanced = state.router.chat(enhancer_req).await.map_err(err_str)?;

    let style_prompt = input
        .style_prompt
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            loaded_agent
                .as_ref()
                .and_then(|a| a.meta.style_prompt.clone())
        });

    let mut final_prompt = enhanced.content.trim().to_string();
    if let Some(style) = style_prompt.as_deref() {
        let style = style.trim();
        if !style.is_empty() && !final_prompt.to_lowercase().contains(&style.to_lowercase()) {
            final_prompt = format!("{final_prompt}, {style}");
        }
    }

    let image_model = input
        .image_model
        .filter(|m| !m.trim().is_empty())
        .or_else(|| loaded_agent.as_ref().and_then(|a| a.meta.image_model.clone()));

    let img = state
        .router
        .generate_image(ImageRequest {
            prompt: final_prompt.clone(),
            model: image_model,
            size: input.size.filter(|s| !s.trim().is_empty()),
            background: false,
        })
        .await
        .map_err(err_str)?;

    let subdir = input
        .artifact_subdir
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            loaded_agent
                .as_ref()
                .and_then(|a| a.meta.output_destination.clone())
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| {
            if agent_label == "pixel-gen-style" {
                "Pixel-Gen".to_string()
            } else {
                sanitize_subdir(&agent_label)
            }
        });
    let artifact_dir = state
        .config
        .paths
        .artifacts_dir()
        .join(sanitize_subdir(&subdir));
    let artifact_path =
        save_image_artifact(&artifact_dir, &img, &agent_label).map_err(err_str)?;
    let artifact_str = artifact_path.display().to_string();

    let b64 = base64::engine::general_purpose::STANDARD.encode(&img.bytes);
    let data_url = format!("data:{};base64,{b64}", img.mime_type);

    let total_cost = enhanced.cost_usd + img.cost_usd;
    let fell_back = enhanced.fell_back || img.fell_back;
    let reply_text = format!(
        "Generated image via {} (prompt enhanced by {}).",
        img.model, enhanced.model
    );

    if let Some(conv_id) = input.conversation_id.as_deref() {
        maybe_store_message(
            &state.db,
            input.temporary,
            PendingMessage {
                conversation_id: conv_id,
                role: "assistant",
                content: &reply_text,
                model: Some(&img.model),
                agent: Some(&agent_label),
                cost_usd: total_cost,
            },
        );
    }

    Ok(AgentRunOutput {
        agent: agent_label,
        content: reply_text,
        model: enhanced.model,
        tier: enhanced.tier.as_str().to_string(),
        image_model: Some(img.model),
        image_mime_type: Some(img.mime_type),
        enhanced_prompt: Some(final_prompt),
        image_data_url: Some(data_url),
        artifact_path: Some(artifact_str),
        brain_sources,
        input_tokens: enhanced.usage.input_tokens,
        cached_tokens: enhanced.usage.cached_tokens,
        output_tokens: enhanced.usage.output_tokens,
        cost_usd: total_cost,
        fell_back,
        status_message: None,
        tool_calls: Vec::new(),
        citations: Vec::new(),
        pending_approvals: Vec::new(),
    })
}

#[tauri::command]
pub async fn run_generative_agent(
    state: State<'_, AppState>,
    input: RunGenerativeAgentInput,
) -> Result<AgentRunOutput, String> {
    execute_generative_pipeline(&state, input).await
}

#[tauri::command]
pub async fn run_agent(
    app: AppHandle,
    state: State<'_, AppState>,
    input: RunAgentInput,
) -> Result<AgentRunOutput, String> {
    let (reg, _errors) =
        AgentRegistry::load_dir(&state.config.paths.agents_dir()).map_err(err_str)?;
    let agent = reg.get(&input.agent_name).map_err(err_str)?.clone();

    if agent.archetype() == AgentArchetype::Generative {
        return execute_generative_pipeline(
            &state,
            RunGenerativeAgentInput {
                conversation_id: Some(input.conversation_id),
                agent_name: Some(agent.name),
                prompt: input.prompt,
                history: input.history,
                temporary: input.temporary,
                system_prompt: None,
                style_prompt: None,
                prompt_enhancer_model: None,
                image_model: None,
                brain: None,
                artifact_subdir: None,
                size: None,
            },
        )
        .await;
    }

    let brain_sources: Vec<String> = agent
        .meta
        .brain
        .iter()
        .filter(|doc| state.brain.exists(doc))
        .cloned()
        .collect();
    let brain_ctx = state
        .brain
        .context_for(&agent.meta.brain)
        .map_err(err_str)?;

    let mut sys_parts = Vec::new();
    if !agent.system_prompt.is_empty() {
        sys_parts.push(agent.system_prompt.clone());
    }
    if !brain_ctx.trim().is_empty() {
        sys_parts.push(brain_ctx.trim().to_string());
    }

    let mut messages = Vec::new();
    if !sys_parts.is_empty() {
        messages.push(ChatMessage::system(sys_parts.join("\n\n")));
    }
    messages.extend(input.history.iter().cloned());
    messages.push(ChatMessage::user(&input.prompt));

    maybe_store_message(
        &state.db,
        input.temporary,
        PendingMessage {
            conversation_id: &input.conversation_id,
            role: "user",
            content: &input.prompt,
            model: None,
            agent: Some(&agent.name),
            cost_usd: 0.0,
        },
    );

    let tier = agent
        .meta
        .tier
        .as_deref()
        .and_then(Tier::parse)
        .unwrap_or(Tier::Primary);

    if agent.archetype() == AgentArchetype::Native && !agent.meta.mcp_servers.is_empty() {
        let mcp = load_mcp_manager(&state);
        let run_id = format!("Run #{:04}", now_unix() % 10000);
        let resp = state
            .router
            .chat_with_mcp(
                AgenticChatRequest {
                    agent_id: Some(agent.name.clone()),
                    run_id: Some(run_id),
                    project_name: None,
                    tier,
                    model: agent.meta.model.clone(),
                    temperature: agent.meta.temperature,
                    messages,
                    mcp_servers: agent.meta.mcp_servers.clone(),
                    tool_permissions: agent.meta.tool_permissions.clone(),
                    max_tool_calls: agent.meta.max_tool_calls.unwrap_or(8),
                    execution_budget_usd: agent.meta.execution_budget_usd,
                    background: false,
                },
                &mcp,
            )
            .await
            .map_err(err_str)?;

        for approval in &resp.pending_approvals {
            let _ = app.emit("approval:created", approval);
        }

        let cfg =
            Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
        {
            let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
            if resp.pending_approvals.is_empty() {
                let _ = record_activity(
                    &db,
                    "agent_run",
                    &agent.name,
                    &format!("@{} completed request", agent.name),
                    resp.status_message
                        .as_deref()
                        .unwrap_or("Completed native agent run"),
                    "ok",
                );
            } else {
                let _ = record_activity(
                    &db,
                    "approval_required",
                    &agent.name,
                    &format!("@{} paused for approval", agent.name),
                    &resp.pending_approvals[0].action_label,
                    "pending",
                );
            }
        }
        let _ = app.emit("activity:updated", ());

        if !resp.pending_approvals.is_empty() {
            let first = &resp.pending_approvals[0];
            dispatch_os_notification(
                &app,
                &cfg.config.notifications,
                NotificationEventKind::ApprovalRequired,
                true,
                &format!("Approval required · @{}", agent.name),
                &format!("{} ({})", first.action_label, first.destination),
            );
        } else {
            dispatch_os_notification(
                &app,
                &cfg.config.notifications,
                NotificationEventKind::AgentCompleted,
                false,
                &format!("@{} completed", agent.name),
                resp.status_message
                    .as_deref()
                    .unwrap_or("Agent run completed."),
            );
        }

        maybe_store_message(
            &state.db,
            input.temporary,
            PendingMessage {
                conversation_id: &input.conversation_id,
                role: "assistant",
                content: &resp.content,
                model: Some(&resp.model),
                agent: Some(&agent.name),
                cost_usd: resp.cost_usd,
            },
        );

        return Ok(AgentRunOutput {
            agent: agent.name,
            content: resp.content,
            model: resp.model,
            tier: resp.tier.as_str().to_string(),
            image_model: None,
            image_mime_type: None,
            enhanced_prompt: None,
            image_data_url: None,
            artifact_path: None,
            brain_sources,
            input_tokens: resp.usage.input_tokens,
            cached_tokens: resp.usage.cached_tokens,
            output_tokens: resp.usage.output_tokens,
            cost_usd: resp.cost_usd,
            fell_back: resp.fell_back,
            status_message: resp.status_message,
            tool_calls: resp.tool_calls,
            citations: resp.citations,
            pending_approvals: resp.pending_approvals,
        });
    }

    let mut req = ChatRequest::new(tier, messages);
    req.model = agent.meta.model.clone();
    let resp = state.router.chat(req).await.map_err(err_str)?;

    maybe_store_message(
        &state.db,
        input.temporary,
        PendingMessage {
            conversation_id: &input.conversation_id,
            role: "assistant",
            content: &resp.content,
            model: Some(&resp.model),
            agent: Some(&agent.name),
            cost_usd: resp.cost_usd,
        },
    );

    Ok(AgentRunOutput {
        agent: agent.name,
        content: resp.content,
        model: resp.model,
        tier: resp.tier.as_str().to_string(),
        image_model: None,
        image_mime_type: None,
        enhanced_prompt: None,
        image_data_url: None,
        artifact_path: None,
        brain_sources,
        input_tokens: resp.usage.input_tokens,
        cached_tokens: resp.usage.cached_tokens,
        output_tokens: resp.usage.output_tokens,
        cost_usd: resp.cost_usd,
        fell_back: resp.fell_back,
        status_message: None,
        tool_calls: Vec::new(),
        citations: Vec::new(),
        pending_approvals: Vec::new(),
    })
}

#[tauri::command]
pub async fn test_native_agent(
    input: NativeSyntheticTestRequest,
) -> Result<NativeSyntheticTestResult, String> {
    Ok(run_native_synthetic_test(input).await)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMcpServerInput {
    pub server_id: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub synthetic: bool,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub permissions: BTreeMap<String, ToolPermission>,
    #[serde(default)]
    pub default_permission: ToolPermission,
}

fn load_mcp_manager(state: &State<'_, AppState>) -> McpManager {
    let cfg = Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
    match load_raw_mcp_servers(&cfg.paths.config_file()) {
        Ok(raw) => McpManager::with_raw_servers(&cfg.config, raw),
        Err(_) => McpManager::from_config(&cfg.config),
    }
}

#[tauri::command]
pub fn list_mcp_servers(state: State<'_, AppState>) -> Result<Vec<McpServerSummary>, String> {
    let mgr = load_mcp_manager(&state);
    Ok(mgr.list_servers())
}

#[tauri::command]
pub async fn test_mcp_connection(
    state: State<'_, AppState>,
    server_id: String,
) -> Result<McpConnectionTestResult, String> {
    let mgr = load_mcp_manager(&state);
    Ok(mgr.test_connection(server_id.trim()).await)
}

#[tauri::command]
pub async fn list_mcp_tools(
    state: State<'_, AppState>,
    server_id: String,
) -> Result<Vec<McpTool>, String> {
    let mgr = load_mcp_manager(&state);
    mgr.list_tools(server_id.trim()).await.map_err(err_str)
}

#[tauri::command]
pub fn update_mcp_server_config(
    state: State<'_, AppState>,
    input: UpdateMcpServerInput,
) -> Result<McpServerSummary, String> {
    let server_id = input.server_id.trim().to_string();
    if server_id.is_empty() {
        return Err("MCP server id cannot be empty".into());
    }

    let clean_opt = |opt: Option<String>| -> Option<String> {
        opt.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    };
    let clean_args: Vec<String> = input
        .args
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let clean_env: BTreeMap<String, String> = input
        .env
        .into_iter()
        .filter_map(|(k, v)| {
            let key = k.trim().to_string();
            (!key.is_empty()).then_some((key, v))
        })
        .collect();

    let server_cfg = McpServerConfig {
        label: clean_opt(input.label),
        description: clean_opt(input.description),
        enabled: input.enabled,
        synthetic: input.synthetic,
        command: clean_opt(input.command),
        args: clean_args,
        env: clean_env,
        permissions: input.permissions,
        default_permission: input.default_permission,
    };

    let config_path = state.config.paths.config_file();
    let updated_cfg =
        update_mcp_server_in_file(&config_path, &server_id, &server_cfg).map_err(err_str)?;
    let raw = load_raw_mcp_servers(&config_path).unwrap_or_else(|_| updated_cfg.mcp_servers.clone());
    let mgr = McpManager::with_raw_servers(&updated_cfg, raw);

    mgr.list_servers()
        .into_iter()
        .find(|s| s.id == server_id)
        .ok_or_else(|| format!("updated MCP server `{server_id}` not found"))
}

#[tauri::command]
pub fn list_approvals(
    state: State<'_, AppState>,
    status: Option<String>,
) -> Result<Vec<ApprovalRecord>, String> {
    let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
    db_list_approvals(&db, status.as_deref()).map_err(err_str)
}

#[tauri::command]
pub fn get_pending_approval_count(state: State<'_, AppState>) -> Result<usize, String> {
    let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
    pending_approval_count(&db).map_err(err_str)
}

#[tauri::command]
pub async fn resolve_approval(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    decision: String,
) -> Result<ApprovalResolutionResult, String> {
    let parsed = ApprovalDecision::parse(&decision)?;
    let mcp = load_mcp_manager(&state);
    let res = resolve_and_execute_approval(&state.db, &mcp, id, parsed).await?;

    if parsed == ApprovalDecision::ApproveScoped {
        let config_path = state.config.paths.config_file();
        let mut servers = load_raw_mcp_servers(&config_path).map_err(err_str)?;
        if let Some(srv) = servers.get_mut(&res.approval.server_id) {
            srv.permissions
                .insert(res.approval.tool_name.clone(), ToolPermission::Allow);
            let _ = update_mcp_server_in_file(&config_path, &res.approval.server_id, srv)
                .map_err(err_str)?;
        }

        // Also update the requesting agent's scoped tool override if present.
        let agents_dir = state.config.paths.agents_dir();
        if let Ok((reg, _)) = AgentRegistry::load_dir(&agents_dir)
            && let Ok(agent) = reg.get(&res.approval.agent_id)
        {
            let mut updated_agent = agent.clone();
            let scoped_key = format!("{}:{}", res.approval.server_id, res.approval.tool_name);
            updated_agent
                .meta
                .tool_permissions
                .insert(scoped_key, ToolPermission::Allow);
            let _ = AgentRegistry::save_agent(&agents_dir, &updated_agent);
        }
    }

    let _ = app.emit("approval:resolved", &res.approval);
    Ok(res)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationTestResult {
    pub delivered: bool,
    pub suppressed_by_quiet_hours: bool,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewSummary {
    pub tasks_today: usize,
    pub agents_working: usize,
    pub pending_approvals: usize,
    pub scheduled_jobs: Vec<ScheduledJobView>,
    pub recent_activity: Vec<ActivityRecord>,
    pub pending_approval_items: Vec<ApprovalRecord>,
}

pub fn dispatch_os_notification(
    app: &AppHandle,
    cfg: &NotificationsConfig,
    kind: NotificationEventKind,
    urgent: bool,
    title: &str,
    raw_body: &str,
) -> bool {
    let now = chrono::Local::now();
    if !should_dispatch_notification(cfg, kind, urgent, now.hour(), now.minute()) {
        return false;
    }
    let body = format_notification_body(cfg, raw_body);
    match app.notification().builder().title(title).body(body).show() {
        Ok(()) => true,
        Err(err) => {
            tracing::warn!(error = %err_str(err), "failed to dispatch native OS notification");
            false
        }
    }
}

pub async fn execute_scheduled_job(
    app: &AppHandle,
    job: ScheduledJobConfig,
) -> Result<JobRunRecord, String> {
    let state = app.state::<AppState>();
    let started_at = now_unix();
    let cfg = Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
    let (reg, _errs) = AgentRegistry::load_dir(&cfg.paths.agents_dir()).map_err(err_str)?;
    let agent = reg.get(&job.agent_id).ok().cloned();

    let mut status = "ok".to_string();
    let summary: String;
    let mut pending_created: Vec<ApprovalRecord> = Vec::new();

    if let Some(ref ag) = agent {
        let provider = ag
            .meta
            .provider
            .as_deref()
            .or_else(|| ag.meta.model.as_deref().and_then(|m| m.split_once('/').map(|(p, _)| p)))
            .unwrap_or("openai");
        let has_key = cfg.resolve_api_key(provider).is_some();

        if has_key && !ag.meta.mcp_servers.is_empty() {
            let mcp = match load_raw_mcp_servers(&cfg.paths.config_file()) {
                Ok(raw) => McpManager::with_raw_servers(&cfg.config, raw),
                Err(_) => McpManager::from_config(&cfg.config),
            };
            let tier = ag
                .meta
                .tier
                .as_deref()
                .and_then(Tier::parse)
                .unwrap_or(Tier::Primary);
            let messages = vec![
                ChatMessage::system(ag.system_prompt.clone()),
                ChatMessage::user(job.prompt.clone()),
            ];
            match state
                .router
                .chat_with_mcp(
                    AgenticChatRequest {
                        agent_id: Some(ag.name.clone()),
                        run_id: Some(format!("Cron #{}", started_at % 10000)),
                        project_name: Some("Scheduled Jobs".into()),
                        tier,
                        model: ag.meta.model.clone(),
                        temperature: ag.meta.temperature,
                        messages,
                        mcp_servers: ag.meta.mcp_servers.clone(),
                        tool_permissions: ag.meta.tool_permissions.clone(),
                        max_tool_calls: ag.meta.max_tool_calls.unwrap_or(8),
                        execution_budget_usd: ag.meta.execution_budget_usd,
                        background: true,
                    },
                    &mcp,
                )
                .await
            {
                Ok(resp) => {
                    pending_created = resp.pending_approvals;
                    summary = resp
                        .status_message
                        .unwrap_or_else(|| "Completed scheduled MCP run".into());
                    if !pending_created.is_empty() {
                        status = "awaiting_approval".into();
                    }
                }
                Err(err) => {
                    status = "failed".into();
                    summary = err_str(err);
                }
            }
        } else {
            let synth = run_native_synthetic_test(NativeSyntheticTestRequest {
                agent_name: ag.name.clone(),
                prompt: job.prompt.clone(),
                preferred_currency: ag.meta.preferred_currency.clone(),
                mcp_servers: ag.meta.mcp_servers.clone(),
                tool_permissions: ag.meta.tool_permissions.clone(),
                max_tool_calls: ag.meta.max_tool_calls,
                execution_budget_usd: ag.meta.execution_budget_usd,
            })
            .await;
            if synth.passed {
                summary = format!(
                    "{} ({:.2} {}/mo)",
                    synth.status_message, synth.total_monthly_thb, synth.currency
                );
            } else {
                status = "failed".into();
                summary = synth.status_message;
            }
        }
    } else {
        status = "failed".into();
        summary = format!("Agent `{}` not found in registry", job.agent_id);
    }

    let finished_at = now_unix();
    let run = {
        let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
        let r = record_job_run(
            &db,
            &job.id,
            &job.agent_id,
            &job.cron,
            &status,
            &summary,
            started_at,
            finished_at,
        )
        .map_err(err_str)?;
        let _ = record_activity(
            &db,
            "scheduled_run",
            &job.agent_id,
            &job.label,
            &summary,
            &status,
        );
        r
    };

    for approval in &pending_created {
        let _ = app.emit("approval:created", approval);
    }
    let _ = app.emit("activity:updated", ());

    if status == "failed" {
        dispatch_os_notification(
            app,
            &cfg.config.notifications,
            NotificationEventKind::AgentFailed,
            true,
            &format!("Scheduled job failed · {}", job.label),
            &summary,
        );
    } else if !pending_created.is_empty() {
        dispatch_os_notification(
            app,
            &cfg.config.notifications,
            NotificationEventKind::ApprovalRequired,
            true,
            &format!("Approval required · {}", job.label),
            &summary,
        );
    } else {
        dispatch_os_notification(
            app,
            &cfg.config.notifications,
            NotificationEventKind::AgentCompleted,
            false,
            &format!("Completed · {}", job.label),
            &summary,
        );
    }

    Ok(run)
}

#[tauri::command]
pub fn get_notifications_config(
    state: State<'_, AppState>,
) -> Result<NotificationsConfig, String> {
    let cfg = Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
    Ok(cfg.config.notifications)
}

#[tauri::command]
pub fn update_notifications_config(
    state: State<'_, AppState>,
    input: NotificationsConfig,
) -> Result<NotificationsConfig, String> {
    let updated =
        update_notifications_in_file(&state.config.paths.config_file(), &input).map_err(err_str)?;
    Ok(updated.notifications)
}

#[tauri::command]
pub fn send_test_notification(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<NotificationTestResult, String> {
    let cfg = Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
    let notif_cfg = &cfg.config.notifications;
    let now = chrono::Local::now();
    let in_quiet = is_within_quiet_hours(&notif_cfg.quiet_hours, now.hour(), now.minute());

    if !notif_cfg.desktop_enabled {
        return Ok(NotificationTestResult {
            delivered: false,
            suppressed_by_quiet_hours: false,
            message: "Desktop notifications are disabled in settings.".into(),
        });
    }

    if in_quiet && !notif_cfg.quiet_hours.urgent_override {
        return Ok(NotificationTestResult {
            delivered: false,
            suppressed_by_quiet_hours: true,
            message: format!(
                "Suppressed by Quiet Hours ({}–{}).",
                notif_cfg.quiet_hours.start, notif_cfg.quiet_hours.end
            ),
        });
    }

    let body = format_notification_body(
        notif_cfg,
        "Test alert from NEXUS Proactive Engine · Subscriptions summary ready.",
    );
    app.notification()
        .builder()
        .title("NEXUS · Test Notification")
        .body(body)
        .show()
        .map_err(err_str)?;

    {
        let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
        let _ = record_activity(
            &db,
            "notification",
            "nexus",
            "Sent test OS notification",
            "Verified tauri-plugin-notification delivery",
            "ok",
        );
    }
    let _ = app.emit("activity:updated", ());

    Ok(NotificationTestResult {
        delivered: true,
        suppressed_by_quiet_hours: false,
        message: if in_quiet {
            "Delivered via Urgent Override during Quiet Hours.".into()
        } else {
            "Test OS notification dispatched.".into()
        },
    })
}

#[tauri::command]
pub fn get_overview_summary(state: State<'_, AppState>) -> Result<OverviewSummary, String> {
    let cfg = Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
    let (reg, _) = AgentRegistry::load_dir(&cfg.paths.agents_dir()).map_err(err_str)?;
    let agents: Vec<Agent> = reg.list().cloned().collect();

    let db = state.db.lock().unwrap_or_else(|e| e.into_inner());
    let tasks_today = tasks_today_count(&db).map_err(err_str)?;
    let pending_items = db_list_approvals(&db, Some("pending")).map_err(err_str)?;
    let pending_approvals = pending_items.len();
    let scheduled_jobs = list_scheduled_job_views(&db, &cfg.config, &agents).map_err(err_str)?;
    let recent = recent_activity(&db, 12).map_err(err_str)?;
    let agents_working = agents.iter().filter(|a| a.is_enabled()).count();

    Ok(OverviewSummary {
        tasks_today,
        agents_working,
        pending_approvals,
        scheduled_jobs,
        recent_activity: recent,
        pending_approval_items: pending_items,
    })
}

#[tauri::command]
pub async fn run_scheduled_job_now(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
) -> Result<JobRunRecord, String> {
    let cfg = Config::load(state.config.paths.clone()).unwrap_or_else(|_| state.config.clone());
    let (reg, _) = AgentRegistry::load_dir(&cfg.paths.agents_dir()).map_err(err_str)?;
    let agents: Vec<Agent> = reg.list().cloned().collect();
    let jobs = collect_scheduled_jobs(&cfg.config, &agents);
    let job = jobs
        .into_iter()
        .find(|j| j.id == job_id.trim())
        .ok_or_else(|| format!("scheduled job `{job_id}` not found"))?;
    execute_scheduled_job(&app, job).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn temporary_chat_skips_database_persistence() {
        let db = Mutex::new(Database::open_in_memory().unwrap());

        maybe_store_message(
            &db,
            true,
            PendingMessage {
                conversation_id: "conv-temp",
                role: "user",
                content: "secret ephemeral message",
                model: None,
                agent: None,
                cost_usd: 0.0,
            },
        );
        assert_eq!(db.lock().unwrap().message_count().unwrap(), 0);

        maybe_store_message(
            &db,
            false,
            PendingMessage {
                conversation_id: "conv-saved",
                role: "user",
                content: "persisted message",
                model: None,
                agent: Some("pixel-gen-style"),
                cost_usd: 0.0,
            },
        );
        assert_eq!(db.lock().unwrap().message_count().unwrap(), 1);
    }

    #[test]
    fn agent_summary_resolves_retired_image_model() {
        let agent = Agent {
            name: "pixel-gen-style".into(),
            meta: AgentFrontmatter {
                image_model: Some("openai/gpt-image-1".into()),
                archetype: Some(AgentArchetype::Generative),
                ..Default::default()
            },
            system_prompt: String::new(),
            source: PathBuf::from("pixel-gen-style.md"),
        };

        let summary = AgentSummary::from_agent(&agent, &NexusConfig::default());
        assert_eq!(
            summary.image_model.as_deref(),
            Some("openai/gpt-image-2.5-sunburst")
        );
    }
}
