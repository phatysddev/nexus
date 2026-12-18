//! Configuration engine.
//!
//! Responsibilities:
//! - Resolve the NEXUS config directory (`~/.config/nexus` on macOS/Linux,
//!   `%APPDATA%\nexus` on Windows, overridable via `NEXUS_CONFIG_DIR`).
//! - Parse `config.jsonc` (comments + trailing commas allowed).
//! - Interpolate `{env:VAR_NAME}` placeholders in string values.
//! - Load / create `auth.json` with `0600` permissions on Unix.
//! - Generate `schema.json` from the Rust types via `schemars`.
//! - Resolve API keys with precedence: Environment > `auth.json` > `config.jsonc`.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::redact::{mask_secret, redact};

/// Environment variable that overrides the config directory (useful for tests/portable installs).
pub const CONFIG_DIR_ENV: &str = "NEXUS_CONFIG_DIR";
pub const CONFIG_FILE: &str = "config.jsonc";
pub const AUTH_FILE: &str = "auth.json";
pub const SCHEMA_FILE: &str = "schema.json";

pub const DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_GEMINI_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const DEFAULT_IMAGE_MODEL: &str = "openai/gpt-image-2.5-sunburst";
pub const DEFAULT_RETIRED_OPENAI_IMAGE_MODEL: &str = "openai/gpt-image-1";
pub const DEFAULT_ERROR_BODY_LIMIT: usize = 500;

/// Alias for [`NexusConfig`] with defaults resolved for runtime consumers.
pub type ResolvedConfig = NexusConfig;

/// Default endpoint URL for built-in providers.
pub fn default_provider_base_url(provider: &str) -> Option<&'static str> {
    match provider {
        "openai" => Some(DEFAULT_OPENAI_BASE_URL),
        "gemini" => Some(DEFAULT_GEMINI_BASE_URL),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not determine the user's home/config directory")]
    NoConfigDir,
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse {path}: {message}")]
    Parse { path: PathBuf, message: String },
    #[error("failed to serialize {what}: {message}")]
    Serialize { what: &'static str, message: String },
}

impl ConfigError {
    fn io(path: &Path, source: std::io::Error) -> Self {
        Self::Io {
            path: path.to_path_buf(),
            source,
        }
    }

    fn parse(path: &Path, message: impl fmt::Display) -> Self {
        // Parse errors may echo file content (possibly secrets) — always redact.
        Self::Parse {
            path: path.to_path_buf(),
            message: redact(&message.to_string()).into_owned(),
        }
    }
}

pub type Result<T> = std::result::Result<T, ConfigError>;

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// All well-known locations inside the NEXUS config directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NexusPaths {
    root: PathBuf,
}

impl NexusPaths {
    /// Uses an explicit root directory (tests, portable mode).
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Resolves the platform config directory, honoring `NEXUS_CONFIG_DIR`.
    pub fn resolve() -> Result<Self> {
        Self::resolve_with(|k| std::env::var_os(k).map(PathBuf::from))
    }

    /// Resolution with an injectable environment lookup (for tests).
    pub fn resolve_with(env: impl Fn(&str) -> Option<PathBuf>) -> Result<Self> {
        if let Some(dir) = env(CONFIG_DIR_ENV).filter(|p| !p.as_os_str().is_empty()) {
            return Ok(Self::from_root(dir));
        }
        let base = platform_config_base(&env)?;
        Ok(Self::from_root(base.join("nexus")))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn config_file(&self) -> PathBuf {
        self.root.join(CONFIG_FILE)
    }
    pub fn auth_file(&self) -> PathBuf {
        self.root.join(AUTH_FILE)
    }
    pub fn schema_file(&self) -> PathBuf {
        self.root.join(SCHEMA_FILE)
    }
    pub fn brain_dir(&self) -> PathBuf {
        self.root.join("brain")
    }
    pub fn agents_dir(&self) -> PathBuf {
        self.root.join("agents")
    }
    pub fn artifacts_dir(&self) -> PathBuf {
        self.root.join("artifacts")
    }
    pub fn database_file(&self) -> PathBuf {
        self.root.join("nexus.db")
    }

    /// Creates the root and standard sub-directories if missing.
    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            self.root.clone(),
            self.brain_dir(),
            self.agents_dir(),
            self.artifacts_dir(),
        ] {
            fs::create_dir_all(&dir).map_err(|e| ConfigError::io(&dir, e))?;
        }
        Ok(())
    }
}

/// Windows: `%APPDATA%` (Roaming).
#[cfg(windows)]
fn platform_config_base(env: &impl Fn(&str) -> Option<PathBuf>) -> Result<PathBuf> {
    if let Some(appdata) = env("APPDATA").filter(|p| p.is_absolute()) {
        return Ok(appdata);
    }
    directories::BaseDirs::new()
        .map(|b| b.config_dir().to_path_buf())
        .ok_or(ConfigError::NoConfigDir)
}

/// macOS & Linux: `$XDG_CONFIG_HOME` or `~/.config` (deliberately *not* `~/Library` on macOS).
#[cfg(not(windows))]
fn platform_config_base(env: &impl Fn(&str) -> Option<PathBuf>) -> Result<PathBuf> {
    if let Some(xdg) = env("XDG_CONFIG_HOME").filter(|p| p.is_absolute()) {
        return Ok(xdg);
    }
    let home = env("HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf()))
        .ok_or(ConfigError::NoConfigDir)?;
    Ok(home.join(".config"))
}

// ---------------------------------------------------------------------------
// Config schema (config.jsonc)
// ---------------------------------------------------------------------------

/// Root of `config.jsonc`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct NexusConfig {
    /// Path/URL of the JSON schema (editor autocomplete only).
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Provider settings keyed by provider id (`openai`, `gemini`, ...).
    pub providers: BTreeMap<String, ProviderConfig>,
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
    pub mcp_servers: BTreeMap<String, McpServerConfig>,
    /// Proactive scheduled jobs.
    #[serde(default = "default_scheduled_jobs")]
    pub schedules: Vec<ScheduledJobConfig>,
    /// Desktop & in-app notification preferences and Quiet Hours.
    #[serde(default)]
    pub notifications: NotificationsConfig,
}

impl Default for NexusConfig {
    fn default() -> Self {
        let mut providers = BTreeMap::new();
        providers.insert(
            "openai".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(DEFAULT_OPENAI_BASE_URL.into()),
            },
        );
        providers.insert(
            "gemini".into(),
            ProviderConfig {
                api_key: None,
                base_url: Some(DEFAULT_GEMINI_BASE_URL.into()),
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
        }
    }
}

impl NexusConfig {
    /// Ensures built-in providers exist and fills any missing/blank `baseUrl` with defaults.
    pub fn apply_defaults(&mut self) {
        for provider in ["openai", "gemini"] {
            let entry = self.providers.entry(provider.into()).or_default();
            let missing_or_blank = entry
                .base_url
                .as_deref()
                .map(|u| u.trim().is_empty())
                .unwrap_or(true);
            if missing_or_blank {
                entry.base_url = default_provider_base_url(provider).map(str::to_string);
            }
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
    pub fn effective_image_gen(&self) -> &str {
        let routing_img = self.routing.image_gen.trim();
        if !routing_img.is_empty() && routing_img != DEFAULT_IMAGE_MODEL {
            routing_img
        } else {
            &self.models.image_gen
        }
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ProviderConfig {
    /// API key. Prefer `{env:VAR_NAME}` or `auth.json` over a literal value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// Optional custom endpoint (proxies, compatible gateways).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

impl fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderConfig")
            .field("api_key", &self.api_key.as_deref().map(mask_secret))
            .field("base_url", &self.base_url)
            .finish()
    }
}

/// Model per routing tier, as `provider/model`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ModelTiers {
    pub triage: String,
    pub primary: String,
    pub planning: String,
    pub multimodal: String,
    pub image_gen: String,
    pub fallback: String,
    /// Image model used when `imageGen` fails with 429/5xx.
    pub image_fallback: String,
}

impl Default for ModelTiers {
    fn default() -> Self {
        Self {
            triage: "openai/gpt-6-luna".into(),
            primary: "openai/gpt-6.1-terra".into(),
            planning: "openai/gpt-6.2-sol".into(),
            multimodal: "gemini/gemini-2.5-flash-lite".into(),
            image_gen: DEFAULT_IMAGE_MODEL.into(),
            fallback: "gemini/gemini-3.8-flash".into(),
            image_fallback: "gemini/gemini-2.5-flash-image".into(),
        }
    }
}

/// Model alias mappings and routing overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RoutingConfig {
    /// Model ID aliases mapped from `raw` → `target` (`provider/model`).
    pub model_aliases: HashMap<String, String>,
    /// Default image generation model override (`provider/model`).
    pub image_gen: String,
}

impl Default for RoutingConfig {
    fn default() -> Self {
        let mut model_aliases = HashMap::new();
        model_aliases.insert(
            DEFAULT_RETIRED_OPENAI_IMAGE_MODEL.into(),
            DEFAULT_IMAGE_MODEL.into(),
        );
        Self {
            model_aliases,
            image_gen: DEFAULT_IMAGE_MODEL.into(),
        }
    }
}

/// Runtime operational limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RuntimeConfig {
    /// Maximum character count retained from upstream error bodies.
    pub error_body_limit: usize,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            error_body_limit: DEFAULT_ERROR_BODY_LIMIT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct BudgetConfig {
    /// Monthly cap per provider id in USD.
    pub monthly_usd: BTreeMap<String, f64>,
    /// Fraction (0–1) at which `planning` downgrades to `primary`.
    pub downgrade_threshold: f64,
    /// Fraction (0–1) at which background jobs pause and chat drops to `triage`.
    pub pause_threshold: f64,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            monthly_usd: BTreeMap::from([("openai".into(), 40.0), ("gemini".into(), 10.0)]),
            downgrade_threshold: 0.75,
            pause_threshold: 0.90,
        }
    }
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

impl Default for McpServerConfig {
    fn default() -> Self {
        Self {
            label: None,
            description: None,
            enabled: true,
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
            .field("synthetic", &self.synthetic)
            .field("command", &self.command)
            .field("args", &self.args)
            .field("env", &masked_env)
            .field("permissions", &self.permissions)
            .field("default_permission", &self.default_permission)
            .finish()
    }
}

impl McpServerConfig {
    /// Resolves the effective permission for `tool_name`.
    pub fn permission_for(&self, tool_name: &str) -> ToolPermission {
        self.permissions
            .get(tool_name)
            .copied()
            .unwrap_or(self.default_permission)
    }
}

/// Built-in default MCP server definitions (`gmail` and `google-sheets`).
pub fn default_mcp_servers() -> BTreeMap<String, McpServerConfig> {
    let gmail_permissions = BTreeMap::from([
        ("search_messages".into(), ToolPermission::Allow),
        ("read_message".into(), ToolPermission::Allow),
        ("create_draft".into(), ToolPermission::Ask),
        ("send_email".into(), ToolPermission::Deny),
        ("delete_email".into(), ToolPermission::Deny),
    ]);
    let sheets_permissions = BTreeMap::from([
        ("append_rows".into(), ToolPermission::Ask),
        ("update_sheet".into(), ToolPermission::Ask),
    ]);

    BTreeMap::from([
        (
            "gmail".into(),
            McpServerConfig {
                label: Some("Gmail".into()),
                description: Some(
                    "Search and read receipt emails for subscription tracking and summaries.".into(),
                ),
                enabled: true,
                synthetic: true,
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
                synthetic: true,
                command: None,
                args: Vec::new(),
                env: BTreeMap::new(),
                permissions: sheets_permissions,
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

/// Default scheduled proactive jobs.
pub fn default_scheduled_jobs() -> Vec<ScheduledJobConfig> {
    vec![ScheduledJobConfig {
        id: "my-subscription-monthly".into(),
        label: "Monthly Subscription Receipt Check".into(),
        agent_id: "my-subscription".into(),
        cron: "0 0 9 1 * *".into(),
        prompt: "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?".into(),
        enabled: true,
    }]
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

// ---------------------------------------------------------------------------
// auth.json
// ---------------------------------------------------------------------------

/// Contents of `auth.json`: provider id → credential.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct AuthStore {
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

impl AuthStore {
    /// Loads `auth.json`; a missing file yields an empty store. On Unix, loose
    /// permissions are tightened to `0600`.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(ConfigError::io(path, e)),
        };
        enforce_private_permissions(path)?;
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_str(&text).map_err(|e| ConfigError::parse(path, e))
    }

    /// Writes `auth.json` atomically-ish with `0600` permissions on Unix.
    pub fn save(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(|e| ConfigError::Serialize {
            what: AUTH_FILE,
            message: e.to_string(),
        })?;
        write_private_file(path, json.as_bytes())
    }

    pub fn set_api_key(&mut self, provider: &str, key: impl Into<String>) {
        self.entries
            .insert(provider.to_string(), AuthEntry::Api { key: key.into() });
    }

    pub fn api_key(&self, provider: &str) -> Option<&str> {
        self.entries
            .get(provider)
            .map(AuthEntry::key)
            .filter(|k| !k.trim().is_empty())
    }
}

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(|e| ConfigError::io(path, e))?;
    file.write_all(bytes)
        .map_err(|e| ConfigError::io(path, e))?;
    // `mode` only applies on creation; also fix pre-existing files.
    enforce_private_permissions(path)
}

#[cfg(unix)]
fn enforce_private_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::metadata(path).map_err(|e| ConfigError::io(path, e))?;
    if meta.permissions().mode() & 0o077 != 0 {
        tracing::warn!(path = %path.display(), "tightening auth file permissions to 0600");
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|e| ConfigError::io(path, e))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn enforce_private_permissions(_path: &Path) -> Result<()> {
    // Windows: files under %APPDATA% inherit user-only ACLs by default.
    Ok(())
}

// ---------------------------------------------------------------------------
// Parsing & interpolation
// ---------------------------------------------------------------------------

static ENV_PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{env:([A-Za-z_][A-Za-z0-9_]*)\}").expect("static env regex must compile")
});

/// Replaces every `{env:VAR}` in `input`. Unset variables become empty strings.
pub fn interpolate_env(input: &str, env: &impl Fn(&str) -> Option<String>) -> String {
    ENV_PLACEHOLDER
        .replace_all(input, |caps: &regex::Captures<'_>| {
            let name = &caps[1];
            env(name).unwrap_or_else(|| {
                tracing::warn!(var = name, "config references unset environment variable");
                String::new()
            })
        })
        .into_owned()
}

fn interpolate_value(value: &mut serde_json::Value, env: &impl Fn(&str) -> Option<String>) {
    match value {
        serde_json::Value::String(s) => {
            if s.contains("{env:") {
                *s = interpolate_env(s, env);
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(|v| interpolate_value(v, env)),
        serde_json::Value::Object(map) => map.values_mut().for_each(|v| interpolate_value(v, env)),
        _ => {}
    }
}

/// Parses JSONC text into a [`NexusConfig`], applying `{env:...}` interpolation.
pub fn parse_config(
    text: &str,
    source: &Path,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    if text.trim().is_empty() {
        return Ok(NexusConfig::default());
    }
    let mut value: serde_json::Value =
        jsonc_parser::parse_to_serde_value(text, &jsonc_parser::ParseOptions::default())
            .map_err(|e| ConfigError::parse(source, e))?;
    interpolate_value(&mut value, env);
    let mut cfg: NexusConfig =
        serde_json::from_value(value).map_err(|e| ConfigError::parse(source, e))?;
    cfg.apply_defaults();
    Ok(cfg)
}

/// Generates the JSON Schema for `config.jsonc`.
pub fn config_schema_json() -> Result<String> {
    let schema = schemars::schema_for!(NexusConfig);
    let mut json = serde_json::to_string_pretty(&schema).map_err(|e| ConfigError::Serialize {
        what: SCHEMA_FILE,
        message: e.to_string(),
    })?;
    json.push('\n');
    Ok(json)
}

fn default_config_jsonc() -> String {
    format!(
        r#"// NEXUS configuration — see ./{SCHEMA_FILE} for all options.
// API keys: prefer environment variables or auth.json (never commit secrets).
{{
  "$schema": "./{SCHEMA_FILE}",
  "providers": {{
    "openai": {{
      "apiKey": "{{env:OPENAI_API_KEY}}",
      "baseUrl": "{DEFAULT_OPENAI_BASE_URL}"
    }},
    "gemini": {{
      "apiKey": "{{env:GEMINI_API_KEY}}",
      "baseUrl": "{DEFAULT_GEMINI_BASE_URL}"
    }}
  }},
  "models": {{
    "triage": "openai/gpt-6-luna",
    "primary": "openai/gpt-6.1-terra",
    "planning": "openai/gpt-6.2-sol",
    "multimodal": "gemini/gemini-2.5-flash-lite",
    "imageGen": "{DEFAULT_IMAGE_MODEL}",
    "fallback": "gemini/gemini-3.8-flash",
    "imageFallback": "gemini/gemini-2.5-flash-image"
  }},
  "budget": {{
    "monthlyUsd": {{
      "openai": 40,
      "gemini": 10
    }},
    "downgradeThreshold": 0.75,
    "pauseThreshold": 0.9
  }},
  "routing": {{
    "imageGen": "{DEFAULT_IMAGE_MODEL}",
    "modelAliases": {{
      "{DEFAULT_RETIRED_OPENAI_IMAGE_MODEL}": "{DEFAULT_IMAGE_MODEL}"
    }}
  }},
  "runtime": {{
    "errorBodyLimit": {DEFAULT_ERROR_BODY_LIMIT}
  }},
  "mcpServers": {{
    "gmail": {{
      "label": "Gmail",
      "description": "Search and read receipt emails for subscription tracking and summaries.",
      "enabled": true,
      "synthetic": true,
      "permissions": {{
        "search_messages": "allow",
        "read_message": "allow",
        "create_draft": "ask",
        "send_email": "deny",
        "delete_email": "deny"
      }},
      "defaultPermission": "ask"
    }},
    "google-sheets": {{
      "label": "Google Sheets",
      "description": "Append structured rows and update spreadsheets for reports and audits.",
      "enabled": true,
      "synthetic": true,
      "permissions": {{
        "append_rows": "ask",
        "update_sheet": "ask"
      }},
      "defaultPermission": "ask"
    }}
  }},
  "schedules": [
    {{
      "id": "my-subscription-monthly",
      "label": "Monthly Subscription Receipt Check",
      "agentId": "my-subscription",
      "cron": "0 0 9 1 * *",
      "prompt": "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?",
      "enabled": true
    }}
  ],
  "notifications": {{
    "desktopEnabled": true,
    "inAppEnabled": true,
    "hideSensitivePreviews": true,
    "agentCompleted": true,
    "agentFailed": true,
    "approvalRequired": true,
    "runtimeDisconnected": true,
    "taskReminders": true,
    "scheduledDigest": true,
    "quietHours": {{
      "enabled": true,
      "start": "23:00",
      "end": "07:00",
      "urgentOverride": true
    }}
  }}
}}
"#
    )
}

/// Loads `mcpServers` from `config.jsonc` without interpolating `{env:...}` placeholders,
/// so UI views can inspect raw placeholder names safely (with literal secrets redacted).
pub fn load_raw_mcp_servers(path: &Path) -> Result<BTreeMap<String, McpServerConfig>> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(default_mcp_servers()),
        Err(e) => return Err(ConfigError::io(path, e)),
    };
    if text.trim().is_empty() {
        return Ok(default_mcp_servers());
    }
    let value: serde_json::Value =
        jsonc_parser::parse_to_serde_value(&text, &jsonc_parser::ParseOptions::default())
            .map_err(|e| ConfigError::parse(path, e))?;
    let Some(raw_servers) = value.get("mcpServers") else {
        return Ok(default_mcp_servers());
    };
    let mut servers: BTreeMap<String, McpServerConfig> =
        serde_json::from_value(raw_servers.clone()).map_err(|e| ConfigError::parse(path, e))?;
    for server in servers.values_mut() {
        for v in server.env.values_mut() {
            if !v.contains("{env:") {
                let redacted = redact(v);
                if redacted.as_ref() != v.as_str() {
                    *v = redacted.into_owned();
                }
            }
        }
    }
    Ok(servers)
}

/// Updates `mcpServers.<server_id>` in `config.jsonc` while preserving raw `{env:...}` placeholders
/// in other fields, then re-parses the updated [`NexusConfig`] using the process environment.
pub fn update_mcp_server_in_file(
    path: &Path,
    server_id: &str,
    server: &McpServerConfig,
) -> Result<NexusConfig> {
    update_mcp_server_in_file_with_env(path, server_id, server, &|k| std::env::var(k).ok())
}

/// Environment-injectable variant of [`update_mcp_server_in_file`] for tests.
pub fn update_mcp_server_in_file_with_env(
    path: &Path,
    server_id: &str,
    server: &McpServerConfig,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    let text = match fs::read_to_string(path) {
        Ok(t) if !t.trim().is_empty() => t,
        Ok(_) => default_config_jsonc(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => default_config_jsonc(),
        Err(e) => return Err(ConfigError::io(path, e)),
    };

    let mut value: serde_json::Value =
        jsonc_parser::parse_to_serde_value(&text, &jsonc_parser::ParseOptions::default())
            .map_err(|e| ConfigError::parse(path, e))?;

    let root = value.as_object_mut().ok_or_else(|| {
        ConfigError::parse(path, "root value in config.jsonc must be a JSON object")
    })?;

    if !root.contains_key("mcpServers") || root.get("mcpServers").is_some_and(|v| v.is_null()) {
        let defaults =
            serde_json::to_value(default_mcp_servers()).map_err(|e| ConfigError::Serialize {
                what: CONFIG_FILE,
                message: e.to_string(),
            })?;
        root.insert("mcpServers".to_string(), defaults);
    }

    let servers_obj = root
        .get_mut("mcpServers")
        .and_then(|v| v.as_object_mut())
        .ok_or_else(|| {
            ConfigError::parse(path, "`mcpServers` in config.jsonc must be a JSON object")
        })?;

    let server_val = serde_json::to_value(server).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    servers_obj.insert(server_id.to_string(), server_val);

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    let mut json = serde_json::to_string_pretty(&value).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    json.push('\n');
    fs::write(path, &json).map_err(|e| ConfigError::io(path, e))?;

    parse_config(&json, path, env)
}

/// Updates `notifications` in `config.jsonc` while preserving raw `{env:...}` placeholders.
pub fn update_notifications_in_file(
    path: &Path,
    notifications: &NotificationsConfig,
) -> Result<NexusConfig> {
    update_notifications_in_file_with_env(path, notifications, &|k| std::env::var(k).ok())
}

/// Environment-injectable variant of [`update_notifications_in_file`] for tests.
pub fn update_notifications_in_file_with_env(
    path: &Path,
    notifications: &NotificationsConfig,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    let text = match fs::read_to_string(path) {
        Ok(t) if !t.trim().is_empty() => t,
        Ok(_) => default_config_jsonc(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => default_config_jsonc(),
        Err(e) => return Err(ConfigError::io(path, e)),
    };

    let mut value: serde_json::Value =
        jsonc_parser::parse_to_serde_value(&text, &jsonc_parser::ParseOptions::default())
            .map_err(|e| ConfigError::parse(path, e))?;

    let root = value.as_object_mut().ok_or_else(|| {
        ConfigError::parse(path, "root value in config.jsonc must be a JSON object")
    })?;

    let notif_val = serde_json::to_value(notifications).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    root.insert("notifications".to_string(), notif_val);

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    let mut json = serde_json::to_string_pretty(&value).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    json.push('\n');
    fs::write(path, &json).map_err(|e| ConfigError::io(path, e))?;

    parse_config(&json, path, env)
}

// ---------------------------------------------------------------------------
// Loaded config + key resolution
// ---------------------------------------------------------------------------

/// Where a resolved API key came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySource {
    Env,
    AuthFile,
    ConfigFile,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ResolvedKey {
    pub value: String,
    pub source: KeySource,
}

impl fmt::Debug for ResolvedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedKey")
            .field("value", &mask_secret(&self.value))
            .field("source", &self.source)
            .finish()
    }
}

/// Conventional environment variable for a provider id, e.g. `openai` → `OPENAI_API_KEY`.
pub fn provider_env_var(provider: &str) -> String {
    let normalized: String = provider
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{normalized}_API_KEY")
}

/// Fully loaded configuration state.
#[derive(Debug, Clone)]
pub struct Config {
    pub paths: NexusPaths,
    pub config: NexusConfig,
    pub auth: AuthStore,
}

impl Config {
    /// Loads from the resolved platform directory using the real environment.
    pub fn load_default() -> Result<Self> {
        Self::load(NexusPaths::resolve()?)
    }

    pub fn load(paths: NexusPaths) -> Result<Self> {
        Self::load_with_env(paths, &|k| std::env::var(k).ok())
    }

    /// Ensures directories, `config.jsonc`, `auth.json` and `schema.json` exist, then loads.
    pub fn init(paths: NexusPaths) -> Result<Self> {
        paths.ensure_dirs()?;
        let cfg = paths.config_file();
        if !cfg.exists() {
            fs::write(&cfg, default_config_jsonc()).map_err(|e| ConfigError::io(&cfg, e))?;
        }
        let auth = paths.auth_file();
        if !auth.exists() {
            AuthStore::default().save(&auth)?;
        }
        write_schema(&paths)?;
        Self::load(paths)
    }

    pub fn load_with_env(paths: NexusPaths, env: &impl Fn(&str) -> Option<String>) -> Result<Self> {
        let cfg_path = paths.config_file();
        let config = match fs::read_to_string(&cfg_path) {
            Ok(text) => parse_config(&text, &cfg_path, env)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => NexusConfig::default(),
            Err(e) => return Err(ConfigError::io(&cfg_path, e)),
        };
        let auth = AuthStore::load(&paths.auth_file())?;
        Ok(Self {
            paths,
            config,
            auth,
        })
    }

    /// Resolves an API key: Environment > `auth.json` > `config.jsonc`.
    pub fn resolve_api_key(&self, provider: &str) -> Option<ResolvedKey> {
        self.resolve_api_key_with_env(provider, &|k| std::env::var(k).ok())
    }

    pub fn resolve_api_key_with_env(
        &self,
        provider: &str,
        env: &impl Fn(&str) -> Option<String>,
    ) -> Option<ResolvedKey> {
        let non_empty = |s: String| (!s.trim().is_empty()).then_some(s);
        if let Some(v) = env(&provider_env_var(provider)).and_then(non_empty) {
            return Some(ResolvedKey {
                value: v,
                source: KeySource::Env,
            });
        }
        if let Some(v) = self.auth.api_key(provider) {
            return Some(ResolvedKey {
                value: v.to_string(),
                source: KeySource::AuthFile,
            });
        }
        self.config
            .providers
            .get(provider)
            .and_then(|p| p.api_key.clone())
            .and_then(non_empty)
            .map(|v| ResolvedKey {
                value: v,
                source: KeySource::ConfigFile,
            })
    }
}

/// Writes `schema.json` to an explicit path, creating parent directories if needed.
pub fn write_schema_to(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    fs::write(path, config_schema_json()?).map_err(|e| ConfigError::io(path, e))?;
    Ok(())
}

/// Writes `schema.json` into the config directory.
pub fn write_schema(paths: &NexusPaths) -> Result<PathBuf> {
    let path = paths.schema_file();
    write_schema_to(&path)?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tempfile::TempDir;

    fn env_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| map.get(k).cloned()
    }

    fn setup(config: Option<&str>, auth: Option<&str>) -> (TempDir, NexusPaths) {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path());
        if let Some(c) = config {
            fs::write(paths.config_file(), c).unwrap();
        }
        if let Some(a) = auth {
            fs::write(paths.auth_file(), a).unwrap();
        }
        (dir, paths)
    }

    const CFG_WITH_KEY: &str = r#"{
        // comment allowed
        "providers": { "openai": { "apiKey": "sk-from-config-000" }, },
    }"#;
    const AUTH_WITH_KEY: &str = r#"{ "openai": { "type": "api", "key": "sk-from-auth-000" } }"#;

    // --- key precedence -----------------------------------------------------

    #[test]
    fn env_beats_auth_and_config() {
        let (_d, paths) = setup(Some(CFG_WITH_KEY), Some(AUTH_WITH_KEY));
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        let env = env_from(&[("OPENAI_API_KEY", "sk-from-env-000")]);
        let k = cfg.resolve_api_key_with_env("openai", &env).unwrap();
        assert_eq!(k.source, KeySource::Env);
        assert_eq!(k.value, "sk-from-env-000");
    }

    #[test]
    fn auth_beats_config_when_env_missing() {
        let (_d, paths) = setup(Some(CFG_WITH_KEY), Some(AUTH_WITH_KEY));
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        let k = cfg
            .resolve_api_key_with_env("openai", &env_from(&[]))
            .unwrap();
        assert_eq!(k.source, KeySource::AuthFile);
        assert_eq!(k.value, "sk-from-auth-000");
    }

    #[test]
    fn config_used_as_last_resort() {
        let (_d, paths) = setup(Some(CFG_WITH_KEY), None);
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        let k = cfg
            .resolve_api_key_with_env("openai", &env_from(&[]))
            .unwrap();
        assert_eq!(k.source, KeySource::ConfigFile);
        assert_eq!(k.value, "sk-from-config-000");
    }

    #[test]
    fn empty_values_fall_through() {
        let (_d, paths) = setup(
            Some(r#"{ "providers": { "openai": { "apiKey": "sk-from-config-000" } } }"#),
            Some(r#"{ "openai": { "type": "api", "key": "" } }"#),
        );
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        let env = env_from(&[("OPENAI_API_KEY", "  ")]);
        let k = cfg.resolve_api_key_with_env("openai", &env).unwrap();
        assert_eq!(k.source, KeySource::ConfigFile);
    }

    #[test]
    fn no_key_anywhere_is_none() {
        let (_d, paths) = setup(None, None);
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert!(
            cfg.resolve_api_key_with_env("gemini", &env_from(&[]))
                .is_none()
        );
    }

    #[test]
    fn provider_env_var_names() {
        assert_eq!(provider_env_var("openai"), "OPENAI_API_KEY");
        assert_eq!(provider_env_var("gemini"), "GEMINI_API_KEY");
        assert_eq!(provider_env_var("my-proxy"), "MY_PROXY_API_KEY");
    }

    // --- parsing & interpolation ---------------------------------------------

    #[test]
    fn interpolates_env_placeholders() {
        let (_d, paths) = setup(
            Some(
                r#"{ "providers": { "gemini": { "apiKey": "{env:MY_GEMINI}", "baseUrl": "https://{env:HOST}/v1" } } }"#,
            ),
            None,
        );
        let env = env_from(&[
            ("MY_GEMINI", "AIzaInterpolated123"),
            ("HOST", "proxy.local"),
        ]);
        let cfg = Config::load_with_env(paths, &env).unwrap();
        let g = &cfg.config.providers["gemini"];
        assert_eq!(g.api_key.as_deref(), Some("AIzaInterpolated123"));
        assert_eq!(g.base_url.as_deref(), Some("https://proxy.local/v1"));
        let k = cfg
            .resolve_api_key_with_env("gemini", &env_from(&[]))
            .unwrap();
        assert_eq!(k.source, KeySource::ConfigFile);
    }

    #[test]
    fn unset_env_placeholder_becomes_empty() {
        assert_eq!(interpolate_env("a{env:NOPE}b", &env_from(&[])), "ab");
    }

    #[test]
    fn missing_or_empty_config_uses_defaults() {
        let (_d, paths) = setup(Some("  \n"), None);
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(cfg.config, NexusConfig::default());
        assert_eq!(cfg.config.budget.monthly_usd["openai"], 40.0);
        assert_eq!(cfg.config.models.image_gen, "openai/gpt-image-2.5-sunburst");
    }

    #[test]
    fn partial_config_keeps_other_defaults() {
        let (_d, paths) = setup(Some(r#"{ "models": { "primary": "gemini/x" } }"#), None);
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(cfg.config.models.primary, "gemini/x");
        assert_eq!(cfg.config.models.triage, ModelTiers::default().triage);
    }

    #[test]
    fn parse_errors_are_redacted() {
        let (_d, paths) = setup(Some(r#"{ "unknownField": "sk-leakyleakyleaky" }"#), None);
        let err = Config::load_with_env(paths, &env_from(&[]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("failed to parse"), "{err}");
        assert!(!err.contains("sk-leaky"), "{err}");
    }

    #[test]
    fn invalid_jsonc_is_error() {
        let (_d, paths) = setup(Some("{ \"providers\": "), None);
        assert!(matches!(
            Config::load_with_env(paths, &env_from(&[])),
            Err(ConfigError::Parse { .. })
        ));
    }

    // --- redaction of secrets in Debug output ----------------------------------

    #[test]
    fn debug_output_never_contains_keys() {
        let (_d, paths) = setup(Some(CFG_WITH_KEY), Some(AUTH_WITH_KEY));
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains("sk-from"), "{dbg}");
        assert!(dbg.contains("[REDACTED]"));
        let k = cfg
            .resolve_api_key_with_env("openai", &env_from(&[]))
            .unwrap();
        assert!(!format!("{k:?}").contains("sk-from"));
    }

    // --- auth.json --------------------------------------------------------------

    #[test]
    fn auth_roundtrip() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(AUTH_FILE);
        let mut store = AuthStore::default();
        store.set_api_key("gemini", "AIzaRoundTrip0000");
        store.save(&path).unwrap();
        let loaded = AuthStore::load(&path).unwrap();
        assert_eq!(loaded.api_key("gemini"), Some("AIzaRoundTrip0000"));
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("\"type\": \"api\"")
        );
    }

    #[test]
    fn auth_accepts_untagged_and_shorthand_formats() {
        let (_d, paths) = setup(
            None,
            Some(
                r#"{
                    "openai": { "apiKey": "sk-untagged-camel-123" },
                    "gemini": { "key": "AIzaUntaggedKey1234" },
                    "anthropic": "sk-plain-string-1234"
                }"#,
            ),
        );
        let store = AuthStore::load(&paths.auth_file()).unwrap();
        assert_eq!(store.api_key("openai"), Some("sk-untagged-camel-123"));
        assert_eq!(store.api_key("gemini"), Some("AIzaUntaggedKey1234"));
        assert_eq!(store.api_key("anthropic"), Some("sk-plain-string-1234"));
    }

    #[test]
    fn auth_rejects_unsupported_type() {
        let (_d, paths) = setup(
            None,
            Some(r#"{ "openai": { "type": "oauth", "key": "sk-123456789" } }"#),
        );
        assert!(matches!(
            AuthStore::load(&paths.auth_file()),
            Err(ConfigError::Parse { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn auth_file_is_created_with_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(AUTH_FILE);
        AuthStore::default().save(&path).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[cfg(unix)]
    #[test]
    fn loose_auth_permissions_are_tightened_on_load() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, paths) = setup(None, Some(AUTH_WITH_KEY));
        let path = paths.auth_file();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        AuthStore::load(&path).unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn auth_whitespace_only_falls_through() {
        let (_d, paths) = setup(
            Some(r#"{ "providers": { "openai": { "apiKey": "sk-from-config-000" } } }"#),
            Some(r#"{ "openai": { "type": "api", "key": "   \t  " } }"#),
        );
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        let k = cfg
            .resolve_api_key_with_env("openai", &env_from(&[]))
            .unwrap();
        assert_eq!(k.source, KeySource::ConfigFile);
        assert_eq!(k.value, "sk-from-config-000");
    }

    #[test]
    fn parse_errors_redact_both_openai_and_gemini_keys() {
        let (_d, paths) = setup(
            Some(r#"{ "unknownOpenai": "sk-proj-secret123456", "unknownGemini": "AIzaSySecret12345678" }"#),
            None,
        );
        let err = Config::load_with_env(paths, &env_from(&[]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("failed to parse"), "{err}");
        assert!(!err.contains("sk-proj-secret"), "{err}");
        assert!(!err.contains("AIzaSySecret"), "{err}");
    }

    // --- init & schema ------------------------------------------------------------

    #[test]
    fn default_config_jsonc_parses_with_srs_routing_and_budget_defaults() {
        let raw = default_config_jsonc();
        assert!(raw.contains("\"openai\": 40"), "{raw}");
        assert!(raw.contains("\"gemini\": 10"), "{raw}");
        assert!(raw.contains("openai/gpt-6.1-terra"), "{raw}");
        assert!(raw.contains("gemini/gemini-3.8-flash"), "{raw}");

        let parsed = parse_config(&raw, Path::new("config.jsonc"), &env_from(&[])).unwrap();
        assert_eq!(parsed.models, ModelTiers::default());
        assert_eq!(parsed.budget, BudgetConfig::default());
        assert_eq!(parsed.routing, RoutingConfig::default());
        assert_eq!(parsed.runtime, RuntimeConfig::default());
        assert_eq!(parsed.mcp_servers, default_mcp_servers());
        assert_eq!(
            parsed.providers["openai"].base_url.as_deref(),
            Some(DEFAULT_OPENAI_BASE_URL)
        );
        assert_eq!(
            parsed.providers["gemini"].base_url.as_deref(),
            Some(DEFAULT_GEMINI_BASE_URL)
        );
        assert_eq!(parsed.budget.monthly_usd.get("openai"), Some(&40.0));
        assert_eq!(parsed.budget.monthly_usd.get("gemini"), Some(&10.0));
    }

    #[test]
    fn backward_compatible_when_routing_runtime_and_base_url_omitted() {
        let (_d, paths) = setup(
            Some(
                r#"{
                    "providers": {
                        "openai": { "apiKey": "sk-legacy-123" }
                    },
                    "models": {
                        "imageGen": "openai/gpt-image-2"
                    }
                }"#,
            ),
            None,
        );
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(
            cfg.config.providers["openai"].base_url.as_deref(),
            Some(DEFAULT_OPENAI_BASE_URL)
        );
        assert_eq!(
            cfg.config.providers["gemini"].base_url.as_deref(),
            Some(DEFAULT_GEMINI_BASE_URL)
        );
        assert_eq!(
            cfg.config.routing.model_aliases.get("openai/gpt-image-1").map(String::as_str),
            Some("openai/gpt-image-2.5-sunburst")
        );
        assert_eq!(
            cfg.config.routing.image_gen,
            "openai/gpt-image-2.5-sunburst"
        );
        assert_eq!(cfg.config.runtime.error_body_limit, 500);
        // Legacy models.imageGen override is still honored when routing.imageGen is default.
        assert_eq!(cfg.config.effective_image_gen(), "openai/gpt-image-2");
    }

    #[test]
    fn parses_custom_base_url_routing_and_runtime_limits() {
        let (_d, paths) = setup(
            Some(
                r#"{
                    "providers": {
                        "openai": { "baseUrl": "https://openai.proxy.local/v1/" },
                        "gemini": { "baseUrl": "https://gemini.proxy.local/v1beta" }
                    },
                    "routing": {
                        "imageGen": "openai/gpt-image-2.6-sunburst",
                        "modelAliases": {
                            "openai/gpt-image-1": "openai/gpt-image-2.6-flare",
                            "openai/legacy-chat": "openai/gpt-6.1-terra"
                        }
                    },
                    "runtime": {
                        "errorBodyLimit": 120
                    }
                }"#,
            ),
            None,
        );
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(
            cfg.config.provider_base_url("openai"),
            Some("https://openai.proxy.local/v1/")
        );
        assert_eq!(
            cfg.config.provider_base_url("gemini"),
            Some("https://gemini.proxy.local/v1beta")
        );
        assert_eq!(
            cfg.config.effective_image_gen(),
            "openai/gpt-image-2.6-sunburst"
        );
        assert_eq!(
            cfg.config
                .routing
                .model_aliases
                .get("openai/legacy-chat")
                .map(String::as_str),
            Some("openai/gpt-6.1-terra")
        );
        assert_eq!(cfg.config.runtime.error_body_limit, 120);
    }

    #[test]
    fn init_creates_files_and_schema() {
        let dir = TempDir::new().unwrap();
        let paths = NexusPaths::from_root(dir.path().join("nexus"));
        let cfg = Config::init(paths.clone()).unwrap();
        for p in [paths.config_file(), paths.auth_file(), paths.schema_file()] {
            assert!(p.is_file(), "missing {}", p.display());
        }
        assert!(paths.brain_dir().is_dir() && paths.agents_dir().is_dir());
        assert_eq!(cfg.config.models, ModelTiers::default());
        assert_eq!(cfg.config.budget, BudgetConfig::default());

        let config_raw = fs::read_to_string(paths.config_file()).unwrap();
        assert!(config_raw.contains("\"openai\": 40"));
        assert!(config_raw.contains("\"gemini\": 10"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(paths.auth_file()).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }

        let schema: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(paths.schema_file()).unwrap()).unwrap();
        let props = &schema["properties"];
        assert!(props["providers"].is_object() && props["models"].is_object());
        assert!(props["budget"].is_object());
        assert!(props["routing"].is_object());
        assert!(props["runtime"].is_object());
        assert!(props["mcpServers"].is_object());
        assert!(props["$schema"].is_object());
    }

    #[test]
    fn repo_root_schema_is_in_sync() {
        let root_schema_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schema.json");
        let on_disk = fs::read_to_string(&root_schema_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", root_schema_path.display()));
        let expected = config_schema_json().unwrap();
        assert_eq!(on_disk, expected, "repo-root schema.json is out of sync with NexusConfig");

        let parsed: serde_json::Value = serde_json::from_str(&on_disk).unwrap();
        let props = &parsed["properties"];
        assert!(props["$schema"].is_object());
        assert!(props["providers"].is_object());
        assert!(props["models"].is_object());
        assert!(props["budget"].is_object());
        assert!(props["routing"].is_object());
        assert!(props["runtime"].is_object());
        assert!(props["mcpServers"].is_object());
    }

    // --- mcpServers ---------------------------------------------------------------

    #[test]
    fn legacy_config_omitting_mcp_servers_gets_defaults() {
        let (_d, paths) = setup(
            Some(r#"{ "models": { "primary": "openai/gpt-6.1-terra" } }"#),
            None,
        );
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        let gmail = &cfg.config.mcp_servers["gmail"];
        assert!(gmail.enabled);
        assert!(gmail.synthetic);
        assert_eq!(gmail.permission_for("search_messages"), ToolPermission::Allow);
        assert_eq!(gmail.permission_for("read_message"), ToolPermission::Allow);
        assert_eq!(gmail.permission_for("create_draft"), ToolPermission::Ask);
        assert_eq!(gmail.permission_for("send_email"), ToolPermission::Deny);
        assert_eq!(gmail.permission_for("delete_email"), ToolPermission::Deny);
        assert_eq!(gmail.permission_for("unknown_tool"), ToolPermission::Ask);

        let sheets = &cfg.config.mcp_servers["google-sheets"];
        assert!(sheets.enabled);
        assert!(sheets.synthetic);
        assert_eq!(sheets.permission_for("append_rows"), ToolPermission::Ask);
        assert_eq!(sheets.permission_for("update_sheet"), ToolPermission::Ask);
    }

    #[test]
    fn interpolates_env_placeholders_in_mcp_server_env() {
        let (_d, paths) = setup(
            Some(
                r#"{
                    "mcpServers": {
                        "gmail": {
                            "enabled": true,
                            "synthetic": false,
                            "command": "npx",
                            "args": ["-y", "@example/gmail-mcp"],
                            "env": {
                                "GOOGLE_TOKEN": "{env:GMAIL_TOKEN}"
                            }
                        }
                    }
                }"#,
            ),
            None,
        );
        let env = env_from(&[("GMAIL_TOKEN", "ya29.secret-token")]);
        let cfg = Config::load_with_env(paths.clone(), &env).unwrap();
        assert_eq!(
            cfg.config.mcp_servers["gmail"].env["GOOGLE_TOKEN"],
            "ya29.secret-token"
        );

        let raw = load_raw_mcp_servers(&paths.config_file()).unwrap();
        assert_eq!(raw["gmail"].env["GOOGLE_TOKEN"], "{env:GMAIL_TOKEN}");
    }

    #[test]
    fn mcp_server_debug_never_leaks_env_secrets() {
        let server = McpServerConfig {
            label: Some("Gmail".into()),
            env: BTreeMap::from([("API_TOKEN".into(), "sk-super-secret-123456".into())]),
            ..Default::default()
        };
        let dbg = format!("{server:?}");
        assert!(!dbg.contains("sk-super-secret"), "{dbg}");
        assert!(dbg.contains("[REDACTED]"), "{dbg}");
    }

    #[test]
    fn update_mcp_server_in_file_preserves_env_placeholders() {
        let (_d, paths) = setup(Some(&default_config_jsonc()), None);
        let updated_gmail = McpServerConfig {
            label: Some("Gmail".into()),
            description: Some("Updated Gmail".into()),
            enabled: true,
            synthetic: false,
            command: Some("gmail-mcp".into()),
            args: vec!["--stdio".into()],
            env: BTreeMap::from([("GOOGLE_CLIENT_SECRET".into(), "{env:GOOGLE_SECRET}".into())]),
            permissions: BTreeMap::from([
                ("search_messages".into(), ToolPermission::Allow),
                ("read_message".into(), ToolPermission::Allow),
                ("create_draft".into(), ToolPermission::Allow),
                ("send_email".into(), ToolPermission::Deny),
                ("delete_email".into(), ToolPermission::Deny),
            ]),
            default_permission: ToolPermission::Ask,
        };

        let env = env_from(&[
            ("OPENAI_API_KEY", "sk-live-openai-1234567890"),
            ("GOOGLE_SECRET", "gsec-123"),
        ]);
        let cfg = update_mcp_server_in_file_with_env(
            &paths.config_file(),
            "gmail",
            &updated_gmail,
            &env,
        )
        .unwrap();
        assert_eq!(
            cfg.mcp_servers["gmail"].command.as_deref(),
            Some("gmail-mcp")
        );
        assert_eq!(
            cfg.mcp_servers["gmail"].env["GOOGLE_CLIENT_SECRET"],
            "gsec-123"
        );

        let on_disk = fs::read_to_string(paths.config_file()).unwrap();
        assert!(on_disk.contains("{env:OPENAI_API_KEY}"), "{on_disk}");
        assert!(!on_disk.contains("sk-live-openai"), "{on_disk}");
        assert!(on_disk.contains("{env:GOOGLE_SECRET}"), "{on_disk}");
    }

    #[test]
    fn legacy_config_omitting_schedules_and_notifications_gets_defaults() {
        let (_d, paths) = setup(Some(r#"{ "models": { "primary": "openai/gpt-6.1-terra" } }"#), None);
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(cfg.config.schedules.len(), 1);
        assert_eq!(cfg.config.schedules[0].id, "my-subscription-monthly");
        assert!(cfg.config.notifications.desktop_enabled);
        assert_eq!(cfg.config.notifications.quiet_hours.start, "23:00");
        assert_eq!(cfg.config.notifications.quiet_hours.end, "07:00");
        assert!(cfg.config.notifications.quiet_hours.urgent_override);
    }

    #[test]
    fn update_notifications_in_file_preserves_env_placeholders() {
        let (_d, paths) = setup(Some(&default_config_jsonc()), None);
        let next = NotificationsConfig {
            hide_sensitive_previews: false,
            quiet_hours: QuietHoursConfig {
                start: "22:30".into(),
                ..Default::default()
            },
            ..Default::default()
        };

        let env = env_from(&[("OPENAI_API_KEY", "sk-live-openai-1234567890")]);
        let cfg = update_notifications_in_file_with_env(&paths.config_file(), &next, &env).unwrap();
        assert!(!cfg.notifications.hide_sensitive_previews);
        assert_eq!(cfg.notifications.quiet_hours.start, "22:30");

        let on_disk = fs::read_to_string(paths.config_file()).unwrap();
        assert!(on_disk.contains("{env:OPENAI_API_KEY}"), "{on_disk}");
        assert!(!on_disk.contains("sk-live-openai"), "{on_disk}");
    }

    // --- path resolution ------------------------------------------------------------

    #[test]
    fn config_dir_env_override_wins() {
        let p =
            NexusPaths::resolve_with(|k| (k == CONFIG_DIR_ENV).then(|| PathBuf::from("/tmp/nx")))
                .unwrap();
        assert_eq!(p.root(), Path::new("/tmp/nx"));
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_uses_xdg_then_home_dot_config() {
        let xdg = NexusPaths::resolve_with(|k| match k {
            "XDG_CONFIG_HOME" => Some(PathBuf::from("/xdg")),
            "HOME" => Some(PathBuf::from("/home/u")),
            _ => None,
        })
        .unwrap();
        assert_eq!(xdg.root(), Path::new("/xdg/nexus"));

        let home = NexusPaths::resolve_with(|k| match k {
            "XDG_CONFIG_HOME" => Some(PathBuf::from("relative")), // ignored: not absolute
            "HOME" => Some(PathBuf::from("/home/u")),
            _ => None,
        })
        .unwrap();
        assert_eq!(home.root(), Path::new("/home/u/.config/nexus"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_uses_appdata() {
        let p = NexusPaths::resolve_with(|k| {
            (k == "APPDATA").then(|| PathBuf::from(r"C:\Users\u\AppData\Roaming"))
        })
        .unwrap();
        assert_eq!(p.root(), Path::new(r"C:\Users\u\AppData\Roaming\nexus"));
    }
}
