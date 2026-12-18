//! Multi-provider router: OpenAI + Gemini chat and image generation, with
//! budget-aware auto-downgrade, failover on 429/5xx, and usage logging.
//!
//! Selection rules (per provider monthly budget, see [`crate::db::BudgetLevel`]):
//! - `Downgrade` (≥75%): `planning` → `primary`.
//! - `Pause` (≥90%): background requests are rejected; `planning`/`primary` → `triage`.
//! - `Exhausted` (≥100%): route directly to the `fallback` model (if its provider has budget).
//!
//! On a retryable failure (HTTP 429, 5xx, network) the request is retried once on the
//! fallback model (`fallback` for chat, `imageFallback` for images).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::approvals::{
    ApprovalRecord, NewApproval, build_approval_payload, classify_tool_approval, create_approval,
    record_audit_log,
};
use crate::config::{
    BudgetConfig, Config, KeySource, ModelTiers, NexusConfig, ResolvedConfig, ToolPermission,
};
use crate::db::{BudgetLevel, Database, DbError};
use crate::mcp::McpManager;
pub use crate::mcp::{SourceCitation, ToolCallTrace};
use crate::redact::{mask_key_prefix, redact};

/// Pure resolver that maps configured `routing.modelAliases` (e.g.
/// `openai/gpt-image-1` -> `openai/gpt-image-2.5-sunburst`) without side effects.
pub fn resolve_model_id<'a>(config: &'a ResolvedConfig, raw_model: &'a str) -> &'a str {
    config
        .routing
        .model_aliases
        .get(raw_model)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_model)
}

/// Resolves model aliases from `config.routing.modelAliases` and logs a warning
/// when an alias is applied so pre-existing local configs and agent markdown files keep working.
fn normalize_model_id<'a>(config: &'a ResolvedConfig, raw_model: &'a str) -> &'a str {
    let resolved = resolve_model_id(config, raw_model);
    if resolved != raw_model {
        tracing::warn!(
            from = raw_model,
            to = resolved,
            "remapping aliased model"
        );
    }
    resolved
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tier {
    Triage,
    Primary,
    Planning,
    Multimodal,
    ImageGen,
    Fallback,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Triage => "triage",
            Tier::Primary => "primary",
            Tier::Planning => "planning",
            Tier::Multimodal => "multimodal",
            Tier::ImageGen => "imageGen",
            Tier::Fallback => "fallback",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "triage" => Tier::Triage,
            "primary" => Tier::Primary,
            "planning" => Tier::Planning,
            "multimodal" => Tier::Multimodal,
            "imageGen" | "image_gen" => Tier::ImageGen,
            "fallback" => Tier::Fallback,
            _ => return None,
        })
    }

    pub fn model(self, m: &ModelTiers) -> &str {
        match self {
            Tier::Triage => &m.triage,
            Tier::Primary => &m.primary,
            Tier::Planning => &m.planning,
            Tier::Multimodal => &m.multimodal,
            Tier::ImageGen => &m.image_gen,
            Tier::Fallback => &m.fallback,
        }
    }

    /// Applies the budget downgrade policy.
    fn downgraded(self, level: BudgetLevel) -> Self {
        match (level, self) {
            (BudgetLevel::Downgrade, Tier::Planning) => Tier::Primary,
            (BudgetLevel::Pause | BudgetLevel::Exhausted, Tier::Planning | Tier::Primary) => {
                Tier::Triage
            }
            _ => self,
        }
    }
}

/// `provider/model`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRef {
    pub provider: String,
    pub model: String,
}

impl ModelRef {
    pub fn parse(s: &str) -> Result<Self, RouterError> {
        match s.split_once('/') {
            Some((p, m)) if !p.is_empty() && !m.is_empty() => Ok(Self {
                provider: p.to_string(),
                model: m.to_string(),
            }),
            _ => Err(RouterError::InvalidModel(s.to_string())),
        }
    }
}

impl std::fmt::Display for ModelRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.provider, self.model)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

impl ChatMessage {
    pub fn system(c: impl Into<String>) -> Self {
        Self {
            role: Role::System,
            content: c.into(),
        }
    }
    pub fn user(c: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: c.into(),
        }
    }
    pub fn assistant(c: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: c.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub tier: Tier,
    /// System messages first (static content on top maximises prompt-cache hits).
    pub messages: Vec<ChatMessage>,
    /// Explicit `provider/model` overriding the tier (no tier downgrade applies).
    pub model: Option<String>,
    /// Background/proactive job: rejected when the provider is at the pause threshold.
    pub background: bool,
}

impl ChatRequest {
    pub fn new(tier: Tier, messages: Vec<ChatMessage>) -> Self {
        Self {
            tier,
            messages,
            model: None,
            background: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatResponse {
    pub content: String,
    /// Model that actually answered (`provider/model`).
    pub model: String,
    pub requested_tier: Tier,
    pub tier: Tier,
    pub usage: Usage,
    pub cost_usd: f64,
    pub fell_back: bool,
}

#[derive(Debug, Clone)]
pub struct ImageRequest {
    pub prompt: String,
    pub model: Option<String>,
    /// e.g. `1024x1024` (OpenAI only).
    pub size: Option<String>,
    pub background: bool,
}

impl ImageRequest {
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            model: None,
            size: None,
            background: false,
        }
    }
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageResponse {
    #[serde(skip)]
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub model: String,
    pub revised_prompt: Option<String>,
    pub cost_usd: f64,
    pub fell_back: bool,
}

impl std::fmt::Debug for ImageResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageResponse")
            .field("bytes", &format_args!("<{} bytes>", self.bytes.len()))
            .field("mime_type", &self.mime_type)
            .field("model", &self.model)
            .field("revised_prompt", &self.revised_prompt)
            .field("cost_usd", &self.cost_usd)
            .field("fell_back", &self.fell_back)
            .finish()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RouterError {
    #[error("invalid model reference `{0}` (expected `provider/model`)")]
    InvalidModel(String),
    #[error("unsupported provider `{0}`")]
    UnsupportedProvider(String),
    #[error("no API key configured for provider `{0}`")]
    MissingApiKey(String),
    #[error("{provider} budget is at the pause threshold; background request rejected")]
    BudgetPaused { provider: String },
    #[error("monthly budget exhausted for `{provider}` and no fallback is available")]
    BudgetExhausted { provider: String },
    #[error("{model} returned HTTP {status}: {body}")]
    Http {
        model: String,
        status: u16,
        body: String,
    },
    #[error("network error calling {model}: {message}")]
    Network { model: String, message: String },
    #[error("unexpected response from {model}: {message}")]
    InvalidResponse { model: String, message: String },
    #[error("agent exceeded max tool calls limit ({limit})")]
    MaxToolCallsExceeded { limit: u32 },
    #[error("agent exceeded per-run execution budget (${spent_usd:.4} > ${limit_usd:.4})")]
    ExecutionBudgetExceeded { spent_usd: f64, limit_usd: f64 },
    #[error("MCP tool error: {0}")]
    Mcp(#[from] crate::mcp::McpError),
    #[error(transparent)]
    Db(#[from] DbError),
}

/// Request for a Native Agent run with MCP tool calling and execution limits.
#[derive(Debug, Clone)]
pub struct AgenticChatRequest {
    pub agent_id: Option<String>,
    pub run_id: Option<String>,
    pub project_name: Option<String>,
    pub tier: Tier,
    pub model: Option<String>,
    pub temperature: Option<f32>,
    /// System messages first (static content on top maximises prompt-cache hits).
    pub messages: Vec<ChatMessage>,
    pub mcp_servers: Vec<String>,
    pub tool_permissions: BTreeMap<String, ToolPermission>,
    pub max_tool_calls: u32,
    pub execution_budget_usd: Option<f64>,
    pub background: bool,
}

/// Response from [`Router::chat_with_mcp`], including accumulated usage, traces, and citations.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticChatResponse {
    pub content: String,
    pub model: String,
    pub requested_tier: Tier,
    pub tier: Tier,
    pub usage: Usage,
    pub cost_usd: f64,
    pub fell_back: bool,
    pub tool_calls: Vec<ToolCallTrace>,
    pub citations: Vec<SourceCitation>,
    pub status_message: Option<String>,
    pub pending_approvals: Vec<ApprovalRecord>,
}

impl RouterError {
    /// 429, 5xx and network failures are worth retrying on another provider.
    pub fn is_retryable(&self) -> bool {
        match self {
            RouterError::Http { status, .. } => *status == 429 || *status >= 500,
            RouterError::Network { .. } => true,
            _ => false,
        }
    }
}

fn clean(s: &str, limit: usize) -> String {
    let r = redact(s);
    let mut out: String = r.chars().take(limit).collect();
    if r.chars().count() > limit {
        out.push('…');
    }
    out
}

// ---------------------------------------------------------------------------
// Router
// ---------------------------------------------------------------------------

enum ToolTurnOutcome {
    Text(String, Usage),
    ToolCalls {
        assistant_msg: Value,
        calls: Vec<(String, String, Value)>,
        usage: Usage,
    },
}

pub struct Router {
    http: reqwest::Client,
    config: NexusConfig,
    keys: BTreeMap<String, String>,
    db: Arc<Mutex<Database>>,
}

impl std::fmt::Debug for Router {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Router")
            .field("providers", &self.keys.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl Router {
    /// Builds a router from loaded config, resolving keys (Env > auth.json > config.jsonc).
    pub fn from_config(cfg: &Config, db: Arc<Mutex<Database>>) -> Result<Self, RouterError> {
        let mut providers: Vec<String> = cfg.config.providers.keys().cloned().collect();
        providers.extend(["openai".to_string(), "gemini".to_string()]);
        let keys = providers
            .into_iter()
            .filter_map(|p| cfg.resolve_api_key(&p).map(|k| (p, k.value)))
            .collect();
        Self::new(cfg.config.clone(), keys, db)
    }

    pub fn new(
        config: NexusConfig,
        keys: BTreeMap<String, String>,
        db: Arc<Mutex<Database>>,
    ) -> Result<Self, RouterError> {
        let error_body_limit = config.runtime.error_body_limit;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(180))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| RouterError::Network {
                model: "-".into(),
                message: clean(&e.to_string(), error_body_limit),
            })?;
        Ok(Self::with_http_client(http, config, keys, db))
    }

    pub fn with_http_client(
        http: reqwest::Client,
        config: NexusConfig,
        keys: BTreeMap<String, String>,
        db: Arc<Mutex<Database>>,
    ) -> Self {
        Self {
            http,
            config,
            keys,
            db,
        }
    }

    pub fn models(&self) -> &ModelTiers {
        &self.config.models
    }

    fn budget(&self) -> &BudgetConfig {
        &self.config.budget
    }

    fn db(&self) -> MutexGuard<'_, Database> {
        // A poisoned lock only means another thread panicked mid-call; the
        // SQLite connection itself is still consistent.
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn level(&self, provider: &str) -> Result<BudgetLevel, RouterError> {
        Ok(self.db().budget_status(provider, self.budget())?.level)
    }

    fn base_url(&self, provider: &str) -> Result<String, RouterError> {
        let url = self
            .config
            .provider_base_url(provider)
            .ok_or_else(|| RouterError::UnsupportedProvider(provider.to_string()))?;
        Ok(url.trim_end_matches('/').to_string())
    }

    fn key(&self, provider: &str) -> Result<&str, RouterError> {
        self.keys
            .get(provider)
            .map(String::as_str)
            .filter(|k| !k.is_empty())
            .ok_or_else(|| RouterError::MissingApiKey(provider.to_string()))
    }

    /// Picks the effective tier + model after budget policy. Returns
    /// `(tier, model)` where `tier == Fallback` means budget forced a failover.
    fn select(
        &self,
        tier: Tier,
        override_model: Option<&str>,
        fallback_model: &str,
        background: bool,
    ) -> Result<(Tier, ModelRef), RouterError> {
        let raw_initial = override_model.unwrap_or_else(|| tier.model(&self.config.models));
        let initial = ModelRef::parse(normalize_model_id(&self.config, raw_initial))?;
        let level = self.level(&initial.provider)?;
        if background && level >= BudgetLevel::Pause {
            return Err(RouterError::BudgetPaused {
                provider: initial.provider,
            });
        }
        let (tier, model) = match override_model {
            Some(_) => (tier, initial),
            None => {
                let t = tier.downgraded(level);
                let resolved = normalize_model_id(&self.config, t.model(&self.config.models));
                (t, ModelRef::parse(resolved)?)
            }
        };
        if self.level(&model.provider)? < BudgetLevel::Exhausted {
            return Ok((tier, model));
        }
        let fb = ModelRef::parse(normalize_model_id(&self.config, fallback_model))?;
        if fb != model && self.level(&fb.provider)? < BudgetLevel::Exhausted {
            tracing::info!(from = %model, to = %fb, "budget exhausted; routing to fallback");
            return Ok((Tier::Fallback, fb));
        }
        Err(RouterError::BudgetExhausted {
            provider: model.provider,
        })
    }

    /// Fallback candidate if `err` is retryable and the fallback differs and has budget.
    fn fallback_for(
        &self,
        err: &RouterError,
        used: &ModelRef,
        fallback_model: &str,
    ) -> Option<ModelRef> {
        if !err.is_retryable() {
            return None;
        }
        let fb = ModelRef::parse(resolve_model_id(&self.config, fallback_model)).ok()?;
        let has_budget = self
            .level(&fb.provider)
            .map(|l| l < BudgetLevel::Exhausted)
            .unwrap_or(false);
        (fb != *used && has_budget).then_some(fb)
    }

    // --- chat ---------------------------------------------------------------

    pub async fn chat(&self, req: ChatRequest) -> Result<ChatResponse, RouterError> {
        let fallback = self.config.models.fallback.clone();
        let (tier, model) =
            self.select(req.tier, req.model.as_deref(), &fallback, req.background)?;
        let mut fell_back = tier == Tier::Fallback;
        let (model, tier, (content, usage)) = match self.chat_once(&model, &req.messages).await {
            Ok(out) => (model, tier, out),
            Err(err) => match self.fallback_for(&err, &model, &fallback) {
                Some(fb) => {
                    tracing::warn!(error = %err, from = %model, to = %fb, "chat failed; falling back");
                    fell_back = true;
                    let out = self.chat_once(&fb, &req.messages).await?;
                    (fb, Tier::Fallback, out)
                }
                None => return Err(err),
            },
        };
        let rec = self.db().record_usage_with_cache(
            &model.to_string(),
            tier.as_str(),
            "chat",
            usage.input_tokens,
            usage.cached_tokens,
            usage.output_tokens,
            0,
        )?;
        Ok(ChatResponse {
            content,
            model: model.to_string(),
            requested_tier: req.tier,
            tier,
            usage,
            cost_usd: rec.cost_usd,
            fell_back,
        })
    }

    /// Runs an agentic tool-calling loop with connected MCP servers, enforcing
    /// `max_tool_calls` and `execution_budget_usd` while logging each turn to SQLite.
    pub async fn chat_with_mcp(
        &self,
        req: AgenticChatRequest,
        mcp: &McpManager,
    ) -> Result<AgenticChatResponse, RouterError> {
        let fallback = self.config.models.fallback.clone();
        let (tier, model) =
            self.select(req.tier, req.model.as_deref(), &fallback, req.background)?;

        // Discover tools from configured MCP servers and build a sanitized function table.
        struct ToolBinding {
            server_id: String,
            tool_name: String,
            description: String,
            input_schema: Value,
            permission: ToolPermission,
        }

        let mut bindings: BTreeMap<String, ToolBinding> = BTreeMap::new();
        for server_id in &req.mcp_servers {
            let tools = match mcp.list_tools(server_id).await {
                Ok(t) => t,
                Err(err) => {
                    tracing::warn!(server = %server_id, error = %err, "skipping unavailable MCP server");
                    continue;
                }
            };
            for tool in tools {
                let scoped_key = format!("{server_id}:{}", tool.name);
                let permission = req
                    .tool_permissions
                    .get(&scoped_key)
                    .or_else(|| req.tool_permissions.get(&tool.name))
                    .copied()
                    .unwrap_or(tool.permission);
                let fn_name = format!(
                    "{}__{}",
                    server_id.replace('-', "_"),
                    tool.name.replace('-', "_")
                );
                bindings.insert(
                    fn_name,
                    ToolBinding {
                        server_id: server_id.clone(),
                        tool_name: tool.name,
                        description: tool.description,
                        input_schema: tool.input_schema,
                        permission,
                    },
                );
            }
        }

        let openai_tools: Vec<Value> = bindings
            .iter()
            .map(|(fn_name, b)| {
                json!({
                    "type": "function",
                    "function": {
                        "name": fn_name,
                        "description": format!("[{}:{} | policy: {}] {}", b.server_id, b.tool_name, b.permission.as_str(), b.description),
                        "parameters": b.input_schema,
                    }
                })
            })
            .collect();

        let gemini_decls: Vec<Value> = bindings
            .iter()
            .map(|(fn_name, b)| {
                json!({
                    "name": fn_name,
                    "description": format!("[{}:{} | policy: {}] {}", b.server_id, b.tool_name, b.permission.as_str(), b.description),
                    "parameters": b.input_schema,
                })
            })
            .collect();

        let mut active_model = model;
        let mut active_tier = tier;
        let mut fell_back = tier == Tier::Fallback;

        let mut openai_messages: Vec<Value> = req
            .messages
            .iter()
            .map(|m| json!({ "role": m.role, "content": m.content }))
            .collect();
        let system_prompt: Vec<String> = req
            .messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.content.clone())
            .collect();
        let mut gemini_contents: Vec<Value> = req
            .messages
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| {
                let role = if m.role == Role::Assistant {
                    "model"
                } else {
                    "user"
                };
                json!({ "role": role, "parts": [{ "text": m.content }] })
            })
            .collect();

        let mut total_usage = Usage::default();
        let mut total_cost_usd = 0.0_f64;
        let mut tool_calls_executed: u32 = 0;
        let mut traces: Vec<ToolCallTrace> = Vec::new();
        let mut citations_by_server: BTreeMap<String, SourceCitation> = BTreeMap::new();
        let run_id = req
            .run_id
            .clone()
            .unwrap_or_else(|| format!("Run #{:04}", crate::db::now_unix() % 10000));
        let agent_id = req
            .agent_id
            .clone()
            .unwrap_or_else(|| "native-agent".to_string());
        let project_name = req
            .project_name
            .clone()
            .unwrap_or_else(|| "Personal Workspace".to_string());

        let max_turns = req.max_tool_calls.saturating_add(4);
        for turn in 0..max_turns {
            let step_res = match active_model.provider.as_str() {
                "openai" => {
                    self.openai_tool_turn(
                        &active_model,
                        &openai_messages,
                        &openai_tools,
                        req.temperature,
                    )
                    .await
                }
                "gemini" => {
                    self.gemini_tool_turn(
                        &active_model,
                        &system_prompt,
                        &gemini_contents,
                        &gemini_decls,
                        req.temperature,
                    )
                    .await
                }
                other => Err(RouterError::UnsupportedProvider(other.to_string())),
            };

            let turn_out = match step_res {
                Ok(out) => out,
                Err(err) if turn == 0 => match self.fallback_for(&err, &active_model, &fallback) {
                    Some(fb) => {
                        tracing::warn!(error = %err, from = %active_model, to = %fb, "agentic chat failed; falling back");
                        active_model = fb;
                        active_tier = Tier::Fallback;
                        fell_back = true;
                        match active_model.provider.as_str() {
                            "openai" => {
                                self.openai_tool_turn(
                                    &active_model,
                                    &openai_messages,
                                    &openai_tools,
                                    req.temperature,
                                )
                                .await?
                            }
                            "gemini" => {
                                self.gemini_tool_turn(
                                    &active_model,
                                    &system_prompt,
                                    &gemini_contents,
                                    &gemini_decls,
                                    req.temperature,
                                )
                                .await?
                            }
                            other => return Err(RouterError::UnsupportedProvider(other.to_string())),
                        }
                    }
                    None => return Err(err),
                },
                Err(err) => return Err(err),
            };

            let (usage, maybe_calls, maybe_assistant_msg, maybe_text) = match turn_out {
                ToolTurnOutcome::Text(text, u) => (u, None, None, Some(text)),
                ToolTurnOutcome::ToolCalls {
                    assistant_msg,
                    calls,
                    usage,
                } => (usage, Some(calls), Some(assistant_msg), None),
            };

            let rec = self.db().record_usage_with_cache(
                &active_model.to_string(),
                active_tier.as_str(),
                "chat",
                usage.input_tokens,
                usage.cached_tokens,
                usage.output_tokens,
                0,
            )?;
            total_usage.input_tokens += usage.input_tokens;
            total_usage.cached_tokens += usage.cached_tokens;
            total_usage.output_tokens += usage.output_tokens;
            total_cost_usd += rec.cost_usd;

            if let Some(limit) = req.execution_budget_usd
                && total_cost_usd > limit
            {
                return Err(RouterError::ExecutionBudgetExceeded {
                    spent_usd: total_cost_usd,
                    limit_usd: limit,
                });
            }

            if let Some(text) = maybe_text {
                let citations: Vec<SourceCitation> = citations_by_server.into_values().collect();
                let status_message = if let Some(gmail_cit) =
                    citations.iter().find(|c| c.server_id == "gmail")
                {
                    Some(format!(
                        "Analyzing authorized Gmail receipts · {} sources",
                        gmail_cit.count
                    ))
                } else if !traces.is_empty() {
                    Some(format!("Executed {} MCP tool call(s)", traces.len()))
                } else {
                    None
                };

                return Ok(AgenticChatResponse {
                    content: text,
                    model: active_model.to_string(),
                    requested_tier: req.tier,
                    tier: active_tier,
                    usage: total_usage,
                    cost_usd: total_cost_usd,
                    fell_back,
                    tool_calls: traces,
                    citations,
                    status_message,
                    pending_approvals: Vec::new(),
                });
            }

            let calls = maybe_calls.unwrap_or_default();
            if let Some(assistant_msg) = maybe_assistant_msg {
                if active_model.provider == "openai" {
                    openai_messages.push(assistant_msg);
                } else {
                    gemini_contents.push(assistant_msg);
                }
            }

            let mut gemini_response_parts = Vec::new();
            let mut pending_approvals_created: Vec<ApprovalRecord> = Vec::new();
            for (call_id, fn_name, args) in calls {
                tool_calls_executed += 1;
                if tool_calls_executed > req.max_tool_calls {
                    return Err(RouterError::MaxToolCallsExceeded {
                        limit: req.max_tool_calls,
                    });
                }

                let tool_payload = if let Some(binding) = bindings.get(&fn_name) {
                    match binding.permission {
                        ToolPermission::Deny => {
                            traces.push(ToolCallTrace {
                                server_id: binding.server_id.clone(),
                                tool_name: binding.tool_name.clone(),
                                status: "denied".into(),
                                source_count: None,
                                summary: "Blocked by deny policy".into(),
                            });
                            json!({
                                "error": "permission_denied",
                                "message": format!("Tool `{}` on `{}` is denied by policy.", binding.tool_name, binding.server_id)
                            })
                        }
                        ToolPermission::Ask => {
                            let (action_label, destination, risk_level) = classify_tool_approval(
                                &binding.server_id,
                                &binding.tool_name,
                                &args,
                            );
                            let payload_json = build_approval_payload(
                                &binding.server_id,
                                &binding.tool_name,
                                &args,
                            );
                            let approval = {
                                let db = self.db();
                                let rec = create_approval(
                                    &db,
                                    NewApproval {
                                        run_id: run_id.clone(),
                                        agent_id: agent_id.clone(),
                                        project_name: project_name.clone(),
                                        server_id: binding.server_id.clone(),
                                        tool_name: binding.tool_name.clone(),
                                        action_label: action_label.clone(),
                                        destination: destination.clone(),
                                        risk_level,
                                        payload_json,
                                    },
                                )?;
                                let action_key =
                                    format!("{}:{}", binding.server_id, binding.tool_name);
                                record_audit_log(
                                    &db,
                                    Some(rec.id),
                                    &agent_id,
                                    &action_key,
                                    "awaiting_approval",
                                    &format!("Queued approval #{} for {destination}", rec.id),
                                )?;
                                rec
                            };
                            traces.push(ToolCallTrace {
                                server_id: binding.server_id.clone(),
                                tool_name: binding.tool_name.clone(),
                                status: "approval_required".into(),
                                source_count: None,
                                summary: format!("Paused — queued Approval #{}", approval.id),
                            });
                            pending_approvals_created.push(approval);
                            json!({
                                "error": "approval_required",
                                "message": format!("Tool `{}` on `{}` requires user approval before execution.", binding.tool_name, binding.server_id)
                            })
                        }
                        ToolPermission::Allow => {
                            match mcp
                                .call_tool(&binding.server_id, &binding.tool_name, args, false)
                                .await
                            {
                                Ok(res) => {
                                    let count = res
                                        .structured
                                        .as_ref()
                                        .and_then(|s| s.get("count"))
                                        .and_then(Value::as_u64)
                                        .map(|n| n as usize);
                                    if let Some(c) = count {
                                        let label = if binding.server_id == "gmail" {
                                            "Gmail receipts".to_string()
                                        } else {
                                            binding.server_id.clone()
                                        };
                                        citations_by_server.insert(
                                            binding.server_id.clone(),
                                            SourceCitation {
                                                label,
                                                count: c,
                                                server_id: binding.server_id.clone(),
                                            },
                                        );
                                    }
                                    traces.push(ToolCallTrace {
                                        server_id: binding.server_id.clone(),
                                        tool_name: binding.tool_name.clone(),
                                        status: if res.is_error { "error" } else { "ok" }.into(),
                                        source_count: count,
                                        summary: count
                                            .map(|c| format!("Returned {c} record(s)"))
                                            .unwrap_or_else(|| "Completed".into()),
                                    });
                                    res.structured
                                        .unwrap_or_else(|| json!({ "content": res.content }))
                                }
                                Err(err) => {
                                    let msg = err.to_string();
                                    traces.push(ToolCallTrace {
                                        server_id: binding.server_id.clone(),
                                        tool_name: binding.tool_name.clone(),
                                        status: "error".into(),
                                        source_count: None,
                                        summary: msg.clone(),
                                    });
                                    json!({ "error": "tool_execution_failed", "message": msg })
                                }
                            }
                        }
                    }
                } else {
                    json!({ "error": "unknown_tool", "message": format!("Unknown tool `{fn_name}`") })
                };

                if active_model.provider == "openai" {
                    openai_messages.push(json!({
                        "role": "tool",
                        "tool_call_id": call_id,
                        "content": tool_payload.to_string(),
                    }));
                } else {
                    gemini_response_parts.push(json!({
                        "functionResponse": {
                            "name": fn_name,
                            "response": { "result": tool_payload }
                        }
                    }));
                }
            }

            if !pending_approvals_created.is_empty() {
                let citations: Vec<SourceCitation> = citations_by_server.into_values().collect();
                let summary_lines: Vec<String> = pending_approvals_created
                    .iter()
                    .map(|a| format!("- **{}** (`{}:{}`) → {}", a.action_label, a.server_id, a.tool_name, a.destination))
                    .collect();
                let content = format!(
                    "Execution paused for Governed Autonomy review.\n\n**Awaiting approval:**\n{}",
                    summary_lines.join("\n")
                );
                let count = pending_approvals_created.len();
                return Ok(AgenticChatResponse {
                    content,
                    model: active_model.to_string(),
                    requested_tier: req.tier,
                    tier: active_tier,
                    usage: total_usage,
                    cost_usd: total_cost_usd,
                    fell_back,
                    tool_calls: traces,
                    citations,
                    status_message: Some(format!("Awaiting approval · {count} action(s) paused")),
                    pending_approvals: pending_approvals_created,
                });
            }

            if active_model.provider == "gemini" && !gemini_response_parts.is_empty() {
                gemini_contents.push(json!({
                    "role": "user",
                    "parts": gemini_response_parts,
                }));
            }
        }

        Err(RouterError::MaxToolCallsExceeded {
            limit: req.max_tool_calls,
        })
    }

    async fn chat_once(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        match model.provider.as_str() {
            "openai" => self.openai_chat(model, messages).await,
            "gemini" => self.gemini_chat(model, messages).await,
            other => Err(RouterError::UnsupportedProvider(other.to_string())),
        }
    }

    // --- images -------------------------------------------------------------

    pub async fn generate_image(&self, req: ImageRequest) -> Result<ImageResponse, RouterError> {
        let fallback = self.config.models.image_fallback.clone();
        let default_img = self.config.effective_image_gen().to_string();
        let effective_override = req.model.as_deref().unwrap_or(&default_img);
        let (tier, model) = self.select(
            Tier::ImageGen,
            Some(effective_override),
            &fallback,
            req.background,
        )?;
        let mut fell_back = tier == Tier::Fallback;
        let (model, mut out) = match self.image_once(&model, &req).await {
            Ok(out) => (model, out),
            Err(err) => match self.fallback_for(&err, &model, &fallback) {
                Some(fb) => {
                    tracing::warn!(error = %err, from = %model, to = %fb, "image generation failed; falling back");
                    fell_back = true;
                    let out = self.image_once(&fb, &req).await?;
                    (fb, out)
                }
                None => return Err(err),
            },
        };
        let tier_str = if fell_back {
            "imageFallback"
        } else {
            Tier::ImageGen.as_str()
        };
        let rec = self
            .db()
            .record_usage(&model.to_string(), tier_str, "image", 0, 0, 1)?;
        out.model = model.to_string();
        out.cost_usd = rec.cost_usd;
        out.fell_back = fell_back;
        Ok(out)
    }

    async fn image_once(
        &self,
        model: &ModelRef,
        req: &ImageRequest,
    ) -> Result<ImageResponse, RouterError> {
        match model.provider.as_str() {
            "openai" => self.openai_image(model, req).await,
            "gemini" => self.gemini_image(model, &req.prompt).await,
            other => Err(RouterError::UnsupportedProvider(other.to_string())),
        }
    }

    // --- HTTP plumbing --------------------------------------------------------

    async fn post_json(
        &self,
        model: &ModelRef,
        url: String,
        auth: (&str, String),
        body: &Value,
    ) -> Result<Value, RouterError> {
        let name = model.to_string();
        let limit = self.config.runtime.error_body_limit;
        let resp = self
            .http
            .post(&url)
            .header(auth.0, auth.1)
            .json(body)
            .send()
            .await
            .map_err(|e| RouterError::Network {
                model: name.clone(),
                message: clean(&e.to_string(), limit),
            })?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| RouterError::Network {
            model: name.clone(),
            message: clean(&e.to_string(), limit),
        })?;
        if !status.is_success() {
            return Err(RouterError::Http {
                model: name,
                status: status.as_u16(),
                body: clean(&text, limit),
            });
        }
        serde_json::from_str(&text).map_err(|e| RouterError::InvalidResponse {
            model: name,
            message: clean(&e.to_string(), limit),
        })
    }

    fn invalid(model: &ModelRef, msg: &str) -> RouterError {
        RouterError::InvalidResponse {
            model: model.to_string(),
            message: msg.to_string(),
        }
    }

    // --- OpenAI ----------------------------------------------------------------

    fn openai_auth(&self) -> Result<(&'static str, String), RouterError> {
        Ok(("authorization", format!("Bearer {}", self.key("openai")?)))
    }

    async fn openai_chat(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        let body = json!({ "model": model.model, "messages": messages });
        let url = format!("{}/chat/completions", self.base_url("openai")?);
        let v = self
            .post_json(model, url, self.openai_auth()?, &body)
            .await?;
        let content = v["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "missing choices[0].message.content"))?
            .to_string();
        let usage = Usage {
            input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            cached_tokens: v["usage"]["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        };
        Ok((content, usage))
    }

    async fn openai_tool_turn(
        &self,
        model: &ModelRef,
        messages: &[Value],
        tools: &[Value],
        temperature: Option<f32>,
    ) -> Result<ToolTurnOutcome, RouterError> {
        let mut body = json!({
            "model": model.model,
            "messages": messages,
        });
        if !tools.is_empty() {
            body["tools"] = Value::Array(tools.to_vec());
        }
        if let Some(temp) = temperature {
            body["temperature"] = json!(temp);
        }
        let url = format!("{}/chat/completions", self.base_url("openai")?);
        let v = self
            .post_json(model, url, self.openai_auth()?, &body)
            .await?;
        let usage = Usage {
            input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
            cached_tokens: v["usage"]["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        };
        let msg = &v["choices"][0]["message"];
        if let Some(tool_calls) = msg.get("tool_calls").and_then(Value::as_array)
            && !tool_calls.is_empty()
        {
            let mut parsed = Vec::with_capacity(tool_calls.len());
            for tc in tool_calls {
                let id = tc["id"].as_str().unwrap_or("call_0").to_string();
                let fn_name = tc["function"]["name"]
                    .as_str()
                    .ok_or_else(|| Self::invalid(model, "missing tool_calls[].function.name"))?
                    .to_string();
                let raw_args = tc["function"]["arguments"].as_str().unwrap_or("{}");
                let args: Value = serde_json::from_str(raw_args).unwrap_or_else(|_| json!({}));
                parsed.push((id, fn_name, args));
            }
            return Ok(ToolTurnOutcome::ToolCalls {
                assistant_msg: msg.clone(),
                calls: parsed,
                usage,
            });
        }
        let content = msg["content"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "missing choices[0].message.content"))?
            .to_string();
        Ok(ToolTurnOutcome::Text(content, usage))
    }

    async fn openai_image(
        &self,
        model: &ModelRef,
        req: &ImageRequest,
    ) -> Result<ImageResponse, RouterError> {
        let body = json!({
            "model": model.model,
            "prompt": req.prompt,
            "n": 1,
            "size": req.size.as_deref().unwrap_or("1024x1024"),
        });
        let url = format!("{}/images/generations", self.base_url("openai")?);
        let v = self
            .post_json(model, url, self.openai_auth()?, &body)
            .await?;
        let item = &v["data"][0];
        let b64 = item["b64_json"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "missing data[0].b64_json"))?;
        let bytes = decode_b64(model, b64)?;
        Ok(ImageResponse {
            bytes,
            mime_type: format!("image/{}", v["output_format"].as_str().unwrap_or("png")),
            model: model.to_string(),
            revised_prompt: item["revised_prompt"].as_str().map(str::to_string),
            cost_usd: 0.0,
            fell_back: false,
        })
    }

    // --- Gemini -----------------------------------------------------------------

    fn gemini_url(&self, model: &ModelRef) -> Result<String, RouterError> {
        Ok(format!(
            "{}/models/{}:generateContent",
            self.base_url("gemini")?,
            model.model
        ))
    }

    fn gemini_auth(&self) -> Result<(&'static str, String), RouterError> {
        Ok(("x-goog-api-key", self.key("gemini")?.to_string()))
    }

    async fn gemini_chat(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
    ) -> Result<(String, Usage), RouterError> {
        let system: Vec<&str> = messages
            .iter()
            .filter(|m| m.role == Role::System)
            .map(|m| m.content.as_str())
            .collect();
        let contents: Vec<Value> = messages
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| {
                let role = if m.role == Role::Assistant {
                    "model"
                } else {
                    "user"
                };
                json!({ "role": role, "parts": [{ "text": m.content }] })
            })
            .collect();
        let mut body = json!({ "contents": contents });
        if !system.is_empty() {
            body["systemInstruction"] = json!({ "parts": [{ "text": system.join("\n\n") }] });
        }
        let v = self
            .post_json(model, self.gemini_url(model)?, self.gemini_auth()?, &body)
            .await?;
        let parts = v["candidates"][0]["content"]["parts"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing candidates[0].content.parts"))?;
        let content: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
        let usage = Usage {
            input_tokens: v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            cached_tokens: v["usageMetadata"]["cachedContentTokenCount"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usageMetadata"]["candidatesTokenCount"]
                .as_u64()
                .unwrap_or(0),
        };
        Ok((content, usage))
    }

    async fn gemini_tool_turn(
        &self,
        model: &ModelRef,
        system: &[String],
        contents: &[Value],
        decls: &[Value],
        temperature: Option<f32>,
    ) -> Result<ToolTurnOutcome, RouterError> {
        let mut body = json!({ "contents": contents });
        if !system.is_empty() {
            body["systemInstruction"] = json!({ "parts": [{ "text": system.join("\n\n") }] });
        }
        if !decls.is_empty() {
            body["tools"] = json!([{ "functionDeclarations": decls }]);
        }
        if let Some(temp) = temperature {
            body["generationConfig"] = json!({ "temperature": temp });
        }
        let v = self
            .post_json(model, self.gemini_url(model)?, self.gemini_auth()?, &body)
            .await?;
        let usage = Usage {
            input_tokens: v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            cached_tokens: v["usageMetadata"]["cachedContentTokenCount"]
                .as_u64()
                .unwrap_or(0),
            output_tokens: v["usageMetadata"]["candidatesTokenCount"]
                .as_u64()
                .unwrap_or(0),
        };
        let content_obj = &v["candidates"][0]["content"];
        let parts = content_obj["parts"]
            .as_array()
            .ok_or_else(|| Self::invalid(model, "missing candidates[0].content.parts"))?;
        let fn_calls: Vec<(String, String, Value)> = parts
            .iter()
            .enumerate()
            .filter_map(|(idx, p)| {
                let fc = p.get("functionCall")?;
                let name = fc.get("name")?.as_str()?.to_string();
                let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                Some((format!("gemini_call_{idx}"), name, args))
            })
            .collect();
        if !fn_calls.is_empty() {
            return Ok(ToolTurnOutcome::ToolCalls {
                assistant_msg: content_obj.clone(),
                calls: fn_calls,
                usage,
            });
        }
        let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
        Ok(ToolTurnOutcome::Text(text, usage))
    }

    async fn gemini_image(
        &self,
        model: &ModelRef,
        prompt: &str,
    ) -> Result<ImageResponse, RouterError> {
        let body = json!({
            "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
            "generationConfig": { "responseModalities": ["TEXT", "IMAGE"] },
        });
        let v = self
            .post_json(model, self.gemini_url(model)?, self.gemini_auth()?, &body)
            .await?;
        let parts = v["candidates"][0]["content"]["parts"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let inline = parts
            .iter()
            .find_map(|p| p.get("inlineData").or_else(|| p.get("inline_data")))
            .ok_or_else(|| Self::invalid(model, "no inlineData image part in response"))?;
        let data = inline["data"]
            .as_str()
            .ok_or_else(|| Self::invalid(model, "inlineData.data missing"))?;
        let text: String = parts.iter().filter_map(|p| p["text"].as_str()).collect();
        Ok(ImageResponse {
            bytes: decode_b64(model, data)?,
            mime_type: inline["mimeType"]
                .as_str()
                .or(inline["mime_type"].as_str())
                .unwrap_or("image/png")
                .to_string(),
            model: model.to_string(),
            revised_prompt: (!text.is_empty()).then_some(text),
            cost_usd: 0.0,
            fell_back: false,
        })
    }
}

fn decode_b64(model: &ModelRef, data: &str) -> Result<Vec<u8>, RouterError> {
    base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|e| Router::invalid(model, &format!("invalid base64 image data: {e}")))
}

/// Saves a generated image under `dir` as `<stem>-<unix>.<ext>` and returns the path.
pub fn save_image_artifact(
    dir: &Path,
    image: &ImageResponse,
    stem: &str,
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let ext = match image.mime_type.as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        _ => "png",
    };
    let safe: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base = format!(
        "{}-{}",
        if safe.is_empty() { "image" } else { &safe },
        crate::db::now_unix()
    );
    let mut path = dir.join(format!("{base}.{ext}"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{base}-{n}.{ext}"));
        n += 1;
    }
    std::fs::write(&path, &image.bytes)?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Provider connection testing
// ---------------------------------------------------------------------------

/// Result of testing a provider's configured API key and endpoint connectivity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderTestResult {
    pub provider: String,
    pub ok: bool,
    pub status_code: Option<u16>,
    pub latency_ms: u64,
    pub key_source: Option<String>,
    pub masked_key: Option<String>,
    pub message: String,
}

/// Tests connectivity and authentication for `provider` (`openai` or `gemini`)
/// using the key resolved from `Env > auth.json > config.jsonc`.
pub async fn test_provider_connection(cfg: &Config, provider: &str) -> ProviderTestResult {
    let provider_id = provider.trim().to_ascii_lowercase();
    let http = match reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(10))
        .build()
    {
        Ok(client) => client,
        Err(err) => {
            return ProviderTestResult {
                provider: provider_id,
                ok: false,
                status_code: None,
                latency_ms: 0,
                key_source: None,
                masked_key: None,
                message: clean(&err.to_string(), cfg.config.runtime.error_body_limit),
            };
        }
    };
    test_provider_connection_with(&http, cfg, &provider_id, &|k| std::env::var(k).ok()).await
}

pub(crate) async fn test_provider_connection_with(
    http: &reqwest::Client,
    cfg: &Config,
    provider: &str,
    env: &impl Fn(&str) -> Option<String>,
) -> ProviderTestResult {
    let provider_id = provider.trim().to_ascii_lowercase();
    let resolved = cfg.resolve_api_key_with_env(&provider_id, env);
    let Some(resolved) = resolved else {
        return ProviderTestResult {
            provider: provider_id.clone(),
            ok: false,
            status_code: None,
            latency_ms: 0,
            key_source: None,
            masked_key: None,
            message: format!("No API key configured for {provider_id}"),
        };
    };

    let key_source = Some(
        match resolved.source {
            KeySource::Env => "Env",
            KeySource::AuthFile => "auth.json",
            KeySource::ConfigFile => "config.jsonc",
        }
        .to_string(),
    );
    let masked_key = Some(mask_key_prefix(&resolved.value));

    if !matches!(provider_id.as_str(), "openai" | "gemini") {
        return ProviderTestResult {
            provider: provider_id.clone(),
            ok: false,
            status_code: None,
            latency_ms: 0,
            key_source,
            masked_key,
            message: format!("Unsupported provider `{provider_id}`"),
        };
    }

    let Some(base_url) = cfg
        .config
        .provider_base_url(&provider_id)
        .map(|u| u.trim_end_matches('/'))
    else {
        return ProviderTestResult {
            provider: provider_id.clone(),
            ok: false,
            status_code: None,
            latency_ms: 0,
            key_source,
            masked_key,
            message: format!("Unsupported provider `{provider_id}`"),
        };
    };

    let (url, auth_header, auth_value) = match provider_id.as_str() {
        "openai" => (
            format!("{base_url}/models"),
            "authorization",
            format!("Bearer {}", resolved.value),
        ),
        "gemini" => (
            format!("{base_url}/models?pageSize=1"),
            "x-goog-api-key",
            resolved.value.clone(),
        ),
        _ => unreachable!(),
    };

    let started = Instant::now();
    let response = http.get(&url).header(auth_header, auth_value).send().await;
    let latency_ms = started.elapsed().as_millis() as u64;

    let limit = cfg.config.runtime.error_body_limit;
    match response {
        Ok(resp) => {
            let status = resp.status();
            let code = status.as_u16();
            if status.is_success() {
                ProviderTestResult {
                    provider: provider_id,
                    ok: true,
                    status_code: Some(code),
                    latency_ms,
                    key_source,
                    masked_key,
                    message: format!("Connected (HTTP {code})"),
                }
            } else {
                let body = resp.text().await.unwrap_or_default();
                let cleaned = clean(&body, limit);
                let message = if cleaned.is_empty() {
                    format!("HTTP {code}")
                } else {
                    format!("HTTP {code}: {cleaned}")
                };
                ProviderTestResult {
                    provider: provider_id,
                    ok: false,
                    status_code: Some(code),
                    latency_ms,
                    key_source,
                    masked_key,
                    message,
                }
            }
        }
        Err(err) => ProviderTestResult {
            provider: provider_id,
            ok: false,
            status_code: None,
            latency_ms,
            key_source,
            masked_key,
            message: clean(&err.to_string(), limit),
        },
    }
}

// ---------------------------------------------------------------------------
// Tests (mocked HTTP via wiremock)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProviderConfig;
    use crate::db::{UsageRecord, now_unix};
    use wiremock::matchers::{body_partial_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const OPENAI_KEY: &str = "sk-test-openai-key-123";
    const GEMINI_KEY: &str = "AIzaTestGeminiKey123";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake";

    struct Fixture {
        server: MockServer,
        router: Router,
        db: Arc<Mutex<Database>>,
    }

    fn test_http() -> reqwest::Client {
        reqwest::Client::builder().no_proxy().build().unwrap()
    }

    async fn fixture() -> Fixture {
        let server = MockServer::start().await;
        let mut config = NexusConfig::default();
        for p in ["openai", "gemini"] {
            config.providers.insert(
                p.into(),
                ProviderConfig {
                    api_key: None,
                    base_url: Some(server.uri()),
                },
            );
        }
        let keys = BTreeMap::from([
            ("openai".into(), OPENAI_KEY.into()),
            ("gemini".into(), GEMINI_KEY.into()),
        ]);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let router = Router::with_http_client(test_http(), config, keys, db.clone());
        Fixture { server, router, db }
    }

    fn spend(f: &Fixture, provider: &str, usd: f64) {
        f.db.lock()
            .unwrap()
            .insert_usage(&UsageRecord {
                ts: now_unix(),
                provider: provider.into(),
                model: format!("{provider}/seed"),
                tier: "primary".into(),
                kind: "chat".into(),
                input_tokens: 0,
                cached_tokens: 0,
                output_tokens: 0,
                images: 0,
                cost_usd: usd,
            })
            .unwrap();
    }

    fn openai_ok(model: &str, text: &str) -> Mock {
        openai_ok_with(model, text, json!({}))
    }

    fn openai_ok_with(model: &str, text: &str, extra: Value) -> Mock {
        Mock::given(method("POST"))
            .and(body_partial_json(extra))
            .and(path("/chat/completions"))
            .and(header(
                "authorization",
                format!("Bearer {OPENAI_KEY}").as_str(),
            ))
            .and(body_partial_json(json!({ "model": model })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{ "message": { "role": "assistant", "content": text } }],
                "usage": { "prompt_tokens": 1000, "completion_tokens": 200 }
            })))
    }

    fn gemini_ok(model: &str, text: &str) -> Mock {
        gemini_ok_with(model, text, json!({}))
    }

    fn gemini_ok_with(model: &str, text: &str, extra: Value) -> Mock {
        Mock::given(method("POST"))
            .and(body_partial_json(extra))
            .and(path(format!("/models/{model}:generateContent")))
            .and(header("x-goog-api-key", GEMINI_KEY))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "candidates": [{ "content": { "role": "model", "parts": [{ "text": text }] } }],
                "usageMetadata": { "promptTokenCount": 800, "candidatesTokenCount": 100 }
            })))
    }

    fn usage_rows(f: &Fixture) -> Vec<UsageRecord> {
        f.db.lock().unwrap().recent_usage(100).unwrap()
    }

    fn msgs() -> Vec<ChatMessage> {
        vec![
            ChatMessage::system("You are NEXUS."),
            ChatMessage::user("hi"),
        ]
    }

    #[tokio::test]
    async fn openai_chat_success_logs_usage() {
        let f = fixture().await;
        openai_ok_with(
            "gpt-6.1-terra",
            "hello!",
            json!({ "messages": [{ "role": "system", "content": "You are NEXUS." }] }),
        )
        .expect(1)
        .mount(&f.server)
        .await;
        let r = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap();
        assert_eq!(r.content, "hello!");
        assert_eq!(r.model, "openai/gpt-6.1-terra");
        assert_eq!((r.tier, r.fell_back), (Tier::Primary, false));
        assert_eq!(
            r.usage,
            Usage {
                input_tokens: 1000,
                cached_tokens: 0,
                output_tokens: 200
            }
        );
        // 1000 * 1.25/1M + 200 * 5/1M
        assert!((r.cost_usd - 0.00225).abs() < 1e-12);
        let rows = usage_rows(&f);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].provider.as_str(), rows[0].tier.as_str()),
            ("openai", "primary")
        );
    }

    #[tokio::test]
    async fn gemini_chat_maps_system_and_roles() {
        let f = fixture().await;
        gemini_ok_with(
            "gemini-2.5-flash-lite",
            "summary",
            json!({
                "systemInstruction": { "parts": [{ "text": "You are NEXUS." }] },
                "contents": [{ "role": "user", "parts": [{ "text": "hi" }] }, { "role": "model" }]
            }),
        )
        .expect(1)
        .mount(&f.server)
        .await;
        let mut m = msgs();
        m.push(ChatMessage::assistant("previous"));
        let r = f
            .router
            .chat(ChatRequest::new(Tier::Multimodal, m))
            .await
            .unwrap();
        assert_eq!(r.content, "summary");
        assert_eq!(r.model, "gemini/gemini-2.5-flash-lite");
        assert_eq!(r.usage.input_tokens, 800);
    }

    #[tokio::test]
    async fn falls_back_to_gemini_on_openai_429() {
        let f = fixture().await;
        Mock::given(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
            .expect(1)
            .mount(&f.server)
            .await;
        gemini_ok("gemini-3.8-flash", "from gemini")
            .expect(1)
            .mount(&f.server)
            .await;
        let r = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap();
        assert_eq!(r.content, "from gemini");
        assert_eq!(
            (r.tier, r.fell_back, r.requested_tier),
            (Tier::Fallback, true, Tier::Primary)
        );
        let rows = usage_rows(&f);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].model, "gemini/gemini-3.8-flash");
    }

    #[tokio::test]
    async fn falls_back_on_5xx() {
        let f = fixture().await;
        Mock::given(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&f.server)
            .await;
        gemini_ok("gemini-3.8-flash", "ok")
            .expect(1)
            .mount(&f.server)
            .await;
        assert!(
            f.router
                .chat(ChatRequest::new(Tier::Triage, msgs()))
                .await
                .unwrap()
                .fell_back
        );
    }

    #[tokio::test]
    async fn client_errors_do_not_fall_back_and_are_redacted() {
        let f = fixture().await;
        Mock::given(path("/chat/completions"))
            .respond_with(
                ResponseTemplate::new(401).set_body_string(format!("invalid key {OPENAI_KEY}")),
            )
            .mount(&f.server)
            .await;
        gemini_ok("gemini-3.8-flash", "nope")
            .expect(0)
            .mount(&f.server)
            .await;
        let err = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap_err();
        assert!(matches!(err, RouterError::Http { status: 401, .. }));
        let msg = err.to_string();
        assert!(
            !msg.contains(OPENAI_KEY) && msg.contains("[REDACTED]"),
            "{msg}"
        );
        assert!(usage_rows(&f).is_empty());
    }

    #[tokio::test]
    async fn fallback_failure_returns_fallback_error() {
        let f = fixture().await;
        Mock::given(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&f.server)
            .await;
        Mock::given(path("/models/gemini-3.8-flash:generateContent"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&f.server)
            .await;
        let err = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap_err();
        assert!(
            matches!(err, RouterError::Http { ref model, status: 500, .. } if model == "gemini/gemini-3.8-flash")
        );
    }

    #[tokio::test]
    async fn planning_downgrades_to_primary_at_75_percent() {
        let f = fixture().await;
        spend(&f, "openai", 31.0); // 77.5% of $40
        openai_ok("gpt-6.1-terra", "planned")
            .expect(1)
            .mount(&f.server)
            .await;
        let r = f
            .router
            .chat(ChatRequest::new(Tier::Planning, msgs()))
            .await
            .unwrap();
        assert_eq!((r.requested_tier, r.tier), (Tier::Planning, Tier::Primary));
        assert_eq!(r.model, "openai/gpt-6.1-terra");
    }

    #[tokio::test]
    async fn planning_uses_sol_under_budget() {
        let f = fixture().await;
        openai_ok("gpt-6.2-sol", "planned")
            .expect(1)
            .mount(&f.server)
            .await;
        let r = f
            .router
            .chat(ChatRequest::new(Tier::Planning, msgs()))
            .await
            .unwrap();
        assert_eq!(r.tier, Tier::Planning);
    }

    #[tokio::test]
    async fn pause_threshold_rejects_background_and_downgrades_chat_to_triage() {
        let f = fixture().await;
        spend(&f, "openai", 37.0); // 92.5%
        openai_ok("gpt-6-luna", "cheap")
            .expect(1)
            .mount(&f.server)
            .await;

        let mut bg = ChatRequest::new(Tier::Triage, msgs());
        bg.background = true;
        assert!(matches!(
            f.router.chat(bg).await,
            Err(RouterError::BudgetPaused { .. })
        ));

        let r = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap();
        assert_eq!(
            (r.tier, r.model.as_str()),
            (Tier::Triage, "openai/gpt-6-luna")
        );
    }

    #[tokio::test]
    async fn exhausted_budget_routes_straight_to_fallback() {
        let f = fixture().await;
        spend(&f, "openai", 40.0);
        Mock::given(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&f.server)
            .await;
        gemini_ok("gemini-3.8-flash", "fallback answer")
            .expect(1)
            .mount(&f.server)
            .await;
        let r = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap();
        assert_eq!((r.tier, r.fell_back), (Tier::Fallback, true));
    }

    #[tokio::test]
    async fn both_providers_exhausted_is_error() {
        let f = fixture().await;
        spend(&f, "openai", 50.0);
        spend(&f, "gemini", 10.0);
        let err = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap_err();
        assert!(matches!(err, RouterError::BudgetExhausted { .. }));
    }

    #[tokio::test]
    async fn model_override_bypasses_tier_downgrade() {
        let f = fixture().await;
        spend(&f, "openai", 31.0);
        openai_ok("gpt-6.2-sol", "explicit")
            .expect(1)
            .mount(&f.server)
            .await;
        let mut req = ChatRequest::new(Tier::Planning, msgs());
        req.model = Some("openai/gpt-6.2-sol".into());
        assert_eq!(
            f.router.chat(req).await.unwrap().model,
            "openai/gpt-6.2-sol"
        );
    }

    #[tokio::test]
    async fn missing_key_and_bad_model_errors() {
        let server = MockServer::start().await;
        let mut config = NexusConfig::default();
        config.providers.insert(
            "openai".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(server.uri()),
            },
        );
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let router = Router::with_http_client(test_http(), config, BTreeMap::new(), db);
        let err = router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap_err();
        assert!(matches!(err, RouterError::MissingApiKey(ref p) if p == "openai"));

        let mut req = ChatRequest::new(Tier::Primary, msgs());
        req.model = Some("no-slash".into());
        assert!(matches!(
            router.chat(req).await,
            Err(RouterError::InvalidModel(_))
        ));
        let mut req = ChatRequest::new(Tier::Primary, msgs());
        req.model = Some("anthropic/claude".into());
        assert!(matches!(
            router.chat(req).await,
            Err(RouterError::UnsupportedProvider(_))
        ));
    }

    #[tokio::test]
    async fn malformed_success_body_is_invalid_response() {
        let f = fixture().await;
        Mock::given(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "choices": [] })))
            .mount(&f.server)
            .await;
        let err = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap_err();
        assert!(matches!(err, RouterError::InvalidResponse { .. }));
    }

    #[tokio::test]
    async fn openai_and_gemini_cached_tokens_are_logged_and_discounted() {
        let f = fixture().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{ "message": { "role": "assistant", "content": "cached openai" } }],
                "usage": {
                    "prompt_tokens": 1000,
                    "prompt_tokens_details": { "cached_tokens": 800 },
                    "completion_tokens": 100
                }
            })))
            .expect(1)
            .mount(&f.server)
            .await;

        let openai_resp = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap();
        assert_eq!(
            openai_resp.usage,
            Usage {
                input_tokens: 1000,
                cached_tokens: 800,
                output_tokens: 100,
            }
        );
        // 200 * 1.25/1M + 800 * 0.625/1M + 100 * 5.00/1M = 0.00025 + 0.0005 + 0.0005 = 0.00125
        assert!((openai_resp.cost_usd - 0.00125).abs() < 1e-12);

        Mock::given(method("POST"))
            .and(path("/models/gemini-2.5-flash-lite:generateContent"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "candidates": [{ "content": { "role": "model", "parts": [{ "text": "cached gemini" }] } }],
                "usageMetadata": {
                    "promptTokenCount": 1000,
                    "cachedContentTokenCount": 600,
                    "candidatesTokenCount": 100
                }
            })))
            .expect(1)
            .mount(&f.server)
            .await;

        let gemini_resp = f
            .router
            .chat(ChatRequest::new(Tier::Multimodal, msgs()))
            .await
            .unwrap();
        assert_eq!(gemini_resp.usage.cached_tokens, 600);
        // 400 * 0.10/1M + 600 * 0.025/1M + 100 * 0.40/1M = 0.00004 + 0.000015 + 0.00004 = 0.000095
        assert!((gemini_resp.cost_usd - 0.000095).abs() < 1e-12);

        let rows = usage_rows(&f);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].cached_tokens, 600);
        assert_eq!(rows[1].cached_tokens, 800);
    }

    // --- images -------------------------------------------------------------

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[tokio::test]
    async fn openai_image_generation_and_artifact_save() {
        let f = fixture().await;
        Mock::given(method("POST"))
            .and(path("/images/generations"))
            .and(body_partial_json(
                json!({ "model": "gpt-image-2.5-sunburst", "prompt": "pixel mage", "n": 1 }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{ "b64_json": b64(PNG), "revised_prompt": "a pixel mage" }],
                "output_format": "png"
            })))
            .expect(1)
            .mount(&f.server)
            .await;
        let img = f
            .router
            .generate_image(ImageRequest::new("pixel mage"))
            .await
            .unwrap();
        assert_eq!(img.bytes, PNG);
        assert_eq!(
            (img.mime_type.as_str(), img.model.as_str()),
            ("image/png", "openai/gpt-image-2.5-sunburst")
        );
        assert_eq!(img.revised_prompt.as_deref(), Some("a pixel mage"));
        assert!((img.cost_usd - 0.04).abs() < 1e-12);
        let rows = usage_rows(&f);
        assert_eq!((rows[0].kind.as_str(), rows[0].images), ("image", 1));

        let dir = tempfile::TempDir::new().unwrap();
        let p1 = save_image_artifact(dir.path(), &img, "mage/../x").unwrap();
        let p2 = save_image_artifact(dir.path(), &img, "mage/../x").unwrap();
        assert_ne!(p1, p2);
        assert_eq!(p1.parent(), Some(dir.path()));
        assert_eq!(std::fs::read(&p1).unwrap(), PNG);
        assert_eq!(p1.extension().unwrap(), "png");
    }

    #[tokio::test]
    async fn retired_gpt_image_1_remaps_to_sunburst() {
        let f = fixture().await;
        Mock::given(method("POST"))
            .and(path("/images/generations"))
            .and(body_partial_json(
                json!({ "model": "gpt-image-2.5-sunburst", "prompt": "pixel knight" }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{ "b64_json": b64(PNG) }],
                "output_format": "png"
            })))
            .expect(1)
            .mount(&f.server)
            .await;
        let mut req = ImageRequest::new("pixel knight");
        req.model = Some("openai/gpt-image-1".into());
        let img = f.router.generate_image(req).await.unwrap();
        assert_eq!(img.model, "openai/gpt-image-2.5-sunburst");
    }

    fn gemini_image_ok() -> Mock {
        Mock::given(method("POST"))
            .and(path("/models/gemini-2.5-flash-image:generateContent"))
            .and(body_partial_json(
                json!({ "generationConfig": { "responseModalities": ["TEXT", "IMAGE"] } }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "candidates": [{ "content": { "parts": [
                    { "text": "Here you go" },
                    { "inlineData": { "mimeType": "image/webp", "data": b64(PNG) } }
                ] } }]
            })))
    }

    #[tokio::test]
    async fn gemini_image_generation_parses_inline_data() {
        let f = fixture().await;
        gemini_image_ok().expect(1).mount(&f.server).await;
        let mut req = ImageRequest::new("pixel mage");
        req.model = Some("gemini/gemini-2.5-flash-image".into());
        let img = f.router.generate_image(req).await.unwrap();
        assert_eq!(
            (img.bytes.as_slice(), img.mime_type.as_str()),
            (PNG, "image/webp")
        );
        assert_eq!(img.revised_prompt.as_deref(), Some("Here you go"));
        assert!(!img.fell_back);
    }

    #[tokio::test]
    async fn image_falls_back_to_gemini_on_openai_500() {
        let f = fixture().await;
        Mock::given(path("/images/generations"))
            .respond_with(ResponseTemplate::new(500))
            .expect(1)
            .mount(&f.server)
            .await;
        gemini_image_ok().expect(1).mount(&f.server).await;
        let img = f
            .router
            .generate_image(ImageRequest::new("pixel mage"))
            .await
            .unwrap();
        assert!(img.fell_back);
        assert_eq!(img.model, "gemini/gemini-2.5-flash-image");
        assert_eq!(usage_rows(&f)[0].tier, "imageFallback");
    }

    #[test]
    fn tier_parsing_and_downgrade_table() {
        assert_eq!(Tier::parse("imageGen"), Some(Tier::ImageGen));
        assert_eq!(Tier::parse("bogus"), None);
        assert_eq!(
            Tier::Planning.downgraded(BudgetLevel::Normal),
            Tier::Planning
        );
        assert_eq!(
            Tier::Planning.downgraded(BudgetLevel::Downgrade),
            Tier::Primary
        );
        assert_eq!(
            Tier::Primary.downgraded(BudgetLevel::Downgrade),
            Tier::Primary
        );
        assert_eq!(Tier::Primary.downgraded(BudgetLevel::Pause), Tier::Triage);
        assert_eq!(
            Tier::Multimodal.downgraded(BudgetLevel::Pause),
            Tier::Multimodal
        );
        assert_eq!(
            Tier::ImageGen.downgraded(BudgetLevel::Pause),
            Tier::ImageGen
        );
    }

    #[test]
    fn resolve_model_id_applies_default_and_custom_aliases() {
        let mut cfg = NexusConfig::default();
        assert_eq!(
            resolve_model_id(&cfg, "openai/gpt-image-1"),
            "openai/gpt-image-2.5-sunburst"
        );
        assert_eq!(
            resolve_model_id(&cfg, "openai/gpt-6.1-terra"),
            "openai/gpt-6.1-terra"
        );

        cfg.routing
            .model_aliases
            .insert("openai/legacy-chat".into(), "openai/gpt-6.2-sol".into());
        assert_eq!(
            resolve_model_id(&cfg, "openai/legacy-chat"),
            "openai/gpt-6.2-sol"
        );
    }

    #[tokio::test]
    async fn custom_aliases_base_url_and_error_body_limit_are_honored() {
        let server = MockServer::start().await;
        let mut config = NexusConfig::default();
        config.providers.insert(
            "openai".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(format!("{}/custom-v1", server.uri())),
            },
        );
        config
            .routing
            .model_aliases
            .insert("openai/legacy-chat".into(), "openai/gpt-6.1-terra".into());
        config
            .routing
            .model_aliases
            .insert("openai/gpt-image-1".into(), "openai/gpt-image-2.6-sunburst".into());
        config.runtime.error_body_limit = 12;

        let keys = BTreeMap::from([("openai".into(), OPENAI_KEY.into())]);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let router = Router::with_http_client(test_http(), config, keys, db);

        Mock::given(method("POST"))
            .and(path("/custom-v1/chat/completions"))
            .and(body_partial_json(json!({ "model": "gpt-6.1-terra" })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{ "message": { "role": "assistant", "content": "aliased ok" } }],
                "usage": { "prompt_tokens": 10, "completion_tokens": 5 }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let mut chat_req = ChatRequest::new(Tier::Primary, msgs());
        chat_req.model = Some("openai/legacy-chat".into());
        let chat_resp = router.chat(chat_req).await.unwrap();
        assert_eq!(chat_resp.model, "openai/gpt-6.1-terra");
        assert_eq!(chat_resp.content, "aliased ok");

        Mock::given(method("POST"))
            .and(path("/custom-v1/images/generations"))
            .and(body_partial_json(
                json!({ "model": "gpt-image-2.6-sunburst", "prompt": "castle" }),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{ "b64_json": b64(PNG) }],
                "output_format": "png"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let mut img_req = ImageRequest::new("castle");
        img_req.model = Some("openai/gpt-image-1".into());
        let img_resp = router.generate_image(img_req).await.unwrap();
        assert_eq!(img_resp.model, "openai/gpt-image-2.6-sunburst");

        server.reset().await;
        Mock::given(method("POST"))
            .and(path("/custom-v1/chat/completions"))
            .respond_with(
                ResponseTemplate::new(400).set_body_string("12345678901234567890"),
            )
            .expect(1)
            .mount(&server)
            .await;

        let err = router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap_err();
        match err {
            RouterError::Http { body, .. } => assert_eq!(body, "123456789012…"),
            other => panic!("expected Http error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn test_provider_connection_openai_and_gemini_and_redaction() {
        use crate::config::{AuthStore, NexusPaths};
        use wiremock::matchers::query_param;

        let server = MockServer::start().await;
        let dir = tempfile::TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        paths.ensure_dirs().unwrap();

        let mut config = NexusConfig::default();
        for p in ["openai", "gemini"] {
            config.providers.insert(
                p.into(),
                ProviderConfig {
                    api_key: None,
                    base_url: Some(server.uri()),
                },
            );
        }
        let mut auth = AuthStore::default();
        auth.set_api_key("openai", OPENAI_KEY);
        auth.set_api_key("gemini", GEMINI_KEY);
        auth.save(&paths.auth_file()).unwrap();

        let cfg = Config {
            paths,
            config,
            auth,
        };
        let http = test_http();
        let no_env = |_: &str| None;

        Mock::given(method("GET"))
            .and(path("/models"))
            .and(header(
                "authorization",
                format!("Bearer {OPENAI_KEY}").as_str(),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [] })))
            .expect(1)
            .mount(&server)
            .await;

        let openai_res =
            test_provider_connection_with(&http, &cfg, "openai", &no_env).await;
        assert!(openai_res.ok, "{openai_res:?}");
        assert_eq!(openai_res.status_code, Some(200));
        assert_eq!(openai_res.key_source.as_deref(), Some("auth.json"));
        assert_eq!(openai_res.masked_key.as_deref(), Some("sk-••••••••"));

        Mock::given(method("GET"))
            .and(path("/models"))
            .and(query_param("pageSize", "1"))
            .and(header("x-goog-api-key", GEMINI_KEY))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "models": [] })))
            .expect(1)
            .mount(&server)
            .await;

        let gemini_res =
            test_provider_connection_with(&http, &cfg, "gemini", &no_env).await;
        assert!(gemini_res.ok, "{gemini_res:?}");
        assert_eq!(gemini_res.status_code, Some(200));
        assert_eq!(gemini_res.key_source.as_deref(), Some("auth.json"));
        assert_eq!(gemini_res.masked_key.as_deref(), Some("AIza••••••••"));

        // 401 failure redacts echoed API keys.
        server.reset().await;
        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(
                ResponseTemplate::new(401)
                    .set_body_string(format!("Unauthorized key {OPENAI_KEY}")),
            )
            .expect(1)
            .mount(&server)
            .await;

        let err_res = test_provider_connection_with(&http, &cfg, "openai", &no_env).await;
        assert!(!err_res.ok);
        assert_eq!(err_res.status_code, Some(401));
        assert!(!err_res.message.contains(OPENAI_KEY));
        assert!(err_res.message.contains("[REDACTED]"));

        // Missing key returns ok=false without masked_key.
        let empty_cfg = Config {
            paths: NexusPaths::from_root(dir.path()),
            config: NexusConfig::default(),
            auth: AuthStore::default(),
        };
        let missing_res =
            test_provider_connection_with(&http, &empty_cfg, "openai", &no_env).await;
        assert!(!missing_res.ok);
        assert_eq!(missing_res.status_code, None);
        assert_eq!(missing_res.masked_key, None);
    }

    #[tokio::test]
    async fn chat_with_mcp_executes_tool_loop_logs_usage_and_emits_citations() {
        use wiremock::matchers::body_string_contains;

        let f = fixture().await;
        // Turn 2: model receives tool result and returns THB summary
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .and(body_string_contains("\"tool_call_id\":\"call_1\""))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{
                    "message": {
                        "role": "assistant",
                        "content": "| Service | Monthly (THB) |\n| --- | ---: |\n| Total | 1536.00 THB |"
                    }
                }],
                "usage": { "prompt_tokens": 900, "completion_tokens": 120 }
            })))
            .expect(1)
            .mount(&f.server)
            .await;

        // Turn 1: model requests gmail__search_messages
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .and(body_partial_json(json!({ "model": "gpt-6.1-terra" })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{
                    "message": {
                        "role": "assistant",
                        "content": null,
                        "tool_calls": [{
                            "id": "call_1",
                            "type": "function",
                            "function": {
                                "name": "gmail__search_messages",
                                "arguments": "{\"query\":\"receipt\"}"
                            }
                        }]
                    }
                }],
                "usage": { "prompt_tokens": 500, "completion_tokens": 40 }
            })))
            .up_to_n_times(1)
            .expect(1)
            .mount(&f.server)
            .await;

        let mcp = McpManager::from_config(&NexusConfig::default());
        let resp = f
            .router
            .chat_with_mcp(
                AgenticChatRequest {
                    agent_id: Some("my-subscription".into()),
                    run_id: Some("Run #0100".into()),
                    project_name: None,
                    tier: Tier::Primary,
                    model: None,
                    temperature: Some(0.2),
                    messages: vec![
                        ChatMessage::system("You are My Subscription."),
                        ChatMessage::user("ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?"),
                    ],
                    mcp_servers: vec!["gmail".into(), "google-sheets".into()],
                    tool_permissions: BTreeMap::from([(
                        "gmail:search_messages".into(),
                        ToolPermission::Allow,
                    )]),
                    max_tool_calls: 5,
                    execution_budget_usd: Some(0.50),
                    background: false,
                },
                &mcp,
            )
            .await
            .unwrap();

        assert!(resp.content.contains("1536.00 THB"));
        assert_eq!(resp.tool_calls.len(), 1);
        assert_eq!(resp.tool_calls[0].status, "ok");
        assert_eq!(resp.tool_calls[0].source_count, Some(5));
        assert_eq!(resp.citations.len(), 1);
        assert_eq!(resp.citations[0].label, "Gmail receipts");
        assert_eq!(resp.citations[0].count, 5);
        assert_eq!(
            resp.status_message.as_deref(),
            Some("Analyzing authorized Gmail receipts · 5 sources")
        );
        assert_eq!(resp.usage.input_tokens, 1400);
        assert_eq!(resp.usage.output_tokens, 160);

        let rows = usage_rows(&f);
        assert_eq!(rows.len(), 2);
    }

    #[tokio::test]
    async fn chat_with_mcp_enforces_max_tool_calls_and_execution_budget() {
        let f = fixture().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{
                    "message": {
                        "role": "assistant",
                        "content": null,
                        "tool_calls": [{
                            "id": "call_loop",
                            "type": "function",
                            "function": {
                                "name": "gmail__search_messages",
                                "arguments": "{}"
                            }
                        }]
                    }
                }],
                "usage": { "prompt_tokens": 10000, "completion_tokens": 1000 }
            })))
            .mount(&f.server)
            .await;

        let mcp = McpManager::from_config(&NexusConfig::default());

        // 1. max_tool_calls = 0 rejects first tool call
        let err_calls = f
            .router
            .chat_with_mcp(
                AgenticChatRequest {
                    agent_id: None,
                    run_id: None,
                    project_name: None,
                    tier: Tier::Primary,
                    model: None,
                    temperature: None,
                    messages: vec![ChatMessage::user("loop")],
                    mcp_servers: vec!["gmail".into()],
                    tool_permissions: BTreeMap::new(),
                    max_tool_calls: 0,
                    execution_budget_usd: Some(1.0),
                    background: false,
                },
                &mcp,
            )
            .await
            .unwrap_err();
        assert!(matches!(err_calls, RouterError::MaxToolCallsExceeded { limit: 0 }));

        // 2. execution_budget_usd = 0.001 rejects after first turn cost (~$0.0175)
        let err_budget = f
            .router
            .chat_with_mcp(
                AgenticChatRequest {
                    agent_id: None,
                    run_id: None,
                    project_name: None,
                    tier: Tier::Primary,
                    model: None,
                    temperature: None,
                    messages: vec![ChatMessage::user("expensive")],
                    mcp_servers: vec!["gmail".into()],
                    tool_permissions: BTreeMap::new(),
                    max_tool_calls: 5,
                    execution_budget_usd: Some(0.001),
                    background: false,
                },
                &mcp,
            )
            .await
            .unwrap_err();
        assert!(matches!(
            err_budget,
            RouterError::ExecutionBudgetExceeded { .. }
        ));
    }

    #[tokio::test]
    async fn chat_with_mcp_halts_and_queues_approval_for_ask_tool() {
        let f = fixture().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{
                    "message": {
                        "role": "assistant",
                        "content": null,
                        "tool_calls": [{
                            "id": "call_sheets",
                            "type": "function",
                            "function": {
                                "name": "google_sheets__append_rows",
                                "arguments": "{\"spreadsheetId\":\"sub_sheet\",\"range\":\"Sheet1!A1\",\"values\":[[\"Netflix\",\"419.00 THB\"]]}"
                            }
                        }]
                    }
                }],
                "usage": { "prompt_tokens": 600, "completion_tokens": 50 }
            })))
            .expect(1)
            .mount(&f.server)
            .await;

        let mcp = McpManager::from_config(&NexusConfig::default());
        let resp = f
            .router
            .chat_with_mcp(
                AgenticChatRequest {
                    agent_id: Some("my-subscription".into()),
                    run_id: Some("Run #0421".into()),
                    project_name: Some("Personal Finance".into()),
                    tier: Tier::Primary,
                    model: None,
                    temperature: Some(0.2),
                    messages: vec![ChatMessage::user("Export my subscriptions to Google Sheets")],
                    mcp_servers: vec!["google-sheets".into()],
                    tool_permissions: BTreeMap::from([(
                        "google-sheets:append_rows".into(),
                        ToolPermission::Ask,
                    )]),
                    max_tool_calls: 5,
                    execution_budget_usd: Some(0.50),
                    background: false,
                },
                &mcp,
            )
            .await
            .unwrap();

        assert_eq!(resp.pending_approvals.len(), 1);
        let a = &resp.pending_approvals[0];
        assert_eq!(a.agent_id, "my-subscription");
        assert_eq!(a.run_id, "Run #0421");
        assert_eq!(a.server_id, "google-sheets");
        assert_eq!(a.tool_name, "append_rows");
        assert_eq!(a.status, crate::approvals::ApprovalStatus::Pending);
        assert_eq!(a.risk_level, crate::approvals::RiskLevel::High);
        assert!(resp.status_message.as_deref().unwrap().contains("Awaiting approval"));

        let db = f.db.lock().unwrap();
        assert_eq!(crate::approvals::pending_approval_count(&db).unwrap(), 1);
    }
}
