use super::SCHEMA_FILE;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fmt;

pub use crate::domain::agent::{AutonomyLevel, SandboxNetworkMode};
pub use crate::domain::mcp::{McpServerMode, ToolPermission};
use crate::redact::mask_secret;
pub type ProvidersConfig = BTreeMap<String, ProviderConfig>;
pub type McpConfig = BTreeMap<String, McpServerConfig>;
pub type AuthConfig = AuthStore;
pub const DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const DEFAULT_ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com/v1";
pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434";
pub const DEFAULT_OLLAMA_EMBEDDING_MODEL: &str = "nomic-embed-text";
pub const DEFAULT_OPENAI_EMBEDDING_MODEL: &str = "text-embedding-3-small";
pub const DEFAULT_GEMINI_EMBEDDING_MODEL: &str = "gemini-embedding-001";
pub const DEFAULT_IMAGE_MODEL: &str = "openai/gpt-image-2.5-sunburst";
pub const DEFAULT_RETIRED_OPENAI_IMAGE_MODEL: &str = "openai/gpt-image-1";
pub const DEFAULT_ERROR_BODY_LIMIT: usize = 500;
pub const DEFAULT_MAX_LOG_BYTES_PER_RUN: usize = 2 * 1024 * 1024;
pub const DEFAULT_GRACEFUL_SHUTDOWN_SECS: u64 = 5;
pub const DEFAULT_CHAT_SESSION_IDLE_RESET_HOURS: u32 = 24;

/// Alias for [`NexusConfig`] with defaults resolved for runtime consumers.
pub type ResolvedConfig = NexusConfig;

/// Default endpoint URL for built-in providers.
pub fn default_provider_base_url(provider: &str) -> Option<&'static str> {
    match provider {
        "openai" => Some(DEFAULT_OPENAI_BASE_URL),
        "gemini" => Some(DEFAULT_GEMINI_BASE_URL),
        "anthropic" => Some(DEFAULT_ANTHROPIC_BASE_URL),
        "ollama" => Some(DEFAULT_OLLAMA_BASE_URL),
        _ => None,
    }
}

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

// ---------------------------------------------------------------------------
// Config schema (config.jsonc)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct OrchestratorConfig {
    pub worktree_root: Option<std::path::PathBuf>,
    /// Per-adapter CLI configuration keyed by adapter id (`codex`, `claude_code`, `antigravity`).
    #[serde(default)]
    pub adapters: BTreeMap<String, ExternalAdapterConfig>,
}

fn default_session_idle_reset_hours() -> u32 {
    DEFAULT_CHAT_SESSION_IDLE_RESET_HOURS
}

pub fn default_builtin_tool_policies() -> BTreeMap<String, ToolPermission> {
    BTreeMap::from([
        ("time_now".into(), ToolPermission::Allow),
        ("brain_search".into(), ToolPermission::Allow),
        ("brain_read".into(), ToolPermission::Allow),
        ("tasks_list".into(), ToolPermission::Allow),
        ("tasks_create".into(), ToolPermission::Ask),
        ("approvals_list".into(), ToolPermission::Allow),
        ("runtime_status".into(), ToolPermission::Allow),
        ("budget_status".into(), ToolPermission::Allow),
        ("usage_summary".into(), ToolPermission::Allow),
        ("agents_list".into(), ToolPermission::Allow),
        ("projects_list".into(), ToolPermission::Allow),
        ("project_read_file".into(), ToolPermission::Allow),
        ("project_search_files".into(), ToolPermission::Allow),
        ("git_status_diff".into(), ToolPermission::Allow),
        ("brain_write".into(), ToolPermission::Ask),
        ("tasks_update".into(), ToolPermission::Ask),
        ("image_generate".into(), ToolPermission::Allow),
        ("project_write_file".into(), ToolPermission::Ask),
        ("shell_run".into(), ToolPermission::Ask),
    ])
}

fn builtin_tool_policy_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "object",
        "properties": {
            "project_write_file": { "enum": ["ask", "deny"], "default": "ask" },
            "shell_run": { "enum": ["ask", "deny"], "default": "ask" },
            "builtin:project_write_file": { "enum": ["ask", "deny"] },
            "builtin:shell_run": { "enum": ["ask", "deny"] }
        },
        "additionalProperties": generator.subschema_for::<ToolPermission>()
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ChatConfig {
    pub auto_routing: AutoRoutingConfig,
    /// Maximum output tokens for each provider completion.
    #[schemars(range(min = 1, max = 16384))]
    pub max_output_tokens: u32,
    /// Hours of inactivity after which a fresh chat session starts (`0` disables auto-reset; non-zero clamped `1..=720`).
    #[serde(default = "default_session_idle_reset_hours")]
    #[schemars(range(min = 0, max = 720))]
    pub session_idle_reset_hours: u32,
    /// Enable governed local-first built-in tools in General Chat and Native Agents.
    #[serde(default = "default_true")]
    pub enable_builtin_tools: bool,
    /// Expose approval-only project writes and command inspection in General Chat.
    #[serde(default)]
    pub enable_coding_tools: bool,
    /// Per-tool permission overrides (`allow` | `ask` | `deny`) for built-in core tools.
    #[serde(default = "default_builtin_tool_policies")]
    #[schemars(schema_with = "builtin_tool_policy_schema")]
    pub builtin_tool_policies: BTreeMap<String, ToolPermission>,
}

impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            auto_routing: AutoRoutingConfig::default(),
            max_output_tokens: 8192,
            session_idle_reset_hours: DEFAULT_CHAT_SESSION_IDLE_RESET_HOURS,
            enable_builtin_tools: true,
            enable_coding_tools: false,
            builtin_tool_policies: default_builtin_tool_policies(),
        }
    }
}

fn default_min_retrieval_score() -> f32 {
    0.15
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct AutoRoutingConfig {
    pub enabled: bool,
    #[schemars(range(min = 1, max = 20))]
    pub top_k: usize,
    pub decision_provider: Option<String>,
    pub decision_model: Option<String>,
    #[schemars(range(min = 0.1, max = 1.0))]
    pub decision_threshold: f32,
    #[serde(default = "default_min_retrieval_score")]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub min_retrieval_score: f32,
    #[schemars(range(min = 500, max = 30000))]
    pub timeout_ms: u64,
    pub local_fallback_mode: LocalRoutingFallback,
    #[serde(skip_serializing)]
    #[schemars(skip)]
    pub use_triage_model: bool,
    #[serde(skip_serializing)]
    #[schemars(skip)]
    pub high_confidence_threshold: f32,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub min_margin: f32,
    #[serde(skip_serializing)]
    #[schemars(skip)]
    pub low_confidence_threshold: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LocalRoutingFallback {
    #[default]
    OllamaThenGeneral,
    VectorThreshold,
    GeneralOnly,
}

impl Default for AutoRoutingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            top_k: 8,
            decision_provider: None,
            decision_model: None,
            decision_threshold: 0.65,
            min_retrieval_score: default_min_retrieval_score(),
            timeout_ms: 5000,
            local_fallback_mode: LocalRoutingFallback::default(),
            use_triage_model: true,
            high_confidence_threshold: 0.62,
            min_margin: 0.15,
            low_confidence_threshold: 0.25,
        }
    }
}

/// Root of `config.jsonc`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct NexusConfig {
    pub orchestrator: OrchestratorConfig,
    #[serde(default)]
    pub chat: ChatConfig,
    /// Path/URL of the JSON schema (editor autocomplete only).
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Provider settings keyed by provider id (`openai`, `gemini`, ...).
    pub providers: ProvidersConfig,
    /// Model assignment per routing tier.
    pub models: ModelTiers,
    /// Monthly budget caps and thresholds.
    pub budget: BudgetConfig,
    /// Model alias mappings and routing overrides.
    pub routing: RoutingConfig,
    /// Runtime operational limits.
    pub runtime: RuntimeConfig,
    /// Configured MCP servers keyed by server id (`gmail`, `google-sheets`, ...).
    #[serde(default = "default_mcp_servers")]
    pub mcp_servers: McpConfig,
    /// Proactive scheduled jobs.
    #[serde(default = "default_scheduled_jobs")]
    pub schedules: Vec<ScheduledJobConfig>,
    /// Desktop & in-app notification preferences and Quiet Hours.
    #[serde(default)]
    pub notifications: NotificationsConfig,
    /// Per-adapter overrides for external CLI agents (`codex`, `claude_code`, `antigravity`).
    #[serde(default)]
    pub external_adapters: BTreeMap<String, ExternalAdapterConfig>,
    /// Global Governed Autonomy & action permission matrix.
    #[serde(default)]
    pub governance: GovernanceConfig,
    /// Model privacy & local-only inference policy flags.
    #[serde(default)]
    pub privacy: PrivacyConfig,
    #[serde(default)]
    pub profile: ProfileConfig,
    /// Desktop UI & Global Quick Bar preferences.
    #[serde(default)]
    pub preferences: PreferencesConfig,
    /// Semantic Personal Brain indexing & hybrid retrieval configuration.
    #[serde(default)]
    pub memory: MemoryConfig,
    /// Desktop auto-updater channel and startup behavior.
    #[serde(default)]
    pub updates: UpdateConfig,
    /// Generative image & Asset Variants configuration.
    #[serde(default)]
    pub generative: GenerativeConfig,
    /// Scheduled local backup & retention policy configuration.
    #[serde(default)]
    pub backup: BackupConfig,
}

impl Default for NexusConfig {
    fn default() -> Self {
        let mut providers = BTreeMap::new();
        providers.insert(
            "openai".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(DEFAULT_OPENAI_BASE_URL.into()),
                monthly_budget_usd: None,
                enabled: None,
                models: Vec::new(),
            },
        );
        providers.insert(
            "gemini".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(DEFAULT_GEMINI_BASE_URL.into()),
                monthly_budget_usd: None,
                enabled: None,
                models: Vec::new(),
            },
        );
        providers.insert(
            "anthropic".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(DEFAULT_ANTHROPIC_BASE_URL.into()),
                monthly_budget_usd: None,
                enabled: None,
                models: Vec::new(),
            },
        );
        providers.insert(
            "ollama".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(DEFAULT_OLLAMA_BASE_URL.into()),
                monthly_budget_usd: None,
                enabled: Some(true),
                models: Vec::new(),
            },
        );
        Self {
            schema: Some(format!("./{SCHEMA_FILE}")),
            providers,
            models: ModelTiers::default(),
            budget: BudgetConfig::default(),
            routing: RoutingConfig::default(),
            runtime: RuntimeConfig::default(),
            mcp_servers: default_mcp_servers(),
            schedules: default_scheduled_jobs(),
            notifications: NotificationsConfig::default(),
            external_adapters: BTreeMap::new(),
            governance: GovernanceConfig::default(),
            privacy: PrivacyConfig::default(),
            profile: ProfileConfig::default(),
            preferences: PreferencesConfig::default(),
            orchestrator: Default::default(),
            chat: ChatConfig::default(),
            memory: MemoryConfig::default(),
            updates: UpdateConfig::default(),
            generative: GenerativeConfig::default(),
            backup: BackupConfig::default(),
        }
    }
}

impl NexusConfig {
    /// Ensures built-in providers exist and fills any missing/blank `baseUrl` with defaults.
    pub fn apply_defaults(&mut self) {
        for provider in ["openai", "gemini", "anthropic", "ollama"] {
            let entry = self.providers.entry(provider.into()).or_default();
            let missing_or_blank = entry
                .base_url
                .as_deref()
                .map(|u| u.trim().is_empty())
                .unwrap_or(true);
            if missing_or_blank {
                entry.base_url = default_provider_base_url(provider).map(str::to_string);
            }
            if provider == "ollama" && entry.enabled.is_none() {
                entry.enabled = Some(true);
            }
            if let Some(cap) = entry.monthly_budget_usd {
                if !cap.is_finite() || cap <= 0.0 {
                    entry.monthly_budget_usd = None;
                } else {
                    entry.monthly_budget_usd = Some(cap.clamp(0.01, 100_000.0));
                }
            }
        }
        for (id, cfg) in default_mcp_servers() {
            self.mcp_servers.entry(id).or_insert(cfg);
        }
        if let Some(drive) = self.mcp_servers.get_mut("google-drive") {
            drive
                .permissions
                .entry("list_folder".into())
                .or_insert(ToolPermission::Allow);
        }
        for (provider, cfg) in &self.providers {
            if let Some(cap) = cfg.monthly_budget_usd
                && cap.is_finite()
                && cap > 0.0
            {
                self.budget
                    .monthly_usd
                    .entry(provider.clone())
                    .or_insert(cap.clamp(0.01, 100_000.0));
            }
        }
        self.budget.normalize();
        self.governance
            .action_matrix
            .entry("transferPrivateReferenceImages".into())
            .or_insert(ToolPermission::Ask);
        self.generative.default_variant_count = self.generative.default_variant_count.clamp(1, 6);
        self.backup.retention_count = self.backup.retention_count.clamp(1, 30);
        self.preferences.scale = normalize_ui_scale(self.preferences.scale);
        let auto = &mut self.chat.auto_routing;
        auto.top_k = auto.top_k.clamp(1, 20);
        auto.decision_threshold = auto.decision_threshold.clamp(0.1, 1.0);
        auto.min_retrieval_score = auto.min_retrieval_score.clamp(0.0, 1.0);
        auto.timeout_ms = auto.timeout_ms.clamp(500, 30_000);
        auto.high_confidence_threshold = auto.high_confidence_threshold.clamp(0.1, 1.0);
        auto.min_margin = auto.min_margin.clamp(0.0, 1.0);
        auto.low_confidence_threshold = auto.low_confidence_threshold.clamp(0.0, 1.0);
        if self.chat.session_idle_reset_hours > 0 {
            self.chat.session_idle_reset_hours = self.chat.session_idle_reset_hours.clamp(1, 720);
        }
        for (tool, perm) in default_builtin_tool_policies() {
            self.chat.builtin_tool_policies.entry(tool).or_insert(perm);
        }
    }

    /// Resolves the trimmed base URL for `provider`, falling back to built-in defaults.
    pub fn provider_base_url(&self, provider: &str) -> Option<&str> {
        self.providers
            .get(provider)
            .and_then(|p| p.base_url.as_deref())
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .or_else(|| default_provider_base_url(provider))
    }

    /// Effective default image generation model, preferring an explicit `routing.imageGen` override.
    pub fn effective_image_gen(&self) -> Option<&str> {
        configured_model(&self.routing.image_gen)
            .or_else(|| configured_model(&self.models.image_gen))
    }

    /// Resolves per-adapter configuration preferring `orchestrator.adapters.<id>`
    /// over legacy `externalAdapters.<id>`.
    pub fn adapter_config(&self, adapter: &str) -> Option<&ExternalAdapterConfig> {
        self.orchestrator
            .adapters
            .get(adapter)
            .or_else(|| self.external_adapters.get(adapter))
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ProviderConfig {
    /// User-managed model IDs for this provider.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<ProviderModelEntry>,
    /// API key. Prefer `{env:VAR_NAME}` or `auth.json` over a literal value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// Optional custom endpoint (proxies, compatible gateways, local Ollama).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Optional provider monthly budget cap in USD (e.g., Anthropic).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monthly_budget_usd: Option<f64>,
    /// Whether this provider is enabled (used for local Ollama).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

impl ProviderConfig {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }
}

impl fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderConfig")
            .field("api_key", &self.api_key.as_deref().map(mask_secret))
            .field("base_url", &self.base_url)
            .field("monthly_budget_usd", &self.monthly_budget_usd)
            .field("enabled", &self.enabled)
            .field("models", &self.models)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ModelCapability {
    Text,
    Image,
    Embedding,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogModel {
    pub id: String,
    #[serde(default)]
    pub capabilities: Option<Vec<ModelCapability>>,
}

impl CatalogModel {
    pub fn effective_capabilities(&self) -> Vec<ModelCapability> {
        self.capabilities.clone().unwrap_or_else(|| {
            let id = self.id.to_ascii_lowercase();
            vec![if id.contains("embed") {
                ModelCapability::Embedding
            } else if id.contains("image") || id.contains("imagen") {
                ModelCapability::Image
            } else {
                ModelCapability::Text
            }]
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ProviderModelEntry {
    Id(String),
    Tagged(CatalogModel),
}

impl From<&str> for ProviderModelEntry {
    fn from(id: &str) -> Self {
        Self::Id(id.into())
    }
}

pub fn normalize_catalog(
    provider: &str,
    entries: impl IntoIterator<Item = ProviderModelEntry>,
) -> Result<Vec<CatalogModel>, &'static str> {
    let prefix = format!("{provider}/");
    let mut models: Vec<CatalogModel> = Vec::new();
    let mut indexes = HashMap::new();
    for entry in entries {
        let mut model = match entry {
            ProviderModelEntry::Id(id) => CatalogModel {
                id,
                capabilities: None,
            },
            ProviderModelEntry::Tagged(model) => model,
        };
        let trimmed = model.id.trim();
        let id = trimmed.trim_start_matches(&prefix);
        if id.is_empty()
            || model.id.chars().any(char::is_control)
            || id.chars().any(char::is_whitespace)
            || crate::redact::redact(id) != id
        {
            return Err("Invalid model ID");
        }
        model.id = id.into();
        let index: usize = *indexes.entry(model.id.clone()).or_insert(models.len());
        if let Some(existing) = models.get_mut(index) {
            if let Some(capabilities) = model.capabilities {
                let tags = existing.capabilities.get_or_insert_with(Vec::new);
                for tag in capabilities {
                    if !tags.contains(&tag) {
                        tags.push(tag);
                    }
                }
            }
        } else {
            if let Some(tags) = &mut model.capabilities {
                let mut unique = Vec::new();
                for tag in tags.drain(..) {
                    if !unique.contains(&tag) {
                        unique.push(tag);
                    }
                }
                *tags = unique;
            }
            models.push(model);
        }
    }
    Ok(models)
}

pub fn configured_model(model: &Option<String>) -> Option<&str> {
    model.as_deref().map(str::trim).filter(|id| !id.is_empty())
}

pub fn validate_model_slot(value: &str) -> Result<Option<String>, &'static str> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if !value
        .split_once('/')
        .is_some_and(|(provider, id)| !provider.is_empty() && !id.is_empty())
        || value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
        || crate::redact::redact(value) != value
    {
        return Err("Enter a model ID in provider/model format");
    }
    Ok(Some(value.to_owned()))
}

/// Model per routing tier, as `provider/model`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ModelTiers {
    pub triage: Option<String>,
    pub primary: Option<String>,
    pub planning: Option<String>,
    pub multimodal: Option<String>,
    pub image_gen: Option<String>,
    pub fallback: Option<String>,
    pub image_fallback: Option<String>,
}

/// Model alias mappings and routing overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RoutingConfig {
    pub model_aliases: HashMap<String, String>,
    pub image_gen: Option<String>,
    pub local_inference: Option<String>,
}

/// Model privacy & local-only inference policy flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct PrivacyConfig {
    /// Allow routing requests to cloud providers (`openai`, `gemini`, `anthropic`).
    #[serde(default = "default_true")]
    pub cloud_model_usage: bool,
    /// Strictly block all outbound cloud model calls and route exclusively to local Ollama.
    #[serde(default)]
    pub local_only_requests: bool,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            cloud_model_usage: true,
            local_only_requests: false,
        }
    }
}

impl PrivacyConfig {
    /// Returns `true` when cloud providers must be blocked in favor of local Ollama.
    pub fn is_local_only_enforced(&self) -> bool {
        self.local_only_requests || !self.cloud_model_usage
    }
}

fn default_true() -> bool {
    true
}

fn default_error_body_limit() -> usize {
    DEFAULT_ERROR_BODY_LIMIT
}

fn default_max_concurrent_runs() -> u8 {
    2
}

fn default_max_log_bytes_per_run() -> usize {
    DEFAULT_MAX_LOG_BYTES_PER_RUN
}

fn default_sandbox_image() -> String {
    "ubuntu:24.04".into()
}

fn default_sandbox_memory_mb() -> u64 {
    2048
}

fn default_sandbox_cpu_limit() -> f32 {
    2.0
}

/// Supported local container engines for isolated sandbox runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ContainerEngine {
    #[default]
    Docker,
    Podman,
}

impl ContainerEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Docker => "docker",
            Self::Podman => "podman",
        }
    }

    pub fn binary_name(self) -> &'static str {
        self.as_str()
    }
}

/// Hardened Docker / Podman container sandbox configuration (`runtime.sandbox`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct SandboxConfig {
    /// Enable container sandbox runtime by default for sandboxed agents.
    #[serde(default)]
    pub enabled: bool,
    /// Container CLI engine (`docker` or `podman`).
    #[serde(default)]
    pub engine: ContainerEngine,
    /// Default OCI image used when an agent does not override `sandbox_image`.
    #[serde(default = "default_sandbox_image")]
    pub default_image: String,
    /// Default container network isolation (`none` for zero-egress, or `bridge`).
    #[serde(default)]
    pub network_mode: SandboxNetworkMode,
    /// Container memory cap in MiB.
    #[serde(default = "default_sandbox_memory_mb")]
    pub memory_limit_mb: u64,
    /// Container CPU core limit.
    #[serde(default = "default_sandbox_cpu_limit")]
    pub cpu_limit: f32,
    /// Mount container root filesystem as read-only (`--read-only` + bounded `/tmp` tmpfs).
    #[serde(default = "default_true")]
    pub read_only_rootfs: bool,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            engine: ContainerEngine::Docker,
            default_image: default_sandbox_image(),
            network_mode: SandboxNetworkMode::None,
            memory_limit_mb: default_sandbox_memory_mb(),
            cpu_limit: default_sandbox_cpu_limit(),
            read_only_rootfs: true,
        }
    }
}

/// Remote NEXUS Server worker endpoint configuration (`runtime.remoteServers`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RemoteRuntimeConfig {
    /// Stable identifier referenced by agents (`remote_server_id`).
    pub id: String,
    /// Human-readable server label.
    pub name: String,
    /// Base URL (e.g. `https://worker.lan:7420` or `http://127.0.0.1:7420`).
    pub url: String,
    /// Whether this remote runtime is active.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Verify TLS certificates on HTTPS connections.
    #[serde(default = "default_true")]
    pub tls_verify: bool,
    /// Token reference (`auth:remote:<id>` or `{env:VAR_NAME}` — never a raw `nxr_*` token).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_token_ref: Option<String>,
    /// Allow this RFC1918 IPv4 literal in Local-only mode. Defaults to false (loopback only).
    #[serde(default)]
    pub allow_local_lan: bool,
}

impl Default for RemoteRuntimeConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            url: String::new(),
            enabled: true,
            tls_verify: true,
            auth_token_ref: None,
            allow_local_lan: false,
        }
    }
}

impl fmt::Debug for RemoteRuntimeConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteRuntimeConfig")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("url", &self.url)
            .field("enabled", &self.enabled)
            .field("tls_verify", &self.tls_verify)
            .field(
                "auth_token_ref",
                &self.auth_token_ref.as_deref().map(mask_secret),
            )
            .field("allow_local_lan", &self.allow_local_lan)
            .finish()
    }
}

/// Runtime operational limits and desktop daemon behavior.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RuntimeConfig {
    /// Maximum character count retained from upstream error bodies.
    #[serde(default = "default_error_body_limit")]
    pub error_body_limit: usize,
    /// Launch NEXUS automatically at OS login.
    #[serde(default)]
    pub start_at_login: bool,
    /// Keep NEXUS running in the system tray when the main window is closed.
    #[serde(default = "default_true")]
    pub continue_in_tray: bool,
    /// Maximum concurrent external agent / goal runs allowed.
    #[serde(default = "default_max_concurrent_runs")]
    pub max_concurrent_runs: u8,
    /// Enable local 127.0.0.1 Axum bridge server for IDE/External Agents.
    #[serde(default = "default_true")]
    pub bridge_enabled: bool,
    /// Local Axum bridge TCP port (`0` selects an available ephemeral localhost port).
    #[serde(default)]
    pub bridge_port: u16,
    /// Maximum bytes written per external run log file (`logs/runs/<run_id>.log`, default 2 MiB).
    #[serde(default = "default_max_log_bytes_per_run")]
    pub max_log_bytes_per_run: usize,
    /// Local Docker/Podman container sandbox settings.
    #[serde(default)]
    pub sandbox: SandboxConfig,
    /// Configured remote NEXUS Server workers.
    #[serde(default)]
    pub remote_servers: Vec<RemoteRuntimeConfig>,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            error_body_limit: DEFAULT_ERROR_BODY_LIMIT,
            start_at_login: false,
            continue_in_tray: true,
            max_concurrent_runs: 2,
            bridge_enabled: true,
            bridge_port: 0,
            max_log_bytes_per_run: DEFAULT_MAX_LOG_BYTES_PER_RUN,
            sandbox: SandboxConfig::default(),
            remote_servers: Vec::new(),
        }
    }
}

pub fn default_action_matrix() -> BTreeMap<String, ToolPermission> {
    BTreeMap::from([
        ("local_file_read".into(), ToolPermission::Allow),
        ("local_file_write".into(), ToolPermission::Ask),
        ("terminal_shell".into(), ToolPermission::Ask),
        ("git_operations".into(), ToolPermission::Ask),
        ("external_cloud_read".into(), ToolPermission::Allow),
        ("external_cloud_write".into(), ToolPermission::Ask),
        ("transferPrivateReferenceImages".into(), ToolPermission::Ask),
    ])
}

fn default_max_reference_image_bytes() -> u64 {
    10_485_760
}

fn default_variant_count() -> u8 {
    4
}

/// Generative Asset Variants & Reference Image pipeline settings (`generative`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct GenerativeConfig {
    /// Maximum allowed reference image size in bytes (default 10 MiB).
    #[serde(default = "default_max_reference_image_bytes")]
    pub max_reference_image_bytes: u64,
    /// Default number of variants generated per run (clamped 1..=6).
    #[serde(default = "default_variant_count")]
    pub default_variant_count: u8,
    /// Strip EXIF/metadata chunks from local reference images prior to cloud upload.
    #[serde(default = "default_true")]
    pub strip_exif_on_upload: bool,
}

impl Default for GenerativeConfig {
    fn default() -> Self {
        Self {
            max_reference_image_bytes: default_max_reference_image_bytes(),
            default_variant_count: default_variant_count(),
            strip_exif_on_upload: true,
        }
    }
}

/// Global Governed Autonomy policy and action permission matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct GovernanceConfig {
    pub autonomy_level: AutonomyLevel,
    #[serde(default = "default_action_matrix")]
    pub action_matrix: BTreeMap<String, ToolPermission>,
    pub max_tool_calls: u32,
    pub max_duration_mins: u32,
}

impl Default for GovernanceConfig {
    fn default() -> Self {
        Self {
            autonomy_level: AutonomyLevel::Adaptive,
            action_matrix: default_action_matrix(),
            max_tool_calls: 12,
            max_duration_mins: 30,
        }
    }
}

fn default_quick_bar_shortcut() -> String {
    "CommandOrControl+Shift+Space".into()
}

fn default_ui_scale() -> f32 {
    1.0
}

fn default_backup_retention_count() -> u8 {
    5
}

pub fn normalize_ui_scale(raw: f32) -> f32 {
    if !raw.is_finite() {
        1.0
    } else if raw <= 0.95 {
        0.9
    } else if raw >= 1.05 {
        1.1
    } else {
        1.0
    }
}

/// Appearance theme preference for desktop UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    Dark,
    Light,
    System,
}

impl ThemePreference {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }
}

/// Interface spacing density preference for desktop UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DensityPreference {
    #[default]
    Comfortable,
    Compact,
}

impl DensityPreference {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }
}

/// Automatic scheduled backup cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BackupFrequency {
    Daily,
    #[default]
    Weekly,
}

impl BackupFrequency {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
        }
    }
}

/// Scheduled local backup & retention configuration (`backup` in `config.jsonc`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct BackupConfig {
    /// Enable automatic scheduled local backups via ProactiveScheduler.
    #[serde(default)]
    pub auto_enabled: bool,
    /// Backup cadence (`daily` or `weekly`).
    #[serde(default)]
    pub frequency: BackupFrequency,
    /// Number of newest archives to keep (clamped `1..=30`).
    #[serde(default = "default_backup_retention_count")]
    pub retention_count: u8,
    /// Optional custom backup directory (defaults to `<xdg_config_dir>/backups`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
}

impl Default for BackupConfig {
    fn default() -> Self {
        Self {
            auto_enabled: false,
            frequency: BackupFrequency::Weekly,
            retention_count: default_backup_retention_count(),
            directory: None,
        }
    }
}

/// Local workspace identity and display preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ProfileConfig {
    pub display_name: String,
    pub workspace_subtitle: String,
    pub timezone: String,
    pub display_currency: String,
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            display_name: "Local User".into(),
            workspace_subtitle: "Personal Workspace".into(),
            timezone: "system".into(),
            display_currency: "USD".into(),
        }
    }
}

/// Desktop preferences including appearance, chat UX, and Global Quick Bar shortcut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct PreferencesConfig {
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub density: DensityPreference,
    /// Root UI font scale (`0.9`, `1.0`, or `1.1`).
    #[serde(default = "default_ui_scale")]
    pub scale: f32,
    #[serde(default)]
    pub reduce_motion: bool,
    #[serde(default = "default_true")]
    pub chat_enter_to_send: bool,
    #[serde(default)]
    pub chat_expand_summary_by_default: bool,
    #[serde(default)]
    pub default_temporary_chat: bool,
    #[serde(default = "default_quick_bar_shortcut")]
    pub quick_bar_shortcut: String,
}

impl Default for PreferencesConfig {
    fn default() -> Self {
        Self {
            theme: ThemePreference::Dark,
            density: DensityPreference::Comfortable,
            scale: default_ui_scale(),
            reduce_motion: false,
            chat_enter_to_send: true,
            chat_expand_summary_by_default: false,
            default_temporary_chat: false,
            quick_bar_shortcut: default_quick_bar_shortcut(),
        }
    }
}

/// Embedding provider preference for Personal Brain semantic search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum EmbeddingProvider {
    #[default]
    Auto,
    Ollama,
    Gemini,
    Openai,
    Disabled,
}

impl EmbeddingProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Ollama => "ollama",
            Self::Gemini => "gemini",
            Self::Openai => "openai",
            Self::Disabled => "disabled",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "ollama" => Some(Self::Ollama),
            "gemini" => Some(Self::Gemini),
            "openai" => Some(Self::Openai),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

fn default_chunk_size_chars() -> usize {
    1200
}

fn default_chunk_overlap_chars() -> usize {
    200
}

fn default_memory_top_k() -> usize {
    5
}

fn default_memory_min_score() -> f32 {
    0.25
}

fn default_memory_max_context_tokens() -> usize {
    2000
}

/// Semantic Personal Brain indexing & hybrid retrieval configuration (`memory` in `config.jsonc`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct MemoryConfig {
    /// Enable semantic vector + FTS5 hybrid search over Personal Brain Markdown files.
    #[serde(default = "default_true")]
    pub semantic_search_enabled: bool,
    /// Preferred embedding provider (`auto` prefers Ollama when local-only or reachable).
    #[serde(default)]
    pub embedding_provider: EmbeddingProvider,
    /// Optional explicit embedding model override (e.g. `nomic-embed-text`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding_model: Option<String>,
    /// Target maximum chunk size in characters.
    #[serde(default = "default_chunk_size_chars")]
    pub chunk_size_chars: usize,
    /// Overlap in characters preserved across adjacent chunks.
    #[serde(default = "default_chunk_overlap_chars")]
    pub chunk_overlap_chars: usize,
    /// Default number of ranked memory chunks returned by search.
    #[serde(default = "default_memory_top_k")]
    pub top_k: usize,
    /// Minimum normalized relevance score `[0.0, 1.0]` for retrieved hits.
    #[serde(default = "default_memory_min_score")]
    pub min_score: f32,
    /// Maximum total estimated tokens injected into prompts from retrieved brain chunks.
    #[serde(default = "default_memory_max_context_tokens")]
    pub max_context_tokens: usize,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            semantic_search_enabled: true,
            embedding_provider: EmbeddingProvider::Auto,
            embedding_model: None,
            chunk_size_chars: default_chunk_size_chars(),
            chunk_overlap_chars: default_chunk_overlap_chars(),
            top_k: default_memory_top_k(),
            min_score: default_memory_min_score(),
            max_context_tokens: default_memory_max_context_tokens(),
        }
    }
}

/// Policy applied when a cloud provider reaches 100% of its configured monthly budget cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetLimitAction {
    Warn,
    #[default]
    DowngradeTriage,
    BlockCloud,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct BudgetConfig {
    /// Master switch enabling Budget Guard enforcement for providers with a cap.
    pub enabled: bool,
    /// UTC day of month (1–28) on which the billing cycle resets.
    pub billing_cycle_day: u8,
    /// Percentage (1–99) at which `planning` downgrades to `primary`.
    pub downgrade_at_percent: u8,
    /// Percentage (1–100, >= `downgradeAtPercent`) at which background jobs pause and chat drops to `triage`.
    pub pause_background_at_percent: u8,
    /// Action taken when a capped provider reaches 100% of its monthly cap.
    pub on_limit_reached: BudgetLimitAction,
    /// Monthly cap per provider id in USD (omitted/empty = no limit, spend is still tracked).
    pub monthly_usd: BTreeMap<String, f64>,
    /// Legacy fraction (0–1) kept in sync with `downgradeAtPercent`.
    pub downgrade_threshold: f64,
    /// Legacy fraction (0–1) kept in sync with `pauseBackgroundAtPercent`.
    pub pause_threshold: f64,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            billing_cycle_day: 1,
            downgrade_at_percent: 75,
            pause_background_at_percent: 90,
            on_limit_reached: BudgetLimitAction::DowngradeTriage,
            monthly_usd: BTreeMap::from([("openai".into(), 40.0), ("gemini".into(), 10.0)]),
            downgrade_threshold: 0.75,
            pause_threshold: 0.90,
        }
    }
}

impl BudgetConfig {
    /// Clamps and reconciles percentage fields with legacy fraction thresholds and sanitizes caps.
    pub fn normalize(&mut self) {
        self.billing_cycle_day = self.billing_cycle_day.clamp(1, 28);
        if self.downgrade_at_percent == 75
            && self.downgrade_threshold.is_finite()
            && (self.downgrade_threshold - 0.75).abs() > 1e-6
        {
            self.downgrade_at_percent = (self.downgrade_threshold * 100.0).round() as u8;
        }
        if self.pause_background_at_percent == 90
            && self.pause_threshold.is_finite()
            && (self.pause_threshold - 0.90).abs() > 1e-6
        {
            self.pause_background_at_percent = (self.pause_threshold * 100.0).round() as u8;
        }
        self.downgrade_at_percent = self.downgrade_at_percent.clamp(1, 99);
        self.pause_background_at_percent = self
            .pause_background_at_percent
            .clamp(self.downgrade_at_percent, 100);
        self.downgrade_threshold = f64::from(self.downgrade_at_percent) / 100.0;
        self.pause_threshold = f64::from(self.pause_background_at_percent) / 100.0;
        self.monthly_usd
            .retain(|_, cap| cap.is_finite() && *cap > 0.0);
        for cap in self.monthly_usd.values_mut() {
            *cap = cap.clamp(0.01, 100_000.0);
        }
    }
}

/// Configuration for a single MCP server (`mcpServers.<id>` in `config.jsonc`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct McpServerConfig {
    /// Human-readable display label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Short description shown in Plugins & Connections.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Whether this MCP server is enabled.
    pub enabled: bool,
    /// Execution mode: `"mock"` (built-in fixtures), `"live_native"` (100% Rust OAuth API), or `"stdio"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<McpServerMode>,
    /// Use built-in synthetic/mock responses instead of spawning a stdio process.
    pub synthetic: bool,
    /// Executable command for stdio JSON-RPC 2.0 transport.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Command-line arguments passed to `command`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Environment variables passed to the stdio child process (supports `{env:VAR}`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Explicit permission overrides keyed by MCP tool name.
    #[serde(default)]
    pub permissions: BTreeMap<String, ToolPermission>,
    /// Fallback permission for tools not listed in `permissions`.
    pub default_permission: ToolPermission,
}

impl McpServerConfig {
    /// Resolves the effective transport/execution mode, falling back safely to
    /// legacy `synthetic` boolean when `mode` is omitted in existing configs.
    pub fn effective_mode(&self) -> McpServerMode {
        self.mode.unwrap_or(if self.synthetic {
            McpServerMode::Mock
        } else {
            McpServerMode::Stdio
        })
    }
}

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            label: None,
            description: None,
            enabled: true,
            mode: None,
            synthetic: false,
            command: None,
            args: Vec::new(),
            env: BTreeMap::new(),
            permissions: BTreeMap::new(),
            default_permission: ToolPermission::Ask,
        }
    }
}

impl fmt::Debug for McpServerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let masked_env: BTreeMap<&str, &str> = self
            .env
            .iter()
            .map(|(k, v)| (k.as_str(), mask_secret(v)))
            .collect();
        f.debug_struct("McpServerConfig")
            .field("label", &self.label)
            .field("description", &self.description)
            .field("enabled", &self.enabled)
            .field("mode", &self.mode)
            .field("synthetic", &self.synthetic)
            .field("command", &self.command)
            .field("args", &self.args)
            .field("env", &masked_env)
            .field("permissions", &self.permissions)
            .field("default_permission", &self.default_permission)
            .finish()
    }
}

/// Built-in default MCP server definitions (`gmail`, `google-sheets`, `google-drive`, `google-calendar`).
pub fn default_mcp_servers() -> BTreeMap<String, McpServerConfig> {
    let gmail_permissions = BTreeMap::from([
        ("search_messages".into(), ToolPermission::Allow),
        ("read_message".into(), ToolPermission::Allow),
        ("create_draft".into(), ToolPermission::Ask),
        ("send_email".into(), ToolPermission::Deny),
        ("delete_email".into(), ToolPermission::Deny),
    ]);
    let sheets_permissions = BTreeMap::from([
        ("read_sheet".into(), ToolPermission::Allow),
        ("append_rows".into(), ToolPermission::Ask),
        ("update_sheet".into(), ToolPermission::Ask),
    ]);
    let drive_permissions = BTreeMap::from([
        ("search_files".into(), ToolPermission::Allow),
        ("list_folder".into(), ToolPermission::Allow),
        ("read_file_metadata".into(), ToolPermission::Allow),
        ("export_text".into(), ToolPermission::Allow),
        ("upload_file".into(), ToolPermission::Ask),
        ("update_file".into(), ToolPermission::Ask),
        ("share_file".into(), ToolPermission::Ask),
        ("delete_file".into(), ToolPermission::Deny),
    ]);
    let calendar_permissions = BTreeMap::from([
        ("list_events".into(), ToolPermission::Allow),
        ("get_event".into(), ToolPermission::Allow),
        ("find_free_slots".into(), ToolPermission::Allow),
        ("create_event".into(), ToolPermission::Ask),
        ("update_event".into(), ToolPermission::Ask),
        ("delete_event".into(), ToolPermission::Deny),
    ]);

    BTreeMap::from([
        (
            "gmail".into(),
            McpServerConfig {
                label: Some("Gmail".into()),
                description: Some(
                    "Search and read receipt emails for subscription tracking and summaries."
                        .into(),
                ),
                enabled: true,
                mode: Some(McpServerMode::LiveNative),
                synthetic: false,
                command: None,
                args: Vec::new(),
                env: BTreeMap::new(),
                permissions: gmail_permissions,
                default_permission: ToolPermission::Ask,
            },
        ),
        (
            "google-sheets".into(),
            McpServerConfig {
                label: Some("Google Sheets".into()),
                description: Some(
                    "Append structured rows and update spreadsheets for reports and audits.".into(),
                ),
                enabled: true,
                mode: Some(McpServerMode::LiveNative),
                synthetic: false,
                command: None,
                args: Vec::new(),
                env: BTreeMap::new(),
                permissions: sheets_permissions,
                default_permission: ToolPermission::Ask,
            },
        ),
        (
            "google-drive".into(),
            McpServerConfig {
                label: Some("Google Drive".into()),
                description: Some(
                    "Search, read metadata, and export text from Drive files; governed uploads and sharing."
                        .into(),
                ),
                enabled: true,
                mode: Some(McpServerMode::LiveNative),
                synthetic: false,
                command: None,
                args: Vec::new(),
                env: BTreeMap::new(),
                permissions: drive_permissions,
                default_permission: ToolPermission::Ask,
            },
        ),
        (
            "google-calendar".into(),
            McpServerConfig {
                label: Some("Google Calendar".into()),
                description: Some(
                    "Inspect upcoming events and free slots for Overview reminders; governed event writes."
                        .into(),
                ),
                enabled: true,
                mode: Some(McpServerMode::LiveNative),
                synthetic: false,
                command: None,
                args: Vec::new(),
                env: BTreeMap::new(),
                permissions: calendar_permissions,
                default_permission: ToolPermission::Ask,
            },
        ),
    ])
}

/// Configuration for a recurring proactive job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ScheduledJobConfig {
    pub id: String,
    pub label: String,
    pub agent_id: String,
    /// 5-field or 6-field cron expression (e.g. `0 0 9 1 * *`).
    pub cron: String,
    pub prompt: String,
    pub enabled: bool,
}

impl Default for ScheduledJobConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            agent_id: String::new(),
            cron: "0 0 9 1 * *".into(),
            prompt: String::new(),
            enabled: true,
        }
    }
}

/// Default scheduled proactive jobs (empty on clean fresh install).
pub fn default_scheduled_jobs() -> Vec<ScheduledJobConfig> {
    Vec::new()
}

/// Quiet Hours schedule for suppressing non-urgent OS notifications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct QuietHoursConfig {
    pub enabled: bool,
    /// Start time in 24-hour `HH:MM` format (default `23:00`).
    pub start: String,
    /// End time in 24-hour `HH:MM` format (default `07:00`).
    pub end: String,
    /// Allow urgent alerts (approval required / critical errors) during Quiet Hours.
    pub urgent_override: bool,
}

impl Default for QuietHoursConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            start: "23:00".into(),
            end: "07:00".into(),
            urgent_override: true,
        }
    }
}

/// Notification delivery, category toggles, and Quiet Hours configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct NotificationsConfig {
    pub desktop_enabled: bool,
    pub in_app_enabled: bool,
    pub hide_sensitive_previews: bool,
    pub agent_completed: bool,
    pub agent_failed: bool,
    pub approval_required: bool,
    pub runtime_disconnected: bool,
    pub task_reminders: bool,
    pub scheduled_digest: bool,
    pub quiet_hours: QuietHoursConfig,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            desktop_enabled: true,
            in_app_enabled: true,
            hide_sensitive_previews: true,
            agent_completed: true,
            agent_failed: true,
            approval_required: true,
            runtime_disconnected: true,
            task_reminders: true,
            scheduled_digest: true,
            quiet_hours: QuietHoursConfig::default(),
        }
    }
}

fn default_graceful_shutdown_secs() -> u64 {
    DEFAULT_GRACEFUL_SHUTDOWN_SECS
}

/// Optional per-adapter overrides in `config.jsonc` (`orchestrator.adapters.<id>` / `externalAdapters.<id>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ExternalAdapterConfig {
    /// Custom executable path overriding PATH / `which` / `where` lookup.
    #[serde(alias = "binaryPath", skip_serializing_if = "Option::is_none")]
    pub executable_path: Option<String>,
    /// Extra CLI arguments appended when invoking this adapter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_args: Vec<String>,
    /// Optional full command argument template supporting `{prompt}`, `{workspace}`, and `{access}` placeholders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args_template: Vec<String>,
    /// Grace period in seconds between SIGTERM and SIGKILL when stopping the child process tree.
    #[serde(default = "default_graceful_shutdown_secs")]
    pub graceful_shutdown_secs: u64,
    /// Explicit environment variable names allowed to pass through to this child CLI.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_allowlist: Vec<String>,
    /// Run this adapter in deterministic synthetic/fixture mode.
    #[serde(default)]
    pub synthetic: bool,
}

/// Release update channel for the desktop auto-updater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
    Development,
}

impl UpdateChannel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Development => "development",
        }
    }
}

/// Desktop auto-updater configuration (`updates` in `config.jsonc`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct UpdateConfig {
    /// Update channel (`stable`, `beta`, or `development`).
    #[serde(default)]
    pub channel: UpdateChannel,
    /// Automatically check for updates on desktop startup (skipped in local-only mode).
    #[serde(default = "default_true")]
    pub auto_check_on_startup: bool,
    /// Optional custom updater manifest URL overriding the built-in release endpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint_override: Option<String>,
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            channel: UpdateChannel::Stable,
            auto_check_on_startup: true,
            endpoint_override: None,
        }
    }
}

impl Default for ExternalAdapterConfig {
    fn default() -> Self {
        Self {
            executable_path: None,
            extra_args: Vec::new(),
            args_template: Vec::new(),
            graceful_shutdown_secs: DEFAULT_GRACEFUL_SHUTDOWN_SECS,
            env_allowlist: Vec::new(),
            synthetic: false,
        }
    }
}

// ---------------------------------------------------------------------------
// auth.json
// ---------------------------------------------------------------------------

/// Stored Google OAuth 2.0 PKCE tokens & client metadata in `auth.json`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct GoogleOAuthTokens {
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    pub expires_at: i64,
    #[serde(default)]
    pub granted_scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_email: Option<String>,
}

impl fmt::Debug for GoogleOAuthTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GoogleOAuthTokens")
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_deref().map(mask_secret),
            )
            .field("access_token", &mask_secret(&self.access_token))
            .field(
                "refresh_token",
                &self.refresh_token.as_deref().map(mask_secret),
            )
            .field("expires_at", &self.expires_at)
            .field("granted_scopes", &self.granted_scopes)
            .field("account_email", &self.account_email)
            .finish()
    }
}

/// Contents of `auth.json`: optional `googleOAuth` block + provider id → credential.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthStore {
    #[serde(
        rename = "googleOAuth",
        alias = "googleOauth",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub google_oauth: Option<GoogleOAuthTokens>,
    #[serde(flatten)]
    pub entries: BTreeMap<String, AuthEntry>,
}

#[derive(Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AuthEntry {
    /// A plain API key.
    Api { key: String },
}

impl<'de> Deserialize<'de> for AuthEntry {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawAuthObject {
            #[serde(alias = "apiKey", alias = "api_key")]
            key: String,
        }

        #[derive(Deserialize)]
        #[serde(untagged)]
        enum RawAuthEntry {
            Tagged {
                #[serde(rename = "type")]
                kind: String,
                #[serde(alias = "apiKey", alias = "api_key")]
                key: String,
            },
            Object(RawAuthObject),
            Plain(String),
        }

        match RawAuthEntry::deserialize(deserializer)? {
            RawAuthEntry::Tagged { kind, key } => {
                if kind.eq_ignore_ascii_case("api") {
                    Ok(Self::Api { key })
                } else {
                    Err(serde::de::Error::custom(format!(
                        "unsupported auth entry type `{kind}`"
                    )))
                }
            }
            RawAuthEntry::Object(RawAuthObject { key }) | RawAuthEntry::Plain(key) => {
                Ok(Self::Api { key })
            }
        }
    }
}

impl AuthEntry {
    pub fn key(&self) -> &str {
        match self {
            Self::Api { key } => key,
        }
    }
}

impl fmt::Debug for AuthEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api { key } => f
                .debug_struct("Api")
                .field("key", &mask_secret(key))
                .finish(),
        }
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;

    #[test]
    fn fresh_catalogs_and_routing_slots_are_unset() {
        let config = NexusConfig::default();
        assert!(
            config
                .providers
                .values()
                .all(|provider| provider.models.is_empty())
        );
        assert_eq!(config.models, ModelTiers::default());
        assert_eq!(config.routing, RoutingConfig::default());
        assert_eq!(config.effective_image_gen(), None);
        assert_eq!(config.chat.auto_routing.decision_model, None);
    }

    #[test]
    fn catalog_accepts_legacy_strings_and_tagged_entries() {
        let config: NexusConfig = serde_json::from_str(
            r#"{
            "providers": {"openai": {"models": [
                "byo-chat", "byo-embed", "next-imagen",
                {"id": "byo-chat", "capabilities": ["image", "text"]},
                {"id": "untagged", "capabilities": []}
            ]}},
            "models": {"primary": "openai/byo-chat", "planning": null},
            "routing": {"localInference": "ollama/custom"}
        }"#,
        )
        .unwrap();
        let models =
            normalize_catalog("openai", config.providers["openai"].models.clone()).unwrap();
        assert_eq!(models.len(), 4);
        assert_eq!(
            models[0].effective_capabilities(),
            [ModelCapability::Image, ModelCapability::Text]
        );
        assert_eq!(
            models[1].effective_capabilities(),
            [ModelCapability::Embedding]
        );
        assert_eq!(models[2].effective_capabilities(), [ModelCapability::Image]);
        assert!(models[3].effective_capabilities().is_empty());
        assert_eq!(config.models.primary.as_deref(), Some("openai/byo-chat"));
        assert_eq!(config.models.planning, None);
        assert_eq!(
            config.routing.local_inference.as_deref(),
            Some("ollama/custom")
        );
        for invalid in ["", "openai/", "\tb", "a b", "x\u{2003}y"] {
            assert!(normalize_catalog("openai", [invalid.into()]).is_err());
        }
    }
}

#[cfg(test)]
mod preferences_tests {
    use super::*;

    #[test]
    fn execution_details_are_collapsed_by_default() {
        assert!(
            !NexusConfig::default()
                .preferences
                .chat_expand_summary_by_default
        );
        let loaded: NexusConfig = serde_json::from_value(serde_json::json!({
            "preferences": {}
        }))
        .unwrap();
        assert!(!loaded.preferences.chat_expand_summary_by_default);
    }
}
