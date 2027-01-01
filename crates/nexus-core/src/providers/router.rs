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
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Serialize;
use serde_json::Value;

use crate::config::{
    BudgetConfig, BudgetLimitAction, Config, KeySource, ModelTiers, NexusConfig, ResolvedConfig,
};
use crate::db::{BudgetLevel, Database, DbError};
pub use crate::mcp::{SourceCitation, ToolCallTrace};
use crate::redact::{mask_key_prefix, redact};

pub use super::embeddings::{EmbeddingOutput, EmbeddingTarget};
pub use super::ollama::{OllamaModelInfo, OllamaModelsResult, list_ollama_models};
use super::{
    ChatProvider,
    anthropic::{ANTHROPIC_VERSION, Anthropic},
    gemini::Gemini,
    ollama::Ollama,
    openai::OpenAi,
};
pub use crate::config::resolve_model_id;
pub use crate::domain::chat::*;
/// Resolves model aliases from `config.routing.modelAliases` and logs a warning
/// when an alias is applied so pre-existing local configs and agent markdown files keep working.
fn normalize_model_id<'a>(config: &'a ResolvedConfig, raw_model: &'a str) -> &'a str {
    let resolved = resolve_model_id(config, raw_model);
    if resolved != raw_model {
        tracing::warn!(from = %redact(raw_model), to = %redact(resolved), "remapping aliased model");
    }
    resolved
}

impl Tier {
    pub fn model(self, m: &ModelTiers) -> Option<&str> {
        crate::config::configured_model(match self {
            Tier::Triage => &m.triage,
            Tier::Primary => &m.primary,
            Tier::Planning => &m.planning,
            Tier::Multimodal => &m.multimodal,
            Tier::ImageGen => &m.image_gen,
            Tier::Fallback => &m.fallback,
        })
    }

    fn missing_model(self) -> RouterError {
        RouterError::MissingModel(match self {
            Self::Primary => "Primary Chat",
            Self::Planning => "Complex Planning",
            Self::ImageGen => "Image Generation",
            Self::Triage => "Triage",
            Self::Multimodal => "Multimodal",
            Self::Fallback => "Text fallback",
        })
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

#[derive(Debug, thiserror::Error)]
pub enum RouterError {
    #[error(
        "No {0} model configured. Add a model ID in Settings → Models & Providers and select it under Default Models or Advanced routing & guardrails."
    )]
    MissingModel(&'static str),

    #[error("private image transfer blocked: {0}")]
    ImageTransferBlocked(String),
    #[error("agent stopped")]
    Stopped,
    #[error("agent exceeded max duration ({0} minutes)")]
    DeadlineExceeded(u32),
    #[error("invalid model reference `{0}` (expected `provider/model`)")]
    InvalidModel(String),
    #[error("unsupported provider `{0}`")]
    UnsupportedProvider(String),
    #[error("no API key configured for provider `{0}`")]
    MissingApiKey(String),
    #[error("{0}")]
    LocalOnlyPolicyBlocked(String),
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

impl RouterError {
    /// 429, 5xx and network failures are worth retrying on another provider.
    pub fn is_retryable(&self) -> bool {
        match self {
            RouterError::Http { status, .. } => *status == 429 || *status >= 500,
            RouterError::Network { .. } => true,
            _ => false,
        }
    }

    /// Returns `true` when an HTTP 400/422 indicates the target model does not support tool calling.
    pub fn is_tool_unsupported_error(&self) -> bool {
        match self {
            RouterError::Http { status, body, .. } if matches!(*status, 400 | 422) => {
                let lower = body.to_ascii_lowercase();
                lower.contains("does not support tools")
                    || lower.contains("tool calling is not supported")
                    || lower.contains("tools are not supported")
                    || lower.contains("function calling is not enabled")
                    || lower.contains("function calling is not supported")
                    || lower.contains("unknown field \"tools\"")
                    || lower.contains("unexpected field: tools")
            }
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

pub(super) type BeforeImageUpload<'a> =
    dyn FnMut(&[ReferenceImageInput]) -> Result<(), RouterError> + Send + 'a;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecisionApiKind {
    Gemini,
    OpenAi,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct StructuredOptions {
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    pub disable_thinking: bool,
}

impl StructuredOptions {
    pub(crate) fn is_tuned(self) -> bool {
        self.max_tokens.is_some() || self.temperature.is_some() || self.disable_thinking
    }
}

static SHARED_HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static SHARED_NO_REDIRECT_HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static SHARED_LOCAL_HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn build_pooled_client(
    builder: reqwest::ClientBuilder,
    error_body_limit: usize,
) -> Result<reqwest::Client, RouterError> {
    builder
        .timeout(Duration::from_secs(180))
        .connect_timeout(Duration::from_secs(15))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(8)
        .tcp_keepalive(Duration::from_secs(30))
        .build()
        .map_err(|e| RouterError::Network {
            model: "-".into(),
            message: clean(&e.to_string(), error_body_limit),
        })
}

fn shared_http_client(error_body_limit: usize) -> Result<reqwest::Client, RouterError> {
    if let Some(client) = SHARED_HTTP_CLIENT.get() {
        return Ok(client.clone());
    }
    let built = build_pooled_client(reqwest::Client::builder(), error_body_limit)?;
    let _ = SHARED_HTTP_CLIENT.set(built.clone());
    Ok(SHARED_HTTP_CLIENT.get().cloned().unwrap_or(built))
}

fn shared_no_redirect_http_client(error_body_limit: usize) -> Result<reqwest::Client, RouterError> {
    if let Some(client) = SHARED_NO_REDIRECT_HTTP_CLIENT.get() {
        return Ok(client.clone());
    }
    let built = build_pooled_client(
        crate::config::locality::no_redirect_client(),
        error_body_limit,
    )?;
    let _ = SHARED_NO_REDIRECT_HTTP_CLIENT.set(built.clone());
    Ok(SHARED_NO_REDIRECT_HTTP_CLIENT
        .get()
        .cloned()
        .unwrap_or(built))
}

fn shared_local_http_client(error_body_limit: usize) -> Result<reqwest::Client, RouterError> {
    if let Some(client) = SHARED_LOCAL_HTTP_CLIENT.get() {
        return Ok(client.clone());
    }
    let built = build_pooled_client(crate::config::locality::client(), error_body_limit)?;
    let _ = SHARED_LOCAL_HTTP_CLIENT.set(built.clone());
    Ok(SHARED_LOCAL_HTTP_CLIENT.get().cloned().unwrap_or(built))
}

pub struct Router {
    pub(crate) http: reqwest::Client,
    pub(crate) config: NexusConfig,
    keys: BTreeMap<String, String>,
    pub(crate) db: Arc<Mutex<Database>>,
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
        Self::from_config_with_redirects(cfg, db, true)
    }

    pub(crate) fn without_redirects(
        cfg: &Config,
        db: Arc<Mutex<Database>>,
    ) -> Result<Self, RouterError> {
        Self::from_config_with_redirects(cfg, db, false)
    }

    fn from_config_with_redirects(
        cfg: &Config,
        db: Arc<Mutex<Database>>,
        allow_redirects: bool,
    ) -> Result<Self, RouterError> {
        let mut providers: Vec<String> = cfg.config.providers.keys().cloned().collect();
        providers.extend([
            "openai".to_string(),
            "gemini".to_string(),
            "anthropic".to_string(),
            "ollama".to_string(),
        ]);
        let keys = providers
            .into_iter()
            .filter_map(|p| cfg.resolve_api_key(&p).map(|k| (p, k.value)))
            .collect();
        Self::new_with_redirects(cfg.config.clone(), keys, db, allow_redirects)
    }

    pub fn new(
        config: NexusConfig,
        keys: BTreeMap<String, String>,
        db: Arc<Mutex<Database>>,
    ) -> Result<Self, RouterError> {
        Self::new_with_redirects(config, keys, db, true)
    }

    fn new_with_redirects(
        config: NexusConfig,
        keys: BTreeMap<String, String>,
        db: Arc<Mutex<Database>>,
        allow_redirects: bool,
    ) -> Result<Self, RouterError> {
        let error_body_limit = config.runtime.error_body_limit;
        let http = if allow_redirects {
            shared_http_client(error_body_limit)?
        } else {
            shared_no_redirect_http_client(error_body_limit)?
        };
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

    pub(crate) fn db(&self) -> MutexGuard<'_, Database> {
        // A poisoned lock only means another thread panicked mid-call; the
        // SQLite connection itself is still consistent.
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn level(&self, provider: &str) -> Result<BudgetLevel, RouterError> {
        Ok(self.db().budget_status(provider, self.budget())?.level)
    }

    pub(crate) fn local_http_client(&self) -> Result<reqwest::Client, RouterError> {
        shared_local_http_client(self.config.runtime.error_body_limit)
    }

    fn dispatch_client(&self, model: &ModelRef) -> Result<reqwest::Client, RouterError> {
        if model.provider != "ollama" {
            return Ok(self.http.clone());
        }
        self.local_http_client()
    }
    pub(crate) fn base_url(&self, provider: &str) -> Result<String, RouterError> {
        let url = self
            .config
            .provider_base_url(provider)
            .ok_or_else(|| RouterError::UnsupportedProvider(provider.to_string()))?;
        if provider == "ollama" && !crate::config::locality::permitted(url, true, false) {
            return Err(RouterError::LocalOnlyPolicyBlocked(
                "Ollama requires a loopback URL".into(),
            ));
        }
        Ok(url.trim_end_matches('/').to_string())
    }

    pub(crate) fn key(&self, provider: &str) -> Result<&str, RouterError> {
        self.keys
            .get(provider)
            .map(String::as_str)
            .filter(|k| !k.is_empty())
            .ok_or_else(|| RouterError::MissingApiKey(provider.to_string()))
    }

    pub fn is_local_only(&self, req_local_only: bool) -> bool {
        req_local_only || self.config.privacy.is_local_only_enforced()
    }

    pub(crate) fn ensure_local_ollama_model(
        &self,
        override_model: Option<&str>,
    ) -> Result<ModelRef, RouterError> {
        let ollama_enabled = self
            .config
            .providers
            .get("ollama")
            .map(|p| p.is_enabled())
            .unwrap_or(true);
        if !ollama_enabled {
            return Err(RouterError::LocalOnlyPolicyBlocked(
                "Local-only privacy mode is active, but Ollama is disabled in configuration."
                    .to_string(),
            ));
        }
        if let Some(raw) = override_model.map(str::trim).filter(|s| !s.is_empty()) {
            let resolved = normalize_model_id(&self.config, raw);
            if let Ok(m) = ModelRef::parse(resolved)
                && m.provider == "ollama"
            {
                return Ok(m);
            }
        }
        let raw_local = crate::config::configured_model(&self.config.routing.local_inference)
            .ok_or(RouterError::MissingModel("Local Inference"))?;
        let resolved = normalize_model_id(&self.config, raw_local);
        let parsed = ModelRef::parse(resolved)?;
        if parsed.provider != "ollama" {
            return Err(RouterError::LocalOnlyPolicyBlocked(format!(
                "Local-only privacy mode requires an `ollama/<model>` target, got `{parsed}`."
            )));
        }
        Ok(parsed)
    }

    /// Picks the effective tier + model after budget and local-only policy. Returns
    /// `(tier, model)` where `tier == Fallback` means budget forced a failover.
    pub(crate) fn select_with_policy(
        &self,
        tier: Tier,
        override_model: Option<&str>,
        fallback_model: &str,
        background: bool,
        local_only: bool,
    ) -> Result<(Tier, ModelRef), RouterError> {
        if self.is_local_only(local_only) {
            return Ok((tier, self.ensure_local_ollama_model(override_model)?));
        }
        let override_model = override_model.map(str::trim).filter(|id| !id.is_empty());
        let raw_initial = override_model
            .or_else(|| tier.model(&self.config.models))
            .ok_or_else(|| tier.missing_model())?;
        let initial = ModelRef::parse(normalize_model_id(&self.config, raw_initial))?;
        let level = self.level(&initial.provider)?;
        if background && level >= BudgetLevel::Pause {
            return Err(RouterError::BudgetPaused {
                provider: initial.provider,
            });
        }
        if level == BudgetLevel::Exhausted
            && self.budget().on_limit_reached == BudgetLimitAction::Warn
        {
            tracing::warn!(
                provider = %crate::redact::redact(&initial.provider),
                "monthly budget limit reached; continuing per warn policy"
            );
            return Ok((tier, initial));
        }
        let (tier, model) = match override_model {
            Some(_) => (tier, initial),
            None => {
                let t = tier.downgraded(level);
                let raw = t
                    .model(&self.config.models)
                    .ok_or_else(|| t.missing_model())?;
                let resolved = normalize_model_id(&self.config, raw);
                (t, ModelRef::parse(resolved)?)
            }
        };
        if self.level(&model.provider)? < BudgetLevel::Exhausted {
            return Ok((tier, model));
        }
        match self.budget().on_limit_reached {
            BudgetLimitAction::Warn => {
                tracing::warn!(
                    provider = %crate::redact::redact(&model.provider),
                    "monthly budget limit reached; continuing per warn policy"
                );
                Ok((tier, model))
            }
            BudgetLimitAction::DowngradeTriage => {
                if let Ok(fb) = ModelRef::parse(normalize_model_id(&self.config, fallback_model))
                    && fb != model
                    && self.level(&fb.provider)? < BudgetLevel::Exhausted
                {
                    tracing::info!(from = %crate::redact::redact(&model.to_string()), to = %crate::redact::redact(&fb.to_string()), "budget exhausted; routing to fallback");
                    return Ok((Tier::Fallback, fb));
                }
                let triage = ModelRef::parse(normalize_model_id(
                    &self.config,
                    Tier::Triage
                        .model(&self.config.models)
                        .ok_or_else(|| Tier::Triage.missing_model())?,
                ))?;
                tracing::warn!(
                    provider = %crate::redact::redact(&model.provider),
                    to = %crate::redact::redact(&triage.to_string()),
                    "monthly budget limit reached; downgrading to triage"
                );
                Ok((Tier::Triage, triage))
            }
            BudgetLimitAction::BlockCloud => {
                if let Ok(fb) = ModelRef::parse(normalize_model_id(&self.config, fallback_model))
                    && fb != model
                    && self.level(&fb.provider)? < BudgetLevel::Exhausted
                {
                    tracing::info!(from = %crate::redact::redact(&model.to_string()), to = %crate::redact::redact(&fb.to_string()), "budget exhausted; routing to fallback");
                    return Ok((Tier::Fallback, fb));
                }
                Err(RouterError::BudgetExhausted {
                    provider: model.provider,
                })
            }
        }
    }

    /// Fallback candidate if `err` is retryable and the fallback differs and has budget.
    pub(crate) fn fallback_for(
        &self,
        err: &RouterError,
        used: &ModelRef,
        fallback_model: &str,
    ) -> Option<ModelRef> {
        self.fallback_for_policy(err, used, fallback_model, false)
    }

    pub(crate) fn fallback_for_policy(
        &self,
        err: &RouterError,
        used: &ModelRef,
        fallback_model: &str,
        local_only: bool,
    ) -> Option<ModelRef> {
        if !err.is_retryable() {
            return None;
        }
        let fb = ModelRef::parse(resolve_model_id(&self.config, fallback_model)).ok()?;
        if self.is_local_only(local_only) && fb.provider != "ollama" {
            return None;
        }
        let has_budget = self
            .level(&fb.provider)
            .map(|l| l < BudgetLevel::Exhausted)
            .unwrap_or(false);
        (fb != *used && has_budget).then_some(fb)
    }

    // --- chat ---------------------------------------------------------------

    pub(super) fn max_output_tokens(&self) -> u32 {
        self.config.chat.max_output_tokens.clamp(1, 16384)
    }

    pub(super) fn completion_options(
        &self,
        options: StructuredOptions,
        structured: bool,
    ) -> StructuredOptions {
        // Structured routing has a compatibility retry that strips optional tuning.
        let max_tokens = options
            .max_tokens
            .or_else(|| (!structured).then(|| self.max_output_tokens()));
        StructuredOptions {
            max_tokens: max_tokens.map(|value| value.clamp(1, 16384)),
            ..options
        }
    }

    pub async fn chat(&self, req: ChatRequest) -> Result<ChatResponse, RouterError> {
        self.chat_with_options(req, StructuredOptions::default())
            .await
    }

    pub(crate) async fn enhance_image_prompt(
        &self,
        req: ChatRequest,
    ) -> Result<ChatResponse, RouterError> {
        self.chat_with_options(
            req,
            StructuredOptions {
                max_tokens: Some(280),
                temperature: None,
                disable_thinking: true,
            },
        )
        .await
    }

    async fn chat_with_options(
        &self,
        req: ChatRequest,
        options: StructuredOptions,
    ) -> Result<ChatResponse, RouterError> {
        let local_only = self.is_local_only(req.local_only);
        let fallback = self.config.models.fallback.as_deref().unwrap_or_default();
        let (tier, model) = self.select_with_policy(
            req.tier,
            req.model.as_deref(),
            fallback,
            req.background,
            local_only,
        )?;
        let mut fell_back = tier == Tier::Fallback;
        let has_images = !req.attached_images.is_empty();
        let (model, tier, (content, usage)) = match self
            .chat_once_with_policy(
                &model,
                &req.messages,
                &req.attached_images,
                local_only,
                options,
            )
            .await
        {
            Ok(out) => (model, tier, out),
            Err(err) => {
                if local_only {
                    return Err(match err {
                        e @ RouterError::LocalOnlyPolicyBlocked(_) => e,
                        other => RouterError::LocalOnlyPolicyBlocked(format!(
                            "Local-only privacy mode blocked cloud providers and Ollama is unavailable: {other}"
                        )),
                    });
                }
                if has_images {
                    return Err(err);
                }
                match self.fallback_for_policy(&err, &model, fallback, local_only) {
                    Some(fb) => {
                        tracing::warn!(error = %crate::redact::redact(&err.to_string()), from = %crate::redact::redact(&model.to_string()), to = %crate::redact::redact(&fb.to_string()), "chat failed; falling back");
                        fell_back = true;
                        let out = self
                            .chat_once_with_policy(&fb, &req.messages, &[], local_only, options)
                            .await?;
                        (fb, Tier::Fallback, out)
                    }
                    None => return Err(err),
                }
            }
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

    /// The caller has authorized this exact destination. Never retry elsewhere.
    pub(crate) async fn inspect_images(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        before_send: impl FnOnce() -> Result<(), RouterError> + Send,
    ) -> Result<ChatResponse, RouterError> {
        if self.is_local_only(false) {
            return Err(RouterError::LocalOnlyPolicyBlocked(
                "Local-only mode blocked image inspection.".into(),
            ));
        }
        if self.level(&model.provider)? >= BudgetLevel::Exhausted
            && self.budget().on_limit_reached != BudgetLimitAction::Warn
        {
            return Err(RouterError::BudgetExhausted {
                provider: model.provider.clone(),
            });
        }
        if self
            .config
            .providers
            .get(&model.provider)
            .is_some_and(|provider| !provider.is_enabled())
        {
            return Err(Self::invalid(
                model,
                "Image inspection provider is disabled",
            ));
        }
        self.key(&model.provider)?;
        before_send()?;
        let result = match model.provider.as_str() {
            "openai" => self.openai_inspect_images(model, messages, images).await,
            "gemini" => self.gemini_inspect_images(model, messages, images).await,
            "anthropic" => self.anthropic_inspect_images(model, messages, images).await,
            other => return Err(RouterError::UnsupportedProvider(other.into())),
        };
        let (content, usage) = result.map_err(|error| match error {
            // A provider's error body can echo the private request.
            RouterError::Http { model, status, .. } => RouterError::Http {
                model,
                status,
                body: "The provider rejected the visual inspection request.".into(),
            },
            other => other,
        })?;
        let tier = Tier::Multimodal;
        let model = model.to_string();
        let receipt = self.db().record_usage_with_cache(
            &model,
            tier.as_str(),
            "chat",
            usage.input_tokens,
            usage.cached_tokens,
            usage.output_tokens,
            0,
        )?;
        Ok(ChatResponse {
            content,
            model,
            tier,
            requested_tier: tier,
            usage,
            cost_usd: receipt.cost_usd,
            fell_back: false,
        })
    }

    /// Streams assistant text deltas via `on_delta`, applying policy checks, fallback
    /// (only before any delta has been emitted), and usage accounting.
    pub async fn chat_stream(
        &self,
        req: ChatRequest,
        mut on_delta: impl FnMut(&str),
    ) -> Result<ChatResponse, RouterError> {
        let local_only = self.is_local_only(req.local_only);
        let fallback = self.config.models.fallback.as_deref().unwrap_or_default();
        let (tier, model) = self.select_with_policy(
            req.tier,
            req.model.as_deref(),
            fallback,
            req.background,
            local_only,
        )?;
        let mut fell_back = tier == Tier::Fallback;
        let has_images = !req.attached_images.is_empty();
        let mut emitted = false;
        let first = {
            let mut forward = |delta: &str| {
                if !delta.is_empty() {
                    emitted = true;
                    on_delta(delta);
                }
            };
            self.chat_stream_once_with_policy(
                &model,
                &req.messages,
                &req.attached_images,
                local_only,
                &mut forward,
            )
            .await
        };
        let (model, tier, (content, usage)) = match first {
            Ok(out) => (model, tier, out),
            Err(err) => {
                if local_only {
                    return Err(match err {
                        e @ RouterError::LocalOnlyPolicyBlocked(_) => e,
                        other => RouterError::LocalOnlyPolicyBlocked(format!(
                            "Local-only privacy mode blocked cloud providers and Ollama is unavailable: {other}"
                        )),
                    });
                }
                if !has_images
                    && !super::stream::visible(emitted)
                    && let Some(fb) = self.fallback_for_policy(&err, &model, fallback, local_only)
                {
                    tracing::warn!(error = %crate::redact::redact(&err.to_string()), from = %crate::redact::redact(&model.to_string()), to = %crate::redact::redact(&fb.to_string()), "streaming chat failed before first delta; falling back");
                    super::stream::fallback();
                    fell_back = true;
                    let mut forward = |delta: &str| {
                        if !delta.is_empty() {
                            on_delta(delta);
                        }
                    };
                    let out = self
                        .chat_stream_once_with_policy(
                            &fb,
                            &req.messages,
                            &[],
                            local_only,
                            &mut forward,
                        )
                        .await?;
                    (fb, Tier::Fallback, out)
                } else {
                    return Err(err);
                }
            }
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

    async fn chat_stream_once_with_policy(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        local_only: bool,
        on_delta: &mut impl FnMut(&str),
    ) -> Result<(String, Usage), RouterError> {
        if self.is_local_only(local_only) && model.provider != "ollama" {
            return Err(RouterError::LocalOnlyPolicyBlocked(format!(
                "Outbound call to `{}` blocked by Local-only privacy mode.",
                model
            )));
        }
        match model.provider.as_str() {
            "openai" => {
                self.openai_chat_stream_with_images(model, messages, images, on_delta)
                    .await
            }
            "gemini" => {
                self.gemini_chat_stream_with_images(model, messages, images, on_delta)
                    .await
            }
            "anthropic" => {
                self.anthropic_chat_stream_with_images(model, messages, images, on_delta)
                    .await
            }
            "ollama" => {
                self.ollama_chat_stream_with_images(model, messages, images, on_delta)
                    .await
            }
            other => Err(RouterError::UnsupportedProvider(other.to_string())),
        }
    }

    async fn chat_once_with_policy(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        images: &[ReferenceImageInput],
        local_only: bool,
        options: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        if self.is_local_only(local_only) && model.provider != "ollama" {
            return Err(RouterError::LocalOnlyPolicyBlocked(format!(
                "Outbound call to `{}` blocked by Local-only privacy mode.",
                model
            )));
        }
        match model.provider.as_str() {
            "openai" if !images.is_empty() || options.is_tuned() => {
                self.openai_chat_with_images(model, messages, images, None, options)
                    .await
            }
            "openai" => OpenAi(self).complete(model, messages).await,
            "gemini" if !images.is_empty() || options.is_tuned() => {
                self.gemini_chat_with_images(model, messages, images, None, options)
                    .await
            }
            "gemini" => Gemini(self).complete(model, messages).await,
            "anthropic" if !images.is_empty() || options.is_tuned() => {
                self.anthropic_chat_with_images(model, messages, images, None, options)
                    .await
            }
            "anthropic" => Anthropic(self).complete(model, messages).await,
            "ollama" if !images.is_empty() || options.is_tuned() => {
                self.ollama_chat_with_images(model, messages, images, None, options)
                    .await
            }
            "ollama" => Ollama(self).complete(model, messages).await,
            other => Err(RouterError::UnsupportedProvider(other.to_string())),
        }
    }

    fn resolve_decision_model(
        &self,
        settings: &crate::config::AutoRoutingConfig,
        local_only: bool,
    ) -> Result<(ModelRef, bool), RouterError> {
        let triage = normalize_model_id(
            &self.config,
            self.config.models.triage.as_deref().unwrap_or_default(),
        );
        let provider = settings
            .decision_provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let configured = settings
            .decision_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let explicit = configured
            .map(|raw| {
                let qualified = raw.split_once('/').is_some_and(|(prefix, _)| {
                    matches!(prefix, "openai" | "gemini" | "anthropic" | "ollama")
                        || provider.is_none()
                });
                if qualified {
                    Ok::<_, RouterError>(raw.to_owned())
                } else {
                    let provider = provider
                        .or_else(|| triage.split_once('/').map(|(p, _)| p))
                        .ok_or_else(|| RouterError::InvalidModel(triage.into()))?;
                    Ok(format!("{provider}/{raw}"))
                }
            })
            .transpose()?;
        let explicit = explicit
            .as_deref()
            .map(|raw| normalize_model_id(&self.config, raw));
        let local_only = self.is_local_only(local_only);
        let model = if local_only {
            let local_target = explicit
                .filter(|raw| raw.starts_with("ollama/"))
                .unwrap_or(triage);
            self.ensure_local_ollama_model(Some(local_target))?
        } else {
            let model = ModelRef::parse(explicit.unwrap_or(triage))?;
            if provider.is_some_and(|id| id != model.provider) {
                return Err(Self::invalid(
                    &model,
                    "Decision provider requires its own configured model",
                ));
            }
            model
        };
        if self
            .config
            .providers
            .get(&model.provider)
            .is_some_and(|p| !p.is_enabled())
        {
            return Err(Self::invalid(&model, "Decision provider is disabled"));
        }
        if self.budget().enabled
            && self.budget().on_limit_reached == BudgetLimitAction::BlockCloud
            && self.level(&model.provider)? >= BudgetLevel::Exhausted
        {
            return Err(RouterError::BudgetExhausted {
                provider: model.provider,
            });
        }
        Ok((model, local_only))
    }

    pub(crate) fn decision_api_kind(
        &self,
        settings: &crate::config::AutoRoutingConfig,
        local_only: bool,
    ) -> Option<DecisionApiKind> {
        let (model, is_local) = self.resolve_decision_model(settings, local_only).ok()?;
        if is_local {
            return None;
        }
        if model.provider == "gemini" && super::gemini::is_gemini_decision_model(&model.model) {
            Some(DecisionApiKind::Gemini)
        } else if model.provider == "openai"
            && super::openai::is_openai_decision_model(&model.model)
        {
            Some(DecisionApiKind::OpenAi)
        } else {
            None
        }
    }

    pub(crate) async fn score_agent_candidates_with_decision_api(
        &self,
        settings: &crate::config::AutoRoutingConfig,
        input: &str,
        questions: &Value,
        local_only: bool,
        record_usage: bool,
    ) -> Result<(Value, String), RouterError> {
        let (model, is_local) = self.resolve_decision_model(settings, local_only)?;
        if is_local {
            return Err(Self::invalid(
                &model,
                "Cloud Decisions API blocked in local-only mode",
            ));
        }
        let (response, usage) = if model.provider == "gemini"
            && super::gemini::is_gemini_decision_model(&model.model)
        {
            self.gemini_decision(&model, input, questions).await?
        } else if model.provider == "openai"
            && super::openai::is_openai_decision_model(&model.model)
        {
            self.openai_decision(&model, input, questions).await?
        } else {
            return Err(Self::invalid(&model, "Expected a Decisions API model"));
        };
        let model_id = model.to_string();
        if record_usage {
            self.db().record_usage_with_cache(
                &model_id,
                "triage",
                "routing",
                usage.input_tokens,
                usage.cached_tokens,
                usage.output_tokens,
                0,
            )?;
        }
        Ok((response, model_id))
    }

    pub(crate) async fn score_agent_candidates(
        &self,
        settings: &crate::config::AutoRoutingConfig,
        messages: &[ChatMessage],
        schema: &Value,
        local_only: bool,
        record_usage: bool,
    ) -> Result<(String, String), RouterError> {
        let (model, local_only) = self.resolve_decision_model(settings, local_only)?;
        self.structured_completion_with_options(
            model,
            messages,
            schema,
            local_only,
            record_usage.then_some("routing"),
            StructuredOptions {
                max_tokens: Some(512),
                temperature: Some(0.0),
                disable_thinking: true,
            },
        )
        .await
    }

    pub(crate) async fn draft_agent_definition(
        &self,
        messages: &[ChatMessage],
        schema: &Value,
        local_only: bool,
        usage_kind: &'static str,
    ) -> Result<(String, String), RouterError> {
        let local_only = self.is_local_only(local_only);
        let blocked = || {
            RouterError::LocalOnlyPolicyBlocked(
            "Local-only mode active — configure manually below or start Ollama with a local model.".into(),
        )
        };
        let model = if local_only {
            let mut model = self
                .ensure_local_ollama_model(None)
                .map_err(|_| blocked())?;
            let target = model.model.to_ascii_lowercase();
            if target.contains("cloud") {
                return Err(blocked());
            }
            // Explicitly select local inference, including for aliases to remote-backed models.
            if !target.ends_with(":local") {
                model.model.push_str(":local");
            }
            self.verify_local_ollama(&model)
                .await
                .map_err(|_| blocked())?;
            model
        } else {
            ModelRef::parse(normalize_model_id(
                &self.config,
                self.config.models.triage.as_deref().unwrap_or_default(),
            ))?
        };
        if self
            .config
            .providers
            .get(&model.provider)
            .is_some_and(|p| !p.is_enabled())
        {
            return Err(Self::invalid(&model, "Drafting provider is disabled"));
        }
        if self.budget().enabled
            && self.budget().on_limit_reached == BudgetLimitAction::BlockCloud
            && self.level(&model.provider)? >= BudgetLevel::Exhausted
        {
            return Err(RouterError::BudgetExhausted {
                provider: model.provider,
            });
        }
        self.structured_completion_with_options(
            model,
            messages,
            schema,
            local_only,
            Some(usage_kind),
            StructuredOptions::default(),
        )
        .await
    }

    async fn structured_once(
        &self,
        model: &ModelRef,
        messages: &[ChatMessage],
        schema: &Value,
        local_only: bool,
        opts: StructuredOptions,
    ) -> Result<(String, Usage), RouterError> {
        match model.provider.as_str() {
            "ollama" => self.ollama_chat(model, messages, Some(schema), opts).await,
            "openai" if !local_only => self.openai_chat(model, messages, Some(schema), opts).await,
            "gemini" if !local_only => self.gemini_chat(model, messages, Some(schema), opts).await,
            "anthropic" if !local_only => {
                self.anthropic_chat(model, messages, Some(schema), opts)
                    .await
            }
            other => Err(RouterError::UnsupportedProvider(other.to_owned())),
        }
    }

    async fn structured_completion_with_options(
        &self,
        model: ModelRef,
        messages: &[ChatMessage],
        schema: &Value,
        local_only: bool,
        usage_kind: Option<&str>,
        opts: StructuredOptions,
    ) -> Result<(String, String), RouterError> {
        let (content, usage) = match self
            .structured_once(&model, messages, schema, local_only, opts)
            .await
        {
            Ok(out) => out,
            Err(err @ RouterError::Http { status: 400, .. }) if opts.is_tuned() => {
                tracing::warn!(
                    model = %redact(&model.to_string()),
                    error = %redact(&err.to_string()),
                    "provider rejected optional structured tuning parameters; retrying with defaults"
                );
                self.structured_once(
                    &model,
                    messages,
                    schema,
                    local_only,
                    StructuredOptions::default(),
                )
                .await?
            }
            Err(err) => return Err(err),
        };
        let model = model.to_string();
        if let Some(kind) = usage_kind {
            self.db().record_usage_with_cache(
                &model,
                "triage",
                kind,
                usage.input_tokens,
                usage.cached_tokens,
                usage.output_tokens,
                0,
            )?;
        }
        Ok((content, model))
    }

    // --- images -------------------------------------------------------------

    pub async fn generate_image(&self, req: ImageRequest) -> Result<ImageResponse, RouterError> {
        self.generate_image_with_policy(req, true).await
    }

    /// A failed image tool request may already have been billed.
    pub(crate) async fn generate_image_once(
        &self,
        req: ImageRequest,
    ) -> Result<ImageResponse, RouterError> {
        self.generate_image_with_policy(req, false).await
    }

    async fn generate_image_with_policy(
        &self,
        req: ImageRequest,
        retry: bool,
    ) -> Result<ImageResponse, RouterError> {
        if self.is_local_only(req.local_only) {
            return Err(RouterError::LocalOnlyPolicyBlocked(
                "Cloud image generation is blocked while Local-only privacy mode is active."
                    .to_string(),
            ));
        }
        let fallback = self
            .config
            .models
            .image_fallback
            .as_deref()
            .unwrap_or_default();
        let effective_override = req
            .model
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .or_else(|| self.config.effective_image_gen());
        let (tier, model) = self.select_with_policy(
            Tier::ImageGen,
            effective_override,
            fallback,
            req.background,
            false,
        )?;
        let mut fell_back = tier == Tier::Fallback;
        let (model, mut out) = match self.image_once(&model, &req).await {
            Ok(out) => (model, out),
            Err(err) if !retry => return Err(err),
            Err(err) => match self.fallback_for(&err, &model, fallback) {
                Some(fb) => {
                    tracing::warn!(error = %crate::redact::redact(&err.to_string()), from = %crate::redact::redact(&model.to_string()), to = %crate::redact::redact(&fb.to_string()), "image generation failed; falling back");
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

    pub async fn generate_image_variants(
        &self,
        req: ImageVariantRequest,
    ) -> Result<ImageVariantResponse, RouterError> {
        if self.is_local_only(req.local_only) {
            return Err(RouterError::LocalOnlyPolicyBlocked(
                "Cloud image variant generation is blocked while Local-only privacy mode is active."
                    .to_string(),
            ));
        }
        let mut req = req;
        req.count = req.count.clamp(1, 6);
        let fallback = self
            .config
            .models
            .image_fallback
            .as_deref()
            .unwrap_or_default();
        let effective_override = req
            .model
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .or_else(|| self.config.effective_image_gen());
        let (tier, model) = self.select_with_policy(
            Tier::ImageGen,
            effective_override,
            fallback,
            req.background,
            false,
        )?;
        let mut fell_back = tier == Tier::Fallback;
        let (model, mut out) = match self
            .image_variants_once(&model, &req, &mut |_| Ok(()))
            .await
        {
            Ok(out) => (model, out),
            Err(err) => match self.fallback_for(&err, &model, fallback) {
                Some(fb) => {
                    tracing::warn!(
                        error = %crate::redact::redact(&err.to_string()),
                        from = %crate::redact::redact(&model.to_string()),
                        to = %crate::redact::redact(&fb.to_string()),
                        "image variant generation failed; falling back"
                    );
                    fell_back = true;
                    let out = self.image_variants_once(&fb, &req, &mut |_| Ok(())).await?;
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
        let count = out.images.len().max(1) as u64;
        let rec = self
            .db()
            .record_usage(&model.to_string(), tier_str, "image", 0, 0, count)?;
        out.model = model.to_string();
        out.cost_usd = rec.cost_usd;
        out.fell_back = fell_back;
        Ok(out)
    }

    pub(crate) async fn generate_private_image_variants(
        &self,
        model: &ModelRef,
        req: ImageVariantRequest,
        mut before_upload: impl FnMut(&[ReferenceImageInput]) -> Result<(), RouterError> + Send,
    ) -> Result<ImageVariantResponse, RouterError> {
        if self.is_local_only(req.local_only) {
            return Err(RouterError::ImageTransferBlocked(
                "Local-only privacy is active".into(),
            ));
        }
        if self.budget().enabled
            && self.budget().on_limit_reached == BudgetLimitAction::BlockCloud
            && self.level(&model.provider)? >= BudgetLevel::Exhausted
        {
            return Err(RouterError::BudgetExhausted {
                provider: model.provider.clone(),
            });
        }
        let mut out = self
            .image_variants_once(model, &req, &mut before_upload)
            .await?;
        let usage = self.db().record_usage(
            &model.to_string(),
            Tier::ImageGen.as_str(),
            "image",
            0,
            0,
            out.images.len().max(1) as u64,
        )?;
        out.cost_usd = usage.cost_usd;
        Ok(out)
    }

    async fn image_variants_once(
        &self,
        model: &ModelRef,
        req: &ImageVariantRequest,
        before_upload: &mut BeforeImageUpload<'_>,
    ) -> Result<ImageVariantResponse, RouterError> {
        match model.provider.as_str() {
            "openai" => self.openai_image_variants(model, req, before_upload).await,
            "gemini" => self.gemini_image_variants(model, req, before_upload).await,
            other => Err(RouterError::UnsupportedProvider(other.to_string())),
        }
    }

    // --- HTTP plumbing --------------------------------------------------------

    pub(crate) async fn post_json(
        &self,
        model: &ModelRef,
        url: String,
        auth: (&str, String),
        body: &Value,
    ) -> Result<Value, RouterError> {
        self.post_json_headers(model, url, &[auth], body).await
    }

    pub(crate) async fn post_json_headers(
        &self,
        model: &ModelRef,
        url: String,
        headers: &[(&str, String)],
        body: &Value,
    ) -> Result<Value, RouterError> {
        let name = model.to_string();
        let limit = self.config.runtime.error_body_limit;
        let mut req = self.dispatch_client(model)?.post(&url);
        for (k, v) in headers {
            req = req.header(*k, v);
        }
        let resp = req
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

    pub(crate) async fn post_bytes_headers(
        &self,
        model: &ModelRef,
        url: String,
        headers: &[(&str, String)],
        content_type: &str,
        body: Vec<u8>,
    ) -> Result<Value, RouterError> {
        let name = model.to_string();
        let limit = self.config.runtime.error_body_limit;
        let mut req = self.http.post(&url).header("content-type", content_type);
        for (k, v) in headers {
            req = req.header(*k, v);
        }
        let resp = req
            .body(body)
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

    pub(crate) async fn post_stream_headers(
        &self,
        model: &ModelRef,
        url: String,
        headers: &[(&str, String)],
        body: &Value,
    ) -> Result<reqwest::Response, RouterError> {
        let name = model.to_string();
        let limit = self.config.runtime.error_body_limit;
        let mut req = self.dispatch_client(model)?.post(&url);
        for (k, v) in headers {
            req = req.header(*k, v);
        }
        let resp = req
            .json(body)
            .send()
            .await
            .map_err(|e| RouterError::Network {
                model: name.clone(),
                message: clean(&e.to_string(), limit),
            })?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(RouterError::Http {
                model: name,
                status: status.as_u16(),
                body: clean(&text, limit),
            });
        }
        super::stream::model_started(model);
        Ok(resp)
    }

    pub(crate) fn invalid(model: &ModelRef, msg: &str) -> RouterError {
        RouterError::InvalidResponse {
            model: model.to_string(),
            message: msg.to_string(),
        }
    }
}
pub(super) fn decode_b64(model: &ModelRef, data: &str) -> Result<Vec<u8>, RouterError> {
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
    crate::storage::safe_fs::mkdir(dir)?;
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
    for index in 0..u64::MAX {
        let path = if index == 0 {
            dir.join(format!("{base}.{ext}"))
        } else {
            dir.join(format!("{base}-{index}.{ext}"))
        };
        match crate::storage::safe_fs::write_new(dir, &path, &image.bytes) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "Could not allocate an image artifact filename",
    ))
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
fn provider_probe_client() -> Result<reqwest::Client, reqwest::Error> {
    crate::config::locality::no_redirect_client()
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(10))
        .build()
}

pub async fn test_provider_connection(cfg: &Config, provider: &str) -> ProviderTestResult {
    test_provider_connection_with_overrides(cfg, provider, None, None).await
}

pub async fn test_provider_connection_with_overrides(
    cfg: &Config,
    provider: &str,
    base_url_override: Option<&str>,
    api_key_override: Option<&str>,
) -> ProviderTestResult {
    let provider_id = provider.trim().to_ascii_lowercase();
    let trimmed_base = base_url_override.map(str::trim).filter(|s| !s.is_empty());
    if let Some(url) = trimmed_base
        && (!crate::config::locality::permitted(url, provider_id == "ollama", false)
            || redact(url) != url)
    {
        return ProviderTestResult {
            provider: provider_id,
            ok: false,
            status_code: None,
            latency_ms: 0,
            key_source: None,
            masked_key: None,
            message: if provider == "ollama" {
                "Ollama requires a loopback URL".into()
            } else {
                "Invalid provider endpoint".into()
            },
        };
    }

    let trimmed_key = api_key_override.map(str::trim).filter(|s| !s.is_empty());
    let mut effective_cfg = cfg.clone();
    if let Some(url) = trimmed_base {
        effective_cfg
            .config
            .providers
            .entry(provider_id.clone())
            .or_default()
            .base_url = Some(url.to_string());
    }

    match provider_probe_client() {
        Ok(http) => {
            probe_provider_with_key(
                &http,
                &effective_cfg,
                &provider_id,
                &|k| std::env::var(k).ok(),
                trimmed_key,
                None,
            )
            .await
        }
        Err(error) => ProviderTestResult {
            provider: provider_id,
            ok: false,
            status_code: None,
            latency_ms: 0,
            key_source: None,
            masked_key: None,
            message: clean(&error.to_string(), cfg.config.runtime.error_body_limit),
        },
    }
}

pub(crate) async fn discover_cloud_models(
    cfg: &Config,
    provider: &str,
) -> Result<Vec<String>, crate::NexusError> {
    let http = provider_probe_client()
        .map_err(|error| clean(&error.to_string(), cfg.config.runtime.error_body_limit))?;
    let mut catalog = Err("Provider returned no model catalog".into());
    let result = probe_provider(
        &http,
        cfg,
        provider,
        &|k| std::env::var(k).ok(),
        Some(&mut catalog),
    )
    .await;
    if result.ok {
        catalog
    } else {
        Err(result.message.into())
    }
}

#[cfg(test)]
pub(crate) async fn test_provider_connection_with(
    http: &reqwest::Client,
    cfg: &Config,
    provider: &str,
    env: &impl Fn(&str) -> Option<String>,
) -> ProviderTestResult {
    probe_provider(http, cfg, provider, env, None).await
}

async fn probe_provider(
    http: &reqwest::Client,
    cfg: &Config,
    provider: &str,
    env: &impl Fn(&str) -> Option<String>,
    catalog: Option<&mut Result<Vec<String>, crate::NexusError>>,
) -> ProviderTestResult {
    probe_provider_with_key(http, cfg, provider, env, None, catalog).await
}

async fn probe_provider_with_key(
    http: &reqwest::Client,
    cfg: &Config,
    provider: &str,
    env: &impl Fn(&str) -> Option<String>,
    api_key_override: Option<&str>,
    catalog: Option<&mut Result<Vec<String>, crate::NexusError>>,
) -> ProviderTestResult {
    let provider_id = provider.trim().to_ascii_lowercase();
    let limit = cfg.config.runtime.error_body_limit;

    if provider_id == "ollama" {
        let started = Instant::now();
        let res = super::ollama::list_ollama_models(cfg).await;
        let latency_ms = started.elapsed().as_millis() as u64;
        return ProviderTestResult {
            provider: provider_id,
            ok: res.available,
            status_code: res.available.then_some(200),
            latency_ms,
            key_source: None,
            masked_key: None,
            message: res.message,
        };
    }

    if cfg.config.privacy.is_local_only_enforced() {
        return ProviderTestResult {
            provider: provider_id,
            ok: false,
            status_code: None,
            latency_ms: 0,
            key_source: None,
            masked_key: None,
            message: "Cloud provider test blocked by Local-only mode".into(),
        };
    }
    let (resolved_value, key_source) = if let Some(draft) = api_key_override {
        (draft.to_string(), Some("Draft".to_string()))
    } else if let Some(resolved) = cfg.resolve_api_key_with_env(&provider_id, env) {
        let source = match resolved.source {
            KeySource::Env => "Env",
            KeySource::AuthFile => "auth.json",
            KeySource::ConfigFile => "config.jsonc",
        }
        .to_string();
        (resolved.value, Some(source))
    } else {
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
    let masked_key = Some(mask_key_prefix(&resolved_value));

    if !matches!(provider_id.as_str(), "openai" | "gemini" | "anthropic") {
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

    let (url, headers): (String, Vec<(&'static str, String)>) = match provider_id.as_str() {
        "openai" => (
            format!("{base_url}/models"),
            vec![("authorization", format!("Bearer {resolved_value}"))],
        ),
        "gemini" => (
            format!(
                "{base_url}/models{}",
                if catalog.is_none() { "?pageSize=1" } else { "" }
            ),
            vec![("x-goog-api-key", resolved_value.clone())],
        ),
        "anthropic" => (
            format!(
                "{base_url}/models{}",
                if catalog.is_none() { "?limit=1" } else { "" }
            ),
            vec![
                ("x-api-key", resolved_value.clone()),
                ("anthropic-version", ANTHROPIC_VERSION.to_string()),
            ],
        ),
        _ => {
            return ProviderTestResult {
                provider: provider_id,
                ok: false,
                status_code: None,
                latency_ms: 0,
                key_source,
                masked_key,
                message: "Unsupported provider".into(),
            };
        }
    };

    let started = Instant::now();
    let request = |url: reqwest::Url| {
        headers
            .iter()
            .fold(http.get(url), |req, (key, value)| req.header(*key, value))
    };
    let Ok(url) = reqwest::Url::parse(&url) else {
        return ProviderTestResult {
            provider: provider_id,
            ok: false,
            status_code: None,
            latency_ms: 0,
            key_source,
            masked_key,
            message: "Invalid provider endpoint".into(),
        };
    };
    let req = request(url.clone());
    let response = req.send().await;
    let latency_ms = started.elapsed().as_millis() as u64;

    match response {
        Ok(resp) => {
            let status = resp.status();
            let code = status.as_u16();
            if status.is_success() {
                if let Some(catalog) = catalog {
                    *catalog = read_cloud_catalog(&provider_id, url, resp, request, limit).await;
                }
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

async fn read_cloud_catalog(
    provider: &str,
    url: reqwest::Url,
    mut response: reqwest::Response,
    request: impl Fn(reqwest::Url) -> reqwest::RequestBuilder,
    error_body_limit: usize,
) -> Result<Vec<String>, crate::NexusError> {
    let gemini = provider == "gemini";
    let key = if gemini { "models" } else { "data" };
    let mut models = Vec::new();
    let mut seen_cursors = std::collections::HashSet::new();
    for _ in 0..100 {
        let payload = response
            .json::<Value>()
            .await
            .map_err(|_| "Provider returned an invalid model catalog")?;
        let entries = payload[key]
            .as_array()
            .ok_or("Provider returned an invalid model catalog")?;
        models.extend(entries.iter().filter_map(|entry| {
            if gemini {
                if let Some(methods) = entry
                    .get("supportedGenerationMethods")
                    .and_then(Value::as_array)
                {
                    let supported = methods.iter().filter_map(Value::as_str).any(|method| {
                        matches!(
                            method,
                            "generateContent" | "embedContent" | "createDecision"
                        )
                    });
                    if !supported {
                        return None;
                    }
                }
                entry["name"].as_str()?.strip_prefix("models/")
            } else {
                entry["id"].as_str()
            }
            .map(str::to_owned)
        }));
        let (param, cursor) = if gemini {
            ("pageToken", payload["nextPageToken"].as_str())
        } else if provider == "anthropic" && payload["has_more"].as_bool().unwrap_or(false) {
            (
                "after_id",
                Some(
                    payload["last_id"]
                        .as_str()
                        .ok_or("Provider omitted its model catalog cursor")?,
                ),
            )
        } else {
            return Ok(models);
        };
        let Some(cursor) = cursor.filter(|cursor| !cursor.is_empty()) else {
            return Ok(models);
        };
        if !seen_cursors.insert(cursor.to_owned()) {
            return Err("Provider repeated its model catalog cursor".into());
        }
        let mut next = url.clone();
        next.query_pairs_mut().append_pair(param, cursor);
        response = request(next)
            .send()
            .await
            .map_err(|error| clean(&error.without_url().to_string(), error_body_limit))?;
        if !response.status().is_success() {
            return Err(format!(
                "Model catalog pagination failed (HTTP {})",
                response.status().as_u16()
            )
            .into());
        }
    }
    Err("Provider model catalog exceeded the pagination limit".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProviderConfig;
    use crate::config::ToolPermission;
    use crate::db::{UsageRecord, now_unix};
    use crate::mcp::McpManager;
    use crate::services::chat_service::*;
    use serde_json::json;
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

    fn configured_test_models() -> NexusConfig {
        NexusConfig {
            models: ModelTiers {
                triage: Some("openai/gpt-6-luna".into()),
                primary: Some("openai/gpt-6.1-terra".into()),
                planning: Some("openai/gpt-6.2-sol".into()),
                multimodal: Some("gemini/gemini-2.5-flash-lite".into()),
                image_gen: Some("openai/gpt-image-2.5-sunburst".into()),
                fallback: Some("gemini/gemini-3.8-flash".into()),
                image_fallback: Some("gemini/gemini-2.5-flash-image".into()),
            },
            routing: crate::config::RoutingConfig {
                local_inference: Some("ollama/llama3.2".into()),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    async fn fixture() -> Fixture {
        let server = MockServer::start().await;
        let mut config = configured_test_models();
        config.budget.monthly_usd.insert("openai".into(), 40.0);
        config.budget.monthly_usd.insert("gemini".into(), 10.0);
        config.budget.on_limit_reached = BudgetLimitAction::BlockCloud;
        for p in ["openai", "gemini", "anthropic", "ollama"] {
            config.providers.insert(
                p.into(),
                ProviderConfig {
                    api_key: None,
                    base_url: Some(server.uri()),
                    ..Default::default()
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

    #[tokio::test]
    async fn missing_slots_are_actionable_and_custom_models_execute_verbatim() {
        let mut fixture = fixture().await;
        fixture.router.config.models = ModelTiers::default();
        fixture.router.config.routing = crate::config::RoutingConfig::default();
        let result = fixture
            .router
            .chat(ChatRequest::new(Tier::Primary, Vec::new()))
            .await;
        let error = result.unwrap_err();
        assert!(matches!(error, RouterError::MissingModel("Primary Chat")));
        assert!(error.to_string().contains("Settings"));
        let image = fixture
            .router
            .generate_image(ImageRequest::new("castle"))
            .await;
        assert!(matches!(
            image,
            Err(RouterError::MissingModel("Image Generation"))
        ));
        let mut request = ChatRequest::new(Tier::Primary, Vec::new());
        request.local_only = true;
        assert!(matches!(
            fixture.router.chat(request).await,
            Err(RouterError::MissingModel("Local Inference"))
        ));

        fixture.router.config.models.primary = Some("openai/vendor/custom-chat".into());
        fixture
            .router
            .config
            .providers
            .get_mut("openai")
            .unwrap()
            .models
            .push("vendor/custom-chat".into());
        openai_ok("vendor/custom-chat", "custom reply")
            .expect(1)
            .mount(&fixture.server)
            .await;
        let response = fixture
            .router
            .chat(ChatRequest::new(Tier::Primary, Vec::new()))
            .await
            .unwrap();
        assert_eq!(response.model, "openai/vendor/custom-chat");
        assert_eq!(response.content, "custom reply");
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
    async fn budget_guard_policies_warn_downgrade_disabled_and_unlimited() {
        // 1. Warn policy proceeds on requested tier even at >= 100%
        let mut f = fixture().await;
        f.router.config.budget.on_limit_reached = BudgetLimitAction::Warn;
        spend(&f, "openai", 50.0);
        openai_ok("gpt-6.1-terra", "warned")
            .expect(1)
            .mount(&f.server)
            .await;
        let r = f
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap();
        assert_eq!(
            (r.tier, r.model.as_str()),
            (Tier::Primary, "openai/gpt-6.1-terra")
        );

        // 2. DowngradeTriage downgrades to triage when fallback is also exhausted
        let mut f2 = fixture().await;
        f2.router.config.budget.on_limit_reached = BudgetLimitAction::DowngradeTriage;
        spend(&f2, "openai", 50.0);
        spend(&f2, "gemini", 20.0);
        openai_ok("gpt-6-luna", "triaged")
            .expect(1)
            .mount(&f2.server)
            .await;
        let r2 = f2
            .router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap();
        assert_eq!(
            (r2.tier, r2.model.as_str()),
            (Tier::Triage, "openai/gpt-6-luna")
        );

        // 3. Disabled Budget Guard skips enforcement even under BlockCloud
        let mut f3 = fixture().await;
        f3.router.config.budget.enabled = false;
        f3.router.config.budget.on_limit_reached = BudgetLimitAction::BlockCloud;
        spend(&f3, "openai", 500.0);
        openai_ok("gpt-6.2-sol", "unlimited")
            .expect(1)
            .mount(&f3.server)
            .await;
        let r3 = f3
            .router
            .chat(ChatRequest::new(Tier::Planning, msgs()))
            .await
            .unwrap();
        assert_eq!(
            (r3.tier, r3.model.as_str()),
            (Tier::Planning, "openai/gpt-6.2-sol")
        );

        // 4. Unset monthly cap (None) skips enforcement even when enabled + BlockCloud
        let mut f4 = fixture().await;
        f4.router.config.budget.monthly_usd.remove("openai");
        spend(&f4, "openai", 500.0);
        openai_ok("gpt-6.2-sol", "no-cap")
            .expect(1)
            .mount(&f4.server)
            .await;
        let r4 = f4
            .router
            .chat(ChatRequest::new(Tier::Planning, msgs()))
            .await
            .unwrap();
        assert_eq!(
            (r4.tier, r4.model.as_str()),
            (Tier::Planning, "openai/gpt-6.2-sol")
        );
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
        let mut config = configured_test_models();
        config.budget.monthly_usd.insert("openai".into(), 40.0);
        config.budget.monthly_usd.insert("gemini".into(), 10.0);
        config.budget.on_limit_reached = BudgetLimitAction::BlockCloud;
        config.providers.insert(
            "openai".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(server.uri()),
                ..Default::default()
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
        req.model = Some("anthropic/claude-3-5-sonnet-latest".into());
        assert!(matches!(
            router.chat(req).await,
            Err(RouterError::MissingApiKey(ref p)) if p == "anthropic"
        ));
        let mut req = ChatRequest::new(Tier::Primary, msgs());
        req.model = Some("unknown/model".into());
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
    async fn explicit_image_alias_remaps_to_configured_target() {
        let mut f = fixture().await;
        f.router.config.routing.model_aliases.insert(
            "openai/gpt-image-1".into(),
            "openai/gpt-image-2.5-sunburst".into(),
        );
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
    fn resolve_model_id_applies_only_explicit_aliases() {
        let mut cfg = NexusConfig::default();
        assert_eq!(
            resolve_model_id(&cfg, "openai/gpt-image-1"),
            "openai/gpt-image-1"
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
        let mut config = configured_test_models();
        config.budget.monthly_usd.insert("openai".into(), 40.0);
        config.budget.monthly_usd.insert("gemini".into(), 10.0);
        config.budget.on_limit_reached = BudgetLimitAction::BlockCloud;
        config.providers.insert(
            "openai".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(format!("{}/custom-v1", server.uri())),
                ..Default::default()
            },
        );
        config
            .routing
            .model_aliases
            .insert("openai/legacy-chat".into(), "openai/gpt-6.1-terra".into());
        config.routing.model_aliases.insert(
            "openai/gpt-image-1".into(),
            "openai/gpt-image-2.6-sunburst".into(),
        );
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
            .respond_with(ResponseTemplate::new(400).set_body_string("12345678901234567890"))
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

        let mut config = configured_test_models();
        config.budget.monthly_usd.insert("openai".into(), 40.0);
        config.budget.monthly_usd.insert("gemini".into(), 10.0);
        config.budget.on_limit_reached = BudgetLimitAction::BlockCloud;
        for p in ["openai", "gemini"] {
            config.providers.insert(
                p.into(),
                ProviderConfig {
                    api_key: None,
                    base_url: Some(server.uri()),
                    ..Default::default()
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

        let openai_res = test_provider_connection_with(&http, &cfg, "openai", &no_env).await;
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

        let gemini_res = test_provider_connection_with(&http, &cfg, "gemini", &no_env).await;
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
        let missing_res = test_provider_connection_with(&http, &empty_cfg, "openai", &no_env).await;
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

        let mut cfg = NexusConfig::default();
        for srv in cfg.mcp_servers.values_mut() {
            srv.mode = Some(crate::config::McpServerMode::Mock);
            srv.synthetic = true;
        }
        let mcp = McpManager::from_config(&cfg);
        let resp = f
            .router
            .chat_with_mcp(
                AgenticChatRequest {
                    agent_id: Some("my-subscription".into()),
                    run_id: Some("Run #0100".into()),
                    project_name: None,
                    project_id: None,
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
                    enable_builtin_tools: false,
                    builtin_tool_policies: BTreeMap::new(),
                    temporary: false,
                    max_tool_calls: 5,
                    execution_budget_usd: Some(0.50),
                    background: false,
                    local_only: false,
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
                    project_id: None,
                    tier: Tier::Primary,
                    model: None,
                    temperature: None,
                    messages: vec![ChatMessage::user("loop")],
                    mcp_servers: vec!["gmail".into()],
                    tool_permissions: BTreeMap::new(),
                    enable_builtin_tools: false,
                    builtin_tool_policies: BTreeMap::new(),
                    temporary: false,
                    max_tool_calls: 0,
                    execution_budget_usd: Some(1.0),
                    background: false,
                    local_only: false,
                },
                &mcp,
            )
            .await
            .unwrap_err();
        assert!(matches!(
            err_calls,
            RouterError::MaxToolCallsExceeded { limit: 0 }
        ));

        // 2. execution_budget_usd = 0.001 rejects after first turn cost (~$0.0175)
        let err_budget = f
            .router
            .chat_with_mcp(
                AgenticChatRequest {
                    agent_id: None,
                    run_id: None,
                    project_name: None,
                    project_id: None,
                    tier: Tier::Primary,
                    model: None,
                    temperature: None,
                    messages: vec![ChatMessage::user("expensive")],
                    mcp_servers: vec!["gmail".into()],
                    tool_permissions: BTreeMap::new(),
                    enable_builtin_tools: false,
                    builtin_tool_policies: BTreeMap::new(),
                    temporary: false,
                    max_tool_calls: 5,
                    execution_budget_usd: Some(0.001),
                    background: false,
                    local_only: false,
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
    async fn chat_pauses_then_dispatches_scoped_mcp_on_first_try_and_pauses_when_exhausted() {
        use crate::approvals::{ApprovalDecision, ScopedApprovalConfigInput, resolve_mcp_approval};
        use wiremock::matchers::body_string_contains;

        let f = fixture().await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .and(body_string_contains(r#""role":"tool""#))
            .and(body_string_contains("updatedRows"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{"message": {"role": "assistant", "content": "Exported."}}],
                "usage": {"prompt_tokens": 100, "completion_tokens": 10}
            })))
            .expect(1)
            .mount(&f.server)
            .await;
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
            .expect(3)
            .mount(&f.server)
            .await;

        let mut cfg = NexusConfig::default();
        for srv in cfg.mcp_servers.values_mut() {
            srv.mode = Some(crate::config::McpServerMode::Mock);
            srv.synthetic = true;
        }
        let mcp =
            McpManager::from_config(&cfg).for_agent(Some(crate::config::AutonomyLevel::Autonomous));
        let req = AgenticChatRequest {
            agent_id: Some("my-subscription".into()),
            run_id: Some("Run #0421".into()),
            project_name: Some("Personal Finance".into()),
            project_id: None,
            tier: Tier::Primary,
            model: None,
            temperature: Some(0.2),
            messages: vec![ChatMessage::user(
                "Export my subscriptions to Google Sheets",
            )],
            mcp_servers: vec!["google-sheets".into()],
            tool_permissions: BTreeMap::from([(
                "google-sheets:append_rows".into(),
                ToolPermission::Ask,
            )]),
            enable_builtin_tools: false,
            builtin_tool_policies: BTreeMap::new(),
            temporary: false,
            max_tool_calls: 5,
            execution_budget_usd: Some(0.50),
            background: false,
            local_only: false,
        };
        let resp = f.router.chat_with_mcp(req.clone(), &mcp).await.unwrap();

        assert_eq!(resp.pending_approvals.len(), 1);
        let a = &resp.pending_approvals[0];
        assert_eq!(a.agent_id, "my-subscription");
        assert_eq!(a.run_id, "Run #0421");
        assert_eq!(a.server_id, "google-sheets");
        assert_eq!(a.tool_name, "append_rows");
        assert_eq!(a.status, crate::approvals::ApprovalStatus::Pending);
        assert_eq!(a.risk_level, crate::approvals::RiskLevel::High);
        assert!(
            resp.status_message
                .as_deref()
                .unwrap()
                .contains("Awaiting approval")
        );

        let approved = resolve_mcp_approval(
            &f.db,
            &mcp,
            a.id,
            ApprovalDecision::ApproveScoped,
            Some(&ScopedApprovalConfigInput {
                max_uses: Some(1),
                ..Default::default()
            }),
            false,
            None,
        )
        .await
        .unwrap();
        assert!(approved.executed);

        let continued = f.router.chat_with_mcp(req.clone(), &mcp).await.unwrap();
        assert!(continued.pending_approvals.is_empty());
        assert_eq!(continued.tool_calls[0].status, "approved_scoped");
        assert_eq!(continued.content, "Exported.");

        let next = f.router.chat_with_mcp(req, &mcp).await.unwrap();
        assert_eq!(next.pending_approvals.len(), 1);
        let db = f.db.lock().unwrap();
        let rules = crate::storage::scoped_approval_repo::list_scoped_approvals(&db, true).unwrap();
        assert_eq!(rules[0].uses_count, 1);
        assert!(!rules[0].active);
    }

    #[tokio::test]
    async fn local_only_requests_blocks_all_cloud_providers_and_routes_to_ollama() {
        let server = MockServer::start().await;
        let mut config = configured_test_models();
        config.budget.monthly_usd.insert("openai".into(), 40.0);
        config.budget.monthly_usd.insert("gemini".into(), 10.0);
        config.budget.on_limit_reached = BudgetLimitAction::BlockCloud;
        for p in ["openai", "gemini", "anthropic", "ollama"] {
            config.providers.insert(
                p.into(),
                ProviderConfig {
                    base_url: Some(server.uri()),
                    enabled: (p == "ollama").then_some(true),
                    ..Default::default()
                },
            );
        }
        config.privacy.local_only_requests = true;
        config.routing.local_inference = Some("ollama/llama3.2".into());

        let keys = BTreeMap::from([
            ("openai".into(), OPENAI_KEY.into()),
            ("gemini".into(), GEMINI_KEY.into()),
            ("anthropic".into(), "sk-ant-api03-testkey123456".into()),
        ]);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let router = Router::with_http_client(test_http(), config, keys, db);

        // Cloud endpoints MUST receive 0 calls even when a cloud model override is passed.
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/messages"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/models/gemini-2.5-flash-lite:generateContent"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .and(body_partial_json(json!({ "model": "llama3.2" })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": { "role": "assistant", "content": "strictly local" },
                "prompt_eval_count": 12,
                "eval_count": 6
            })))
            .expect(1)
            .mount(&server)
            .await;

        let mut req = ChatRequest::new(Tier::Planning, msgs());
        req.model = Some("openai/gpt-6.2-sol".into());
        let resp = router.chat(req).await.unwrap();
        assert_eq!(resp.model, "ollama/llama3.2");
        assert_eq!(resp.content, "strictly local");
        assert_eq!(resp.cost_usd, 0.0);

        // Image generation is also blocked under local-only policy.
        let img_err = router
            .generate_image(ImageRequest::new("castle"))
            .await
            .unwrap_err();
        assert!(matches!(img_err, RouterError::LocalOnlyPolicyBlocked(_)));
    }

    #[tokio::test]
    async fn local_only_fails_closed_when_ollama_unavailable_never_falling_back_to_cloud() {
        let server = MockServer::start().await;
        let mut config = configured_test_models();
        config.budget.monthly_usd.insert("openai".into(), 40.0);
        config.budget.monthly_usd.insert("gemini".into(), 10.0);
        config.budget.on_limit_reached = BudgetLimitAction::BlockCloud;
        for p in ["openai", "gemini", "anthropic", "ollama"] {
            config.providers.insert(
                p.into(),
                ProviderConfig {
                    base_url: Some(server.uri()),
                    enabled: (p == "ollama").then_some(true),
                    ..Default::default()
                },
            );
        }
        config.privacy.cloud_model_usage = false;
        let keys = BTreeMap::from([
            ("openai".into(), OPENAI_KEY.into()),
            ("gemini".into(), GEMINI_KEY.into()),
        ]);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let router = Router::with_http_client(test_http(), config, keys, db);

        // Cloud fallback must NEVER be called.
        Mock::given(method("POST"))
            .and(path("/models/gemini-3.8-flash:generateContent"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;

        // Ollama returns 503 Service Unavailable.
        Mock::given(method("POST"))
            .and(path("/api/chat"))
            .respond_with(ResponseTemplate::new(503).set_body_string("ollama down"))
            .expect(1)
            .mount(&server)
            .await;

        let err = router
            .chat(ChatRequest::new(Tier::Primary, msgs()))
            .await
            .unwrap_err();
        assert!(
            matches!(err, RouterError::LocalOnlyPolicyBlocked(_)),
            "expected LocalOnlyPolicyBlocked, got {err:?}"
        );
        let nexus_err = crate::NexusError::from(err);
        assert!(matches!(
            nexus_err,
            crate::NexusError::LocalOnlyPolicyBlocked(_)
        ));
    }

    #[tokio::test]
    async fn test_provider_connection_supports_anthropic_and_ollama() {
        use crate::config::{AuthStore, NexusPaths};
        use wiremock::matchers::query_param;

        let server = MockServer::start().await;
        let dir = tempfile::TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        paths.ensure_dirs().unwrap();

        let mut config = configured_test_models();
        config.budget.monthly_usd.insert("openai".into(), 40.0);
        config.budget.monthly_usd.insert("gemini".into(), 10.0);
        config.budget.on_limit_reached = BudgetLimitAction::BlockCloud;
        for p in ["anthropic", "ollama"] {
            config.providers.insert(
                p.into(),
                ProviderConfig {
                    base_url: Some(server.uri()),
                    enabled: (p == "ollama").then_some(true),
                    ..Default::default()
                },
            );
        }
        let mut auth = AuthStore::default();
        let ant_key = "sk-ant-api03-secretvalue12345";
        auth.set_api_key("anthropic", ant_key);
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
            .and(query_param("limit", "1"))
            .and(header("x-api-key", ant_key))
            .and(header("anthropic-version", ANTHROPIC_VERSION))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [] })))
            .expect(1)
            .mount(&server)
            .await;

        let ant_res = test_provider_connection_with(&http, &cfg, "anthropic", &no_env).await;
        assert!(ant_res.ok, "{ant_res:?}");
        assert_eq!(ant_res.masked_key.as_deref(), Some("sk-ant-••••••••"));
        assert_eq!(ant_res.key_source.as_deref(), Some("auth.json"));

        Mock::given(method("GET"))
            .and(path("/api/tags"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "models": [{ "name": "llama3.2:latest" }]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let ollama_res = test_provider_connection_with(&http, &cfg, "ollama", &no_env).await;
        assert!(ollama_res.ok, "{ollama_res:?}");
        assert!(ollama_res.message.contains("1 local model"));
        assert_eq!(ollama_res.masked_key, None);
    }

    #[tokio::test]
    async fn gemini_catalog_sync_filters_by_supported_generation_methods() {
        let server = MockServer::start().await;
        let dir = tempfile::TempDir::new().unwrap();
        let paths = crate::config::NexusPaths::from_root(dir.path());
        let mut config = NexusConfig::default();
        config.providers.insert(
            "gemini".into(),
            ProviderConfig {
                base_url: Some(server.uri()),
                enabled: Some(true),
                ..Default::default()
            },
        );
        let mut auth = crate::config::AuthStore::default();
        auth.set_api_key("gemini", "AIzaTestSyncKey12345");
        let cfg = Config {
            paths,
            config,
            auth,
        };

        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "models": [
                    { "name": "models/gemini-2.5-flash", "supportedGenerationMethods": ["generateContent", "countTokens"] },
                    { "name": "models/gemini-embedding-001", "supportedGenerationMethods": ["embedContent"] },
                    { "name": "models/gemini-decision-2", "supportedGenerationMethods": ["createDecision"] },
                    { "name": "models/gemini-4-live", "supportedGenerationMethods": ["bidiGenerateContent"] },
                    { "name": "models/genie-4", "supportedGenerationMethods": ["predictLongRunning"] },
                    { "name": "models/legacy-no-methods" }
                ]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let found = discover_cloud_models(&cfg, "gemini").await.unwrap();
        assert_eq!(
            found,
            vec![
                "gemini-2.5-flash",
                "gemini-embedding-001",
                "gemini-decision-2",
                "legacy-no-methods",
            ]
        );
    }
}
