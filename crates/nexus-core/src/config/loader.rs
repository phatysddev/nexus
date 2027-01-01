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

use crate::storage::safe_fs;
use std::collections::BTreeMap;
use std::fmt;
#[cfg(any(unix, test))]
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::redact::{mask_secret, redact};

/// Environment variable that overrides the config directory (useful for tests/portable installs).
pub const CONFIG_DIR_ENV: &str = "NEXUS_CONFIG_DIR";
pub const CONFIG_FILE: &str = "config.jsonc";
pub const AUTH_FILE: &str = "auth.json";
pub const SCHEMA_FILE: &str = "schema.json";

use super::schema::*;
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
            super::ownership::validate(&dir, env("HOME").or_else(|| env("USERPROFILE")).as_deref())
                .map_err(|e| ConfigError::io(&dir, e))?;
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
    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn agent_references_dir(&self, agent_id: &str) -> PathBuf {
        let safe: String = agent_id
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let dir_name = if safe.is_empty() { "default" } else { &safe };
        self.assets_dir().join("references").join(dir_name)
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn run_logs_dir(&self) -> PathBuf {
        self.logs_dir().join("runs")
    }
    pub fn run_log_file(&self, run_id: &str) -> PathBuf {
        let safe: String = run_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let trimmed = safe.trim_matches('.');
        let name = if trimmed.is_empty() { "run" } else { trimmed };
        self.run_logs_dir().join(format!("{name}.log"))
    }
    pub(crate) fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }
    pub(crate) fn worktrees_dir(&self, orchestrator: &OrchestratorConfig) -> PathBuf {
        self.root.join(
            orchestrator
                .worktree_root
                .as_deref()
                .unwrap_or(Path::new("worktrees")),
        )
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
            safe_fs::mkdir(&dir).map_err(|e| ConfigError::io(&dir, e))?;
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

impl AuthStore {
    /// Loads `auth.json`; a missing file yields an empty store. On Unix, loose
    /// permissions are tightened to `0600`.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match safe_fs::text(path, path) {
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

    /// Writes `auth.json` atomically with `0600` permissions on Unix.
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

    pub fn remove_api_key(&mut self, provider: &str) {
        self.entries.remove(provider);
    }

    pub fn api_key(&self, provider: &str) -> Option<&str> {
        self.entries
            .get(provider)
            .map(AuthEntry::key)
            .filter(|k| !k.trim().is_empty())
    }

    pub fn google_oauth(&self) -> Option<&GoogleOAuthTokens> {
        self.google_oauth.as_ref()
    }

    pub fn set_google_oauth(&mut self, tokens: GoogleOAuthTokens) {
        self.google_oauth = Some(tokens);
    }

    pub fn clear_google_oauth(&mut self) {
        self.google_oauth = None;
    }
}

fn write_private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    safe_fs::write(
        safe_fs::parent(path).map_err(|e| ConfigError::io(path, e))?,
        path,
        bytes,
    )
    .map_err(|e| ConfigError::io(path, e))
}

#[cfg(unix)]
fn enforce_private_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let file = safe_fs::open(path, path).map_err(|e| ConfigError::io(path, e))?;
    let meta = file.metadata().map_err(|e| ConfigError::io(path, e))?;
    if meta.permissions().mode() & 0o077 != 0 {
        tracing::warn!(path = %crate::redact::redact(&path.display().to_string()), "tightening auth file permissions to 0600");
        file.set_permissions(fs::Permissions::from_mode(0o600))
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

static ENV_PLACEHOLDER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\{env:([A-Za-z_][A-Za-z0-9_]*)\}").ok());

/// Replaces every `{env:VAR}` in `input`. Unset variables become empty strings.
pub fn interpolate_env(input: &str, env: &impl Fn(&str) -> Option<String>) -> String {
    let Some(pattern) = ENV_PLACEHOLDER.as_ref() else {
        return input.to_owned();
    };
    pattern
        .replace_all(input, |caps: &regex::Captures<'_>| {
            let name = &caps[1];
            env(name).unwrap_or_else(|| {
                tracing::warn!(var = %redact(name), "config references unset environment variable");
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
        serde_json::Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                // Keep `{env:...}` references intact in `authTokenRef` so config saves never leak resolved secrets.
                if k == "authTokenRef" {
                    continue;
                }
                interpolate_value(v, env);
            }
        }
        _ => {}
    }
}

/// Validates that a remote runtime `authTokenRef` never holds a raw `nxr_*` secret.
pub fn validate_remote_token_ref(token_ref: &str) -> Result<()> {
    let trimmed = token_ref.trim();
    if trimmed.starts_with("nxr_") {
        return Err(ConfigError::parse(
            Path::new(CONFIG_FILE),
            "raw nxr_* remote tokens cannot be stored in config.jsonc; use auth.json (`auth:remote:<id>`) or `{env:VAR_NAME}`",
        ));
    }
    Ok(())
}

/// Returns `true` when an environment variable name is conventionally used for secrets.
pub fn is_secret_env_key(key: &str) -> bool {
    let upper = key.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return false;
    }
    matches!(
        upper.as_str(),
        "API_KEY"
            | "APIKEY"
            | "TOKEN"
            | "SECRET"
            | "PASSWORD"
            | "PASSWD"
            | "AUTHORIZATION"
            | "PRIVATE_KEY"
            | "CLIENT_SECRET"
            | "ACCESS_TOKEN"
            | "REFRESH_TOKEN"
            | "AUTH_TOKEN"
            | "BEARER_TOKEN"
            | "CREDENTIAL"
            | "CREDENTIALS"
    ) || [
        "_KEY",
        "_TOKEN",
        "_SECRET",
        "_PASSWORD",
        "_PASSWD",
        "_CREDENTIAL",
        "_CREDENTIALS",
        "_AUTH",
        "_PRIVATE",
    ]
    .iter()
    .any(|suffix| upper.ends_with(suffix))
        || upper.contains("SECRET")
        || upper.contains("PASSWORD")
        || upper.contains("TOKEN")
        || upper.contains("API_KEY")
        || upper.contains("APIKEY")
        || upper.contains("PRIVATE_KEY")
}

/// Returns `true` when `value` is empty or an approved indirect secret reference
/// (`{env:VAR_NAME}`, `{google_oauth:access_token}`, or `auth:<entry>`).
pub fn is_valid_secret_reference(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed == "{google_oauth:access_token}" {
        return true;
    }
    if let Some(auth_key) = trimmed.strip_prefix("auth:") {
        return !auth_key.trim().is_empty() && !auth_key.chars().any(char::is_whitespace);
    }
    if trimmed.starts_with("{env:") && trimmed.ends_with('}') {
        let inner = &trimmed[5..trimmed.len() - 1];
        return !inner.is_empty()
            && inner.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && inner
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    }
    false
}

/// Returns `true` when an MCP env key/value pair appears to hold a raw literal secret
/// rather than an indirect reference (`{env:VAR_NAME}`, `auth:<key>`, or `{google_oauth:access_token}`).
pub fn mcp_env_value_is_literal_secret(key: &str, value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || is_valid_secret_reference(trimmed) {
        return false;
    }
    if redact(trimmed).as_ref() != trimmed {
        return true;
    }
    is_secret_env_key(key)
}

/// Rejects raw literal secrets in `mcpServers.<server_id>.env` before persisting to `config.jsonc`.
pub fn validate_mcp_server_env(server_id: &str, env: &BTreeMap<String, String>) -> Result<()> {
    for (key, value) in env {
        if mcp_env_value_is_literal_secret(key, value) {
            return Err(ConfigError::parse(
                Path::new(CONFIG_FILE),
                format!(
                    "MCP server `{server_id}` env variable `{key}` cannot persist a raw literal secret in config.jsonc; use `{{env:VAR_NAME}}`, `auth:<key>` in auth.json, or `{{google_oauth:access_token}}`"
                ),
            ));
        }
    }
    Ok(())
}

/// Scans raw `config.jsonc` (without env interpolation) and returns field paths that contain
/// legacy raw literal credentials (never returning secret values).
pub fn scan_config_for_literal_secrets(path: &Path) -> Result<Vec<String>> {
    let text = match safe_fs::text(path, path) {
        Ok(t) if !t.trim().is_empty() => t,
        Ok(_) => return Ok(Vec::new()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(ConfigError::io(path, e)),
    };
    let value: serde_json::Value =
        jsonc_parser::parse_to_serde_value(&text, &jsonc_parser::ParseOptions::default())
            .map_err(|e| ConfigError::parse(path, e))?;

    let mut findings = Vec::new();

    if let Some(providers) = value.get("providers").and_then(|v| v.as_object()) {
        for (provider_id, entry) in providers {
            if let Some(raw_key) = entry.get("apiKey").and_then(|v| v.as_str()) {
                let trimmed = raw_key.trim();
                if !trimmed.is_empty() && !is_valid_secret_reference(trimmed) {
                    findings.push(format!("providers.{provider_id}.apiKey"));
                }
            }
        }
    }

    if let Some(servers) = value.get("mcpServers").and_then(|v| v.as_object()) {
        for (server_id, entry) in servers {
            if let Some(env_map) = entry.get("env").and_then(|v| v.as_object()) {
                for (k, v) in env_map {
                    if let Some(val) = v.as_str()
                        && mcp_env_value_is_literal_secret(k, val)
                    {
                        findings.push(format!("mcpServers.{server_id}.env.{k}"));
                    }
                }
            }
        }
    }

    findings.sort();
    Ok(findings)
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
    // The old flag allowed arbitrary hosts. Never inherit it as LAN consent.
    if let Some(servers) = value
        .pointer_mut("/runtime/remoteServers")
        .and_then(serde_json::Value::as_array_mut)
    {
        for server in servers
            .iter_mut()
            .filter_map(serde_json::Value::as_object_mut)
        {
            server.remove("allowInLocalOnly");
        }
    }
    let explicit_caps = value.pointer("/budget/monthlyUsd").is_some();
    let mut cfg: NexusConfig =
        serde_json::from_value(value).map_err(|e| ConfigError::parse(source, e))?;
    // Legacy provider-specific limits take precedence over newly introduced defaults.
    if !explicit_caps {
        for (id, provider) in &cfg.providers {
            if provider.monthly_budget_usd.is_some() {
                cfg.budget.monthly_usd.remove(id);
            }
        }
    }
    for server in &cfg.runtime.remote_servers {
        if let Some(ref token_ref) = server.auth_token_ref {
            validate_remote_token_ref(token_ref).map_err(|e| ConfigError::parse(source, e))?;
        }
    }
    if cfg.routing.image_gen.as_deref() == Some(DEFAULT_IMAGE_MODEL)
        && cfg.models.image_gen.is_some()
        && cfg.models.image_gen != cfg.routing.image_gen
        && cfg
            .routing
            .model_aliases
            .get(DEFAULT_RETIRED_OPENAI_IMAGE_MODEL)
            .is_some_and(|target| target == DEFAULT_IMAGE_MODEL)
    {
        cfg.routing.image_gen = None;
    }
    for (id, provider) in &mut cfg.providers {
        provider.models = normalize_catalog(id, std::mem::take(&mut provider.models))
            .map_err(|error| ConfigError::parse(source, error))?
            .into_iter()
            .map(ProviderModelEntry::Tagged)
            .collect();
    }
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
    }},
    "anthropic": {{
      "apiKey": "{{env:ANTHROPIC_API_KEY}}",
      "baseUrl": "{DEFAULT_ANTHROPIC_BASE_URL}"
    }},
    "ollama": {{
      "baseUrl": "{DEFAULT_OLLAMA_BASE_URL}",
      "enabled": true
    }}
  }},
  "budget": {{
    "enabled": true,
    "billingCycleDay": 1,
    "downgradeAtPercent": 75,
    "pauseBackgroundAtPercent": 90,
    "onLimitReached": "downgrade_triage",
    "monthlyUsd": {{"openai": 40, "gemini": 10}},
    "downgradeThreshold": 0.75,
    "pauseThreshold": 0.9
  }},
  "privacy": {{
    "cloudModelUsage": true,
    "localOnlyRequests": false
  }},
  "runtime": {{
    "errorBodyLimit": {DEFAULT_ERROR_BODY_LIMIT}
  }},
  "mcpServers": {{
    "gmail": {{
      "label": "Gmail",
      "description": "Search and read receipt emails for subscription tracking and summaries.",
      "enabled": true,
      "mode": "live_native",
      "synthetic": false,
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
      "mode": "live_native",
      "synthetic": false,
      "permissions": {{
        "read_sheet": "allow",
        "append_rows": "ask",
        "update_sheet": "ask"
      }},
      "defaultPermission": "ask"
    }},
    "google-drive": {{
      "label": "Google Drive",
      "description": "Search, read metadata, and export text from Drive files; governed uploads and sharing.",
      "enabled": true,
      "mode": "live_native",
      "synthetic": false,
      "permissions": {{
        "search_files": "allow",
        "list_folder": "allow",
        "read_file_metadata": "allow",
        "export_text": "allow",
        "upload_file": "ask",
        "update_file": "ask",
        "share_file": "ask",
        "delete_file": "deny"
      }},
      "defaultPermission": "ask"
    }},
    "google-calendar": {{
      "label": "Google Calendar",
      "description": "Inspect upcoming events and free slots for Overview reminders; governed event writes.",
      "enabled": true,
      "mode": "live_native",
      "synthetic": false,
      "permissions": {{
        "list_events": "allow",
        "get_event": "allow",
        "find_free_slots": "allow",
        "create_event": "ask",
        "update_event": "ask",
        "delete_event": "deny"
      }},
      "defaultPermission": "ask"
    }}
  }},
  "schedules": [],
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
    let text = match safe_fs::text(path, path) {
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
    for (id, default_cfg) in default_mcp_servers() {
        servers.entry(id).or_insert(default_cfg);
    }
    for server in servers.values_mut() {
        for (k, v) in server.env.iter_mut() {
            if mcp_env_value_is_literal_secret(k, v) {
                *v = crate::redact::REDACTED.to_string();
            } else if !v.contains("{env:") {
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
    validate_mcp_server_env(server_id, &server.env)?;
    let text = match safe_fs::text(path, path) {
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
        safe_fs::mkdir(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    let mut json = serde_json::to_string_pretty(&value).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    json.push('\n');
    safe_fs::write(
        safe_fs::parent(path).map_err(|e| ConfigError::io(path, e))?,
        path,
        &json,
    )
    .map_err(|e| ConfigError::io(path, e))?;

    parse_config(&json, path, env)
}

/// Updates only `mode` and `synthetic` for `mcpServers.<server_id>` in `config.jsonc`,
/// preserving existing env entries intact.
pub fn update_mcp_server_mode_in_file(
    path: &Path,
    server_id: &str,
    mode: McpServerMode,
) -> Result<NexusConfig> {
    let text = match safe_fs::text(path, path) {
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

    if !servers_obj.contains_key(server_id)
        && let Some(default_cfg) = default_mcp_servers().remove(server_id)
    {
        let def_val = serde_json::to_value(default_cfg).map_err(|e| ConfigError::Serialize {
            what: CONFIG_FILE,
            message: e.to_string(),
        })?;
        servers_obj.insert(server_id.to_string(), def_val);
    }

    let entry = servers_obj
        .get_mut(server_id)
        .and_then(|v| v.as_object_mut())
        .ok_or_else(|| {
            ConfigError::parse(
                path,
                format!("MCP server `{server_id}` not found in config.jsonc"),
            )
        })?;
    let mode_val = serde_json::to_value(mode).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    entry.insert("mode".to_string(), mode_val);
    entry.insert(
        "synthetic".to_string(),
        serde_json::Value::Bool(mode == McpServerMode::Mock),
    );

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        safe_fs::mkdir(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    let mut json = serde_json::to_string_pretty(&value).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    json.push('\n');
    safe_fs::write(
        safe_fs::parent(path).map_err(|e| ConfigError::io(path, e))?,
        path,
        &json,
    )
    .map_err(|e| ConfigError::io(path, e))?;

    parse_config(&json, path, &|k| std::env::var(k).ok())
}

/// Shared helper to update one or more top-level sections in `config.jsonc`
/// while preserving raw `{env:...}` placeholders.
fn update_config_sections_with_env(
    path: &Path,
    updates: &[(&str, serde_json::Value)],
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    let text = match safe_fs::text(path, path) {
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

    for (key, val) in updates {
        root.insert((*key).to_string(), val.clone());
    }

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        safe_fs::mkdir(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    let mut json = serde_json::to_string_pretty(&value).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    json.push('\n');
    safe_fs::write(
        safe_fs::parent(path).map_err(|e| ConfigError::io(path, e))?,
        path,
        &json,
    )
    .map_err(|e| ConfigError::io(path, e))?;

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
    let notif_val = serde_json::to_value(notifications).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("notifications", notif_val)], env)
}

/// Updates `governance` and `budget` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_privacy_settings_in_file(
    path: &Path,
    governance: &GovernanceConfig,
    budget: &BudgetConfig,
) -> Result<NexusConfig> {
    let gov_val = serde_json::to_value(governance).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    let budget_val = serde_json::to_value(budget).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(
        path,
        &[("governance", gov_val), ("budget", budget_val)],
        &|k| std::env::var(k).ok(),
    )
}

/// Updates `runtime` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_runtime_settings_in_file(
    path: &Path,
    runtime: &RuntimeConfig,
) -> Result<NexusConfig> {
    for server in &runtime.remote_servers {
        if let Some(ref token_ref) = server.auth_token_ref {
            validate_remote_token_ref(token_ref)?;
        }
    }
    let rt_val = serde_json::to_value(runtime).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("runtime", rt_val)], &|k| std::env::var(k).ok())
}

fn update_runtime_subkey_in_file(
    path: &Path,
    subkey: &str,
    subval: serde_json::Value,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    let text = match safe_fs::text(path, path) {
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
    let rt_entry = root
        .entry("runtime".to_string())
        .or_insert_with(|| serde_json::json!({}));
    if !rt_entry.is_object() {
        *rt_entry = serde_json::json!({});
    }
    if let Some(rt_obj) = rt_entry.as_object_mut() {
        rt_obj.insert(subkey.to_string(), subval);
    }

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        safe_fs::mkdir(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    let mut json = serde_json::to_string_pretty(&value).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    json.push('\n');
    safe_fs::write(
        safe_fs::parent(path).map_err(|e| ConfigError::io(path, e))?,
        path,
        &json,
    )
    .map_err(|e| ConfigError::io(path, e))?;

    parse_config(&json, path, env)
}

/// Updates `runtime.sandbox` in `config.jsonc` while preserving comments/placeholders and other `runtime` fields.
pub fn update_sandbox_settings_in_file(
    path: &Path,
    sandbox: &SandboxConfig,
) -> Result<NexusConfig> {
    let val = serde_json::to_value(sandbox).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_runtime_subkey_in_file(path, "sandbox", val, &|k| std::env::var(k).ok())
}

/// Updates `runtime.remoteServers` in `config.jsonc` after ensuring no raw `nxr_*` tokens are persisted.
pub fn update_remote_servers_in_file(
    path: &Path,
    servers: &[RemoteRuntimeConfig],
) -> Result<NexusConfig> {
    for server in servers {
        if let Some(ref token_ref) = server.auth_token_ref {
            validate_remote_token_ref(token_ref)?;
        }
    }
    let val = serde_json::to_value(servers).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_runtime_subkey_in_file(path, "remoteServers", val, &|k| std::env::var(k).ok())
}

/// Updates `updates` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_update_settings_in_file(path: &Path, updates: &UpdateConfig) -> Result<NexusConfig> {
    let upd_val = serde_json::to_value(updates).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("updates", upd_val)], &|k| std::env::var(k).ok())
}

/// Updates `backup` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_backup_settings_in_file(path: &Path, backup: &BackupConfig) -> Result<NexusConfig> {
    let val = serde_json::to_value(backup).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("backup", val)], &|k| std::env::var(k).ok())
}

/// Updates `profile` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_profile_in_file(path: &Path, profile: &ProfileConfig) -> Result<NexusConfig> {
    let value = serde_json::to_value(profile).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("profile", value)], &|k| std::env::var(k).ok())
}

/// Updates `preferences` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_preferences_in_file(
    path: &Path,
    preferences: &PreferencesConfig,
) -> Result<NexusConfig> {
    let val = serde_json::to_value(preferences).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("preferences", val)], &|k| std::env::var(k).ok())
}

/// Updates `orchestrator.adapters.<adapter_id>` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_external_adapter_config_in_file(
    path: &Path,
    adapter_id: &str,
    cfg: &ExternalAdapterConfig,
) -> Result<NexusConfig> {
    update_external_adapter_config_in_file_with_env(path, adapter_id, cfg, &|k| {
        std::env::var(k).ok()
    })
}

/// Environment-injectable variant of [`update_external_adapter_config_in_file`] for tests.
pub fn update_external_adapter_config_in_file_with_env(
    path: &Path,
    adapter_id: &str,
    cfg: &ExternalAdapterConfig,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    let text = match safe_fs::text(path, path) {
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

    let orch = root
        .entry("orchestrator")
        .or_insert_with(|| serde_json::json!({}));
    if !orch.is_object() {
        *orch = serde_json::json!({});
    }
    let adapters = orch
        .as_object_mut()
        .ok_or_else(|| ConfigError::parse(path, "orchestrator must be an object"))?
        .entry("adapters")
        .or_insert_with(|| serde_json::json!({}));
    if !adapters.is_object() {
        *adapters = serde_json::json!({});
    }
    let cfg_val = serde_json::to_value(cfg).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    if let Some(map) = adapters.as_object_mut() {
        map.insert(adapter_id.to_string(), cfg_val.clone());
    }
    if let Some(legacy) = root
        .get_mut("externalAdapters")
        .and_then(|v| v.as_object_mut())
        && legacy.contains_key(adapter_id)
    {
        legacy.insert(adapter_id.to_string(), cfg_val);
    }

    let orch_val = root
        .get("orchestrator")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    let mut updates = vec![("orchestrator", orch_val)];
    if let Some(legacy_val) = root.get("externalAdapters").cloned() {
        updates.push(("externalAdapters", legacy_val));
    }
    update_config_sections_with_env(path, &updates, env)
}

/// Updates the auto-routing settings in `config.jsonc` while preserving other `chat` fields.
pub fn update_auto_routing_in_file(
    path: &Path,
    settings: &AutoRoutingConfig,
) -> Result<NexusConfig> {
    let existing_chat = safe_fs::text(path, path)
        .ok()
        .and_then(|text| {
            jsonc_parser::parse_to_serde_value::<serde_json::Value>(
                &text,
                &jsonc_parser::ParseOptions::default(),
            )
            .ok()
        })
        .and_then(|v| v.get("chat").cloned())
        .and_then(|c| serde_json::from_value::<ChatConfig>(c).ok())
        .unwrap_or_default();
    let chat = serde_json::to_value(ChatConfig {
        auto_routing: settings.clone(),
        max_output_tokens: existing_chat.max_output_tokens,
        session_idle_reset_hours: existing_chat.session_idle_reset_hours,
        enable_builtin_tools: existing_chat.enable_builtin_tools,
        enable_coding_tools: existing_chat.enable_coding_tools,
        builtin_tool_policies: existing_chat.builtin_tool_policies,
    })
    .map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("chat", chat)], &|k| std::env::var(k).ok())
}

pub(crate) fn update_chat_tools_in_file(
    path: &Path,
    enable_builtin_tools: bool,
    enable_coding_tools: Option<bool>,
    builtin_tool_policies: &BTreeMap<String, ToolPermission>,
) -> Result<NexusConfig> {
    let mut existing_chat = safe_fs::text(path, path)
        .ok()
        .and_then(|text| {
            jsonc_parser::parse_to_serde_value::<serde_json::Value>(
                &text,
                &jsonc_parser::ParseOptions::default(),
            )
            .ok()
        })
        .and_then(|v| v.get("chat").cloned())
        .and_then(|c| serde_json::from_value::<ChatConfig>(c).ok())
        .unwrap_or_default();
    existing_chat.enable_builtin_tools = enable_builtin_tools;
    if let Some(enabled) = enable_coding_tools {
        existing_chat.enable_coding_tools = enabled;
    }
    existing_chat.builtin_tool_policies = default_builtin_tool_policies();
    for (name, perm) in builtin_tool_policies {
        if crate::tools::find_builtin_tool(name.strip_prefix("builtin:").unwrap_or(name)).is_some()
        {
            existing_chat
                .builtin_tool_policies
                .insert(name.clone(), *perm);
        }
    }
    let chat = serde_json::to_value(existing_chat).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("chat", chat)], &|k| std::env::var(k).ok())
}

/// Updates `memory` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_memory_config_in_file(path: &Path, memory: &MemoryConfig) -> Result<NexusConfig> {
    update_memory_config_in_file_with_env(path, memory, &|k| std::env::var(k).ok())
}

/// Environment-injectable variant of [`update_memory_config_in_file`] for tests.
pub fn update_memory_config_in_file_with_env(
    path: &Path,
    memory: &MemoryConfig,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    let mem_val = serde_json::to_value(memory).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("memory", mem_val)], env)
}

/// Updates `privacy`, `models`, and `routing` in `config.jsonc` while preserving `{env:...}` placeholders.
pub fn update_privacy_routing_in_file(
    path: &Path,
    privacy: &PrivacyConfig,
    models: &ModelTiers,
    routing: &RoutingConfig,
) -> Result<NexusConfig> {
    update_privacy_routing_in_file_with_env(path, privacy, models, routing, &|k| {
        std::env::var(k).ok()
    })
}

pub fn update_privacy_routing_in_file_with_env(
    path: &Path,
    privacy: &PrivacyConfig,
    models: &ModelTiers,
    routing: &RoutingConfig,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    let privacy_val = serde_json::to_value(privacy).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    let models_val = serde_json::to_value(models).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    let routing_val = serde_json::to_value(routing).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(
        path,
        &[
            ("privacy", privacy_val),
            ("models", models_val),
            ("routing", routing_val),
        ],
        env,
    )
}

/// Updates budget thresholds while preserving other raw config sections.
pub fn update_budget_in_file(path: &Path, budget: &BudgetConfig) -> Result<NexusConfig> {
    let value = serde_json::to_value(budget).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    update_config_sections_with_env(path, &[("budget", value)], &|k| std::env::var(k).ok())
}

/// Updates `providers.<provider_id>` (and `budget.monthlyUsd.<provider_id>` when specified) in `config.jsonc`
/// without overwriting any existing `{env:...}` `apiKey` placeholder.
///
/// `monthly_budget_usd`:
/// - `None`: leave existing budget cap unchanged.
/// - `Some(None)` or `Some(Some(v))` with `!v.is_finite() || v <= 0.0`: clear cap (Unlimited).
/// - `Some(Some(v))` with `v > 0.0`: clamp to `0.01..=100_000.0` and save cap.
pub fn update_provider_in_file(
    path: &Path,
    provider_id: &str,
    base_url: Option<&str>,
    monthly_budget_usd: Option<Option<f64>>,
    enabled: Option<bool>,
    models: Option<&[ProviderModelEntry]>,
) -> Result<NexusConfig> {
    update_provider_in_file_with_env(
        path,
        provider_id,
        base_url,
        monthly_budget_usd,
        enabled,
        models,
        &|k| std::env::var(k).ok(),
    )
}

pub fn update_provider_in_file_with_env(
    path: &Path,
    provider_id: &str,
    base_url: Option<&str>,
    monthly_budget_usd: Option<Option<f64>>,
    enabled: Option<bool>,
    models: Option<&[ProviderModelEntry]>,
    env: &impl Fn(&str) -> Option<String>,
) -> Result<NexusConfig> {
    let text = match safe_fs::text(path, path) {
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

    if !root.contains_key("providers") || root.get("providers").is_some_and(|v| v.is_null()) {
        root.insert(
            "providers".to_string(),
            serde_json::Value::Object(serde_json::Map::new()),
        );
    }
    let providers_obj = root
        .get_mut("providers")
        .and_then(|v| v.as_object_mut())
        .ok_or_else(|| ConfigError::parse(path, "`providers` in config.jsonc must be an object"))?;

    let provider_entry = providers_obj
        .entry(provider_id.to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let provider_obj = provider_entry.as_object_mut().ok_or_else(|| {
        ConfigError::parse(
            path,
            format!("`providers.{provider_id}` in config.jsonc must be an object"),
        )
    })?;

    if let Some(url) = base_url {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            provider_obj.remove("baseUrl");
        } else {
            provider_obj.insert(
                "baseUrl".to_string(),
                serde_json::Value::String(trimmed.to_string()),
            );
        }
    }
    if let Some(en) = enabled {
        provider_obj.insert("enabled".to_string(), serde_json::Value::Bool(en));
    }
    if let Some(models) = models {
        provider_obj.insert("models".to_string(), serde_json::json!(models));
    }
    // Never retain or echo raw literal provider credentials back into config.jsonc on save;
    // keep only indirect `{env:...}` references (credentials belong in auth.json 0600 or env vars).
    if let Some(raw_key) = provider_obj.get("apiKey").and_then(|v| v.as_str())
        && !raw_key.trim().is_empty()
        && !is_valid_secret_reference(raw_key)
    {
        provider_obj.remove("apiKey");
    }
    if let Some(budget_update) = monthly_budget_usd {
        let normalized = budget_update
            .filter(|cap| cap.is_finite() && *cap > 0.0)
            .map(|cap| cap.clamp(0.01, 100_000.0));
        match normalized {
            Some(sanitized) => {
                provider_obj.insert("monthlyBudgetUsd".to_string(), serde_json::json!(sanitized));
                let budget_val = root
                    .entry("budget".to_string())
                    .or_insert_with(|| serde_json::json!({}));
                if let Some(budget_obj) = budget_val.as_object_mut() {
                    let monthly_val = budget_obj
                        .entry("monthlyUsd".to_string())
                        .or_insert_with(|| serde_json::json!({}));
                    if let Some(monthly_obj) = monthly_val.as_object_mut() {
                        monthly_obj.insert(provider_id.to_string(), serde_json::json!(sanitized));
                    }
                }
            }
            None => {
                provider_obj.remove("monthlyBudgetUsd");
                if let Some(monthly_obj) = root
                    .get_mut("budget")
                    .and_then(|v| v.as_object_mut())
                    .and_then(|b| b.get_mut("monthlyUsd"))
                    .and_then(|v| v.as_object_mut())
                {
                    monthly_obj.remove(provider_id);
                }
            }
        }
    }

    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        safe_fs::mkdir(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    let mut json = serde_json::to_string_pretty(&value).map_err(|e| ConfigError::Serialize {
        what: CONFIG_FILE,
        message: e.to_string(),
    })?;
    json.push('\n');
    safe_fs::write(
        safe_fs::parent(path).map_err(|e| ConfigError::io(path, e))?,
        path,
        &json,
    )
    .map_err(|e| ConfigError::io(path, e))?;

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
    pub fn load(paths: NexusPaths) -> Result<Self> {
        Self::load_with_env(paths, &|k| std::env::var(k).ok())
    }

    /// Ensures directories, `config.jsonc`, `auth.json` and `schema.json` exist, then loads.
    pub fn init(paths: NexusPaths) -> Result<Self> {
        let root = paths.root();
        let mark = super::ownership::eligible(root).map_err(|e| ConfigError::io(root, e))?;
        paths.ensure_dirs()?;
        for file in [
            paths.config_file(),
            paths.auth_file(),
            paths.database_file(),
            paths.schema_file(),
        ] {
            safe_fs::check(root, &file).map_err(|e| ConfigError::io(&file, e))?;
        }
        let cfg = paths.config_file();
        if safe_fs::check(root, &cfg)
            .map_err(|e| ConfigError::io(&cfg, e))?
            .is_none()
        {
            safe_fs::write(root, &cfg, default_config_jsonc())
                .map_err(|e| ConfigError::io(&cfg, e))?;
        }
        let auth = paths.auth_file();
        if safe_fs::check(root, &auth)
            .map_err(|e| ConfigError::io(&auth, e))?
            .is_none()
        {
            AuthStore::default().save(&auth)?;
        }
        write_schema(&paths)?;
        let loaded = Self::load(paths)?;
        if mark {
            let root = loaded.paths.root();
            super::ownership::mark(root).map_err(|e| ConfigError::io(root, e))?;
        }
        Ok(loaded)
    }

    pub fn load_with_env(paths: NexusPaths, env: &impl Fn(&str) -> Option<String>) -> Result<Self> {
        let cfg_path = paths.config_file();
        let mut config = match safe_fs::text(&cfg_path, &cfg_path) {
            Ok(text) => parse_config(&text, &cfg_path, env)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => NexusConfig::default(),
            Err(e) => return Err(ConfigError::io(&cfg_path, e)),
        };
        let auth = AuthStore::load(&paths.auth_file())?;
        // Resolve `auth:<key>` indirect secret references in MCP server env maps from auth.json.
        for server in config.mcp_servers.values_mut() {
            for val in server.env.values_mut() {
                if let Some(auth_key) = val.trim().strip_prefix("auth:")
                    && !auth_key.trim().is_empty()
                {
                    if let Some(secret) = auth.api_key(auth_key.trim()) {
                        *val = secret.to_string();
                    } else {
                        tracing::warn!(
                            key = %redact(auth_key.trim()),
                            "MCP env references missing auth.json credential"
                        );
                        val.clear();
                    }
                }
            }
        }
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

    /// Resolves a remote server bearer token from `{env:...}` or `auth.json`.
    pub fn resolve_remote_token(&self, server: &RemoteRuntimeConfig) -> Option<String> {
        self.resolve_remote_token_with_env(server, &|k| std::env::var(k).ok())
    }

    /// Environment-injectable variant of [`Config::resolve_remote_token`].
    pub fn resolve_remote_token_with_env(
        &self,
        server: &RemoteRuntimeConfig,
        env: &impl Fn(&str) -> Option<String>,
    ) -> Option<String> {
        if let Some(raw_ref) = server.auth_token_ref.as_deref().map(str::trim)
            && !raw_ref.is_empty()
        {
            if raw_ref.contains("{env:") {
                let resolved = interpolate_env(raw_ref, env);
                let trimmed = resolved.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            } else if let Some(auth_key) = raw_ref.strip_prefix("auth:") {
                if let Some(tok) = self.auth.api_key(auth_key.trim()) {
                    return Some(tok.to_string());
                }
            } else if let Some(tok) = self.auth.api_key(raw_ref) {
                return Some(tok.to_string());
            }
        }
        self.auth
            .api_key(&format!("remote:{}", server.id))
            .map(str::to_string)
    }
}

/// Writes `schema.json` to an explicit path, creating parent directories if needed.
pub fn write_schema_to(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        safe_fs::mkdir(parent).map_err(|e| ConfigError::io(parent, e))?;
    }
    safe_fs::write(
        safe_fs::parent(path).map_err(|e| ConfigError::io(path, e))?,
        path,
        config_schema_json()?,
    )
    .map_err(|e| ConfigError::io(path, e))?;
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
        assert_eq!(cfg.config.models.image_gen, None);
    }

    #[test]
    fn partial_config_keeps_other_defaults() {
        let (_d, paths) = setup(Some(r#"{ "models": { "primary": "gemini/x" } }"#), None);
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(cfg.config.models.primary.as_deref(), Some("gemini/x"));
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
            Some(
                r#"{ "unknownOpenai": "sk-proj-secret123456", "unknownGemini": "AIzaSySecret12345678" }"#,
            ),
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
        assert!(raw.contains("\"monthlyUsd\":"), "{raw}");
        assert!(raw.contains("\"billingCycleDay\": 1"), "{raw}");
        assert!(
            raw.contains("\"onLimitReached\": \"downgrade_triage\""),
            "{raw}"
        );
        assert!(!raw.contains("openai/gpt-6.1-terra"), "{raw}");
        assert!(!raw.contains("gemini/gemini-3.8-flash"), "{raw}");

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
        assert_eq!(parsed.budget.monthly_usd.get("anthropic"), None);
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
        assert!(cfg.config.routing.model_aliases.is_empty());
        assert_eq!(cfg.config.routing.image_gen, None);
        assert_eq!(cfg.config.runtime.error_body_limit, 500);
        // Legacy models.imageGen override is still honored when routing.imageGen is default.
        assert_eq!(cfg.config.effective_image_gen(), Some("openai/gpt-image-2"));
        // v0.4 backward-compatible defaults for Anthropic, Ollama, localInference, and privacy.
        assert_eq!(
            cfg.config.providers["anthropic"].base_url.as_deref(),
            Some(DEFAULT_ANTHROPIC_BASE_URL)
        );
        assert_eq!(cfg.config.providers["anthropic"].monthly_budget_usd, None);
        assert_eq!(
            cfg.config.providers["ollama"].base_url.as_deref(),
            Some(DEFAULT_OLLAMA_BASE_URL)
        );
        assert!(cfg.config.providers["ollama"].is_enabled());
        assert_eq!(cfg.config.routing.local_inference, None);
        assert!(cfg.config.privacy.cloud_model_usage);
        assert!(!cfg.config.privacy.local_only_requests);
    }

    #[test]
    fn anthropic_key_precedence_env_auth_config() {
        let (_d, paths) = setup(
            Some(r#"{ "providers": { "anthropic": { "apiKey": "sk-ant-config-123" } } }"#),
            Some(r#"{ "anthropic": { "type": "api", "key": "sk-ant-auth-123" } }"#),
        );
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        let env_hit = cfg
            .resolve_api_key_with_env(
                "anthropic",
                &env_from(&[("ANTHROPIC_API_KEY", "sk-ant-env-123")]),
            )
            .unwrap();
        assert_eq!(env_hit.source, KeySource::Env);
        assert_eq!(env_hit.value, "sk-ant-env-123");

        let auth_hit = cfg
            .resolve_api_key_with_env("anthropic", &env_from(&[]))
            .unwrap();
        assert_eq!(auth_hit.source, KeySource::AuthFile);
        assert_eq!(auth_hit.value, "sk-ant-auth-123");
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
            Some("openai/gpt-image-2.6-sunburst")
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
        assert!(config_raw.contains("\"monthlyUsd\":"));
        assert!(config_raw.contains("\"openai\": 40"));
        assert!(config_raw.contains("\"gemini\": 10"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(paths.auth_file())
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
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
        assert_eq!(
            on_disk.replace("\r\n", "\n"),
            expected,
            "repo-root schema.json is out of sync with NexusConfig"
        );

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
        assert!(!gmail.synthetic);
        assert_eq!(gmail.effective_mode(), McpServerMode::LiveNative);
        assert_eq!(
            gmail.permission_for("search_messages"),
            ToolPermission::Allow
        );
        assert_eq!(gmail.permission_for("read_message"), ToolPermission::Allow);
        assert_eq!(gmail.permission_for("create_draft"), ToolPermission::Ask);
        assert_eq!(gmail.permission_for("send_email"), ToolPermission::Deny);
        assert_eq!(gmail.permission_for("delete_email"), ToolPermission::Deny);
        assert_eq!(gmail.permission_for("unknown_tool"), ToolPermission::Ask);

        let sheets = &cfg.config.mcp_servers["google-sheets"];
        assert!(sheets.enabled);
        assert!(!sheets.synthetic);
        assert_eq!(sheets.effective_mode(), McpServerMode::LiveNative);
        assert_eq!(sheets.permission_for("read_sheet"), ToolPermission::Allow);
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
            mode: Some(McpServerMode::Stdio),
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
        let cfg =
            update_mcp_server_in_file_with_env(&paths.config_file(), "gmail", &updated_gmail, &env)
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
        let (_d, paths) = setup(
            Some(r#"{ "models": { "primary": "openai/gpt-6.1-terra" } }"#),
            None,
        );
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert!(cfg.config.schedules.is_empty());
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

    #[test]
    fn legacy_config_omitting_governance_and_new_runtime_fields_gets_defaults() {
        let cfg = parse_config(
            r#"{
              "runtime": { "errorBodyLimit": 250 }
            }"#,
            Path::new("config.jsonc"),
            &|_| None,
        )
        .unwrap();
        assert_eq!(cfg.runtime.error_body_limit, 250);
        assert!(cfg.runtime.continue_in_tray);
        assert!(!cfg.runtime.start_at_login);
        assert_eq!(cfg.runtime.max_concurrent_runs, 2);
        assert!(cfg.runtime.bridge_enabled);
        assert_eq!(cfg.runtime.bridge_port, 0);
        assert_eq!(cfg.governance.autonomy_level, AutonomyLevel::Adaptive);
        assert_eq!(
            cfg.governance.action_matrix.get("local_file_read"),
            Some(&ToolPermission::Allow)
        );
        assert_eq!(
            cfg.governance.action_matrix.get("local_file_write"),
            Some(&ToolPermission::Ask)
        );
    }

    #[test]
    fn legacy_config_omitting_memory_gets_defaults_and_updates_preserve_env() {
        let (_d, paths) = setup(Some(&default_config_jsonc()), None);
        let cfg = Config::load_with_env(paths.clone(), &env_from(&[])).unwrap();
        assert!(cfg.config.memory.semantic_search_enabled);
        assert_eq!(
            cfg.config.memory.embedding_provider,
            EmbeddingProvider::Auto
        );
        assert_eq!(cfg.config.memory.embedding_model, None);
        assert_eq!(cfg.config.memory.chunk_size_chars, 1200);
        assert_eq!(cfg.config.memory.chunk_overlap_chars, 200);
        assert_eq!(cfg.config.memory.top_k, 5);
        assert!((cfg.config.memory.min_score - 0.25).abs() < 1e-6);
        assert_eq!(cfg.config.memory.max_context_tokens, 2000);

        let next = MemoryConfig {
            semantic_search_enabled: true,
            embedding_provider: EmbeddingProvider::Ollama,
            embedding_model: Some("nomic-embed-text".into()),
            top_k: 8,
            ..Default::default()
        };
        let env = env_from(&[("OPENAI_API_KEY", "sk-live-openai-1234567890")]);
        let updated =
            update_memory_config_in_file_with_env(&paths.config_file(), &next, &env).unwrap();
        assert_eq!(updated.memory.embedding_provider, EmbeddingProvider::Ollama);
        assert_eq!(
            updated.memory.embedding_model.as_deref(),
            Some("nomic-embed-text")
        );
        assert_eq!(updated.memory.top_k, 8);

        let on_disk = fs::read_to_string(paths.config_file()).unwrap();
        assert!(on_disk.contains("{env:OPENAI_API_KEY}"), "{on_disk}");
        assert!(!on_disk.contains("sk-live-openai"), "{on_disk}");
    }

    // --- path resolution ------------------------------------------------------------

    #[test]
    fn config_dir_env_override_wins() {
        let dir = TempDir::new().unwrap();
        let expected = dir.path().join("nx");
        let p =
            NexusPaths::resolve_with(|k| (k == CONFIG_DIR_ENV).then(|| expected.clone())).unwrap();
        assert_eq!(p.root(), expected);
        for candidate in [
            dir.path(),
            dir.path().ancestors().last().unwrap(),
            Path::new("../relative"),
        ] {
            assert!(
                NexusPaths::resolve_with(|k| match k {
                    CONFIG_DIR_ENV => Some(candidate.to_owned()),
                    "HOME" => Some(dir.path().to_owned()),
                    _ => None,
                })
                .is_err()
            );
        }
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

    #[test]
    fn auth_google_oauth_roundtrip_and_masked_debug() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(AUTH_FILE);
        let mut store = AuthStore::default();
        store.set_api_key("openai", "sk-roundtrip-123456");
        store.set_google_oauth(GoogleOAuthTokens {
            client_id: "12345.apps.googleusercontent.com".into(),
            client_secret: Some("GOCSPX-secret98765".into()),
            access_token: "ya29.accessSecretToken".into(),
            refresh_token: Some("1//0gRefreshSecretToken".into()),
            expires_at: 1_900_000_000,
            granted_scopes: vec!["https://www.googleapis.com/auth/gmail.readonly".into()],
            account_email: Some("user@gmail.com".into()),
        });

        let dbg = format!("{:?}", store.google_oauth().unwrap());
        assert!(!dbg.contains("GOCSPX-secret98765"), "{dbg}");
        assert!(!dbg.contains("ya29.accessSecretToken"), "{dbg}");
        assert!(!dbg.contains("1//0gRefreshSecretToken"), "{dbg}");
        assert!(dbg.contains("12345.apps.googleusercontent.com"), "{dbg}");

        store.save(&path).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"googleOAuth\""), "{raw}");

        let loaded = AuthStore::load(&path).unwrap();
        assert_eq!(loaded.api_key("openai"), Some("sk-roundtrip-123456"));
        let oauth = loaded.google_oauth().unwrap();
        assert_eq!(oauth.account_email.as_deref(), Some("user@gmail.com"));
        assert_eq!(oauth.access_token, "ya29.accessSecretToken");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn mcp_server_mode_falls_back_safely_when_omitted() {
        let (_d, paths) = setup(
            Some(
                r#"{
                    "mcpServers": {
                        "gmail": { "enabled": true, "synthetic": true },
                        "custom": { "enabled": true, "synthetic": false, "command": "node" },
                        "live": { "enabled": true, "mode": "live_native", "synthetic": false }
                    }
                }"#,
            ),
            None,
        );
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(
            cfg.config.mcp_servers["gmail"].effective_mode(),
            McpServerMode::Mock
        );
        assert_eq!(
            cfg.config.mcp_servers["custom"].effective_mode(),
            McpServerMode::Stdio
        );
        assert_eq!(
            cfg.config.mcp_servers["live"].effective_mode(),
            McpServerMode::LiveNative
        );
    }

    #[test]
    fn runtime_sandbox_and_remote_servers_are_backward_compatible() {
        let (_d, paths) = setup(Some(r#"{ "runtime": { "maxConcurrentRuns": 4 } }"#), None);
        let cfg = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(cfg.config.runtime.max_concurrent_runs, 4);
        assert!(!cfg.config.runtime.sandbox.enabled);
        assert_eq!(cfg.config.runtime.sandbox.engine, ContainerEngine::Docker);
        assert_eq!(cfg.config.runtime.sandbox.default_image, "ubuntu:24.04");
        assert_eq!(
            cfg.config.runtime.sandbox.network_mode,
            SandboxNetworkMode::None
        );
        assert_eq!(cfg.config.runtime.sandbox.memory_limit_mb, 2048);
        assert_eq!(cfg.config.runtime.sandbox.cpu_limit, 2.0);
        assert!(cfg.config.runtime.sandbox.read_only_rootfs);
        assert!(cfg.config.runtime.remote_servers.is_empty());
    }

    #[test]
    fn remote_token_rejects_raw_nxr_in_config_and_resolves_auth_and_env() {
        let (_d, paths) = setup(
            Some(
                r#"{
                    "runtime": {
                        "remoteServers": [
                            { "id": "lan-1", "name": "LAN", "url": "http://192.168.1.50:7420", "authTokenRef": "nxr_raw_secret_123" }
                        ]
                    }
                }"#,
            ),
            None,
        );
        let err = Config::load_with_env(paths, &env_from(&[])).unwrap_err();
        assert!(err.to_string().contains("auth.json"), "{err}");

        let (_d2, paths2) = setup(
            Some(
                r#"{
                    "runtime": {
                        "remoteServers": [
                            { "id": "lan-auth", "name": "Auth", "url": "http://127.0.0.1:7420", "authTokenRef": "auth:remote:lan-auth" },
                            { "id": "lan-env", "name": "Env", "url": "http://127.0.0.1:7421", "authTokenRef": "{env:REMOTE_NXR}" }
                        ]
                    }
                }"#,
            ),
            Some(r#"{ "remote:lan-auth": { "type": "api", "key": "nxr_from_auth_999" } }"#),
        );
        let env = env_from(&[("REMOTE_NXR", "nxr_from_env_777")]);
        let cfg = Config::load_with_env(paths2, &env).unwrap();
        assert_eq!(
            cfg.config.runtime.remote_servers[0]
                .auth_token_ref
                .as_deref(),
            Some("auth:remote:lan-auth")
        );
        assert_eq!(
            cfg.config.runtime.remote_servers[1]
                .auth_token_ref
                .as_deref(),
            Some("{env:REMOTE_NXR}")
        );
        assert_eq!(
            cfg.resolve_remote_token_with_env(&cfg.config.runtime.remote_servers[0], &env)
                .as_deref(),
            Some("nxr_from_auth_999")
        );
        assert_eq!(
            cfg.resolve_remote_token_with_env(&cfg.config.runtime.remote_servers[1], &env)
                .as_deref(),
            Some("nxr_from_env_777")
        );
    }

    #[test]
    fn mcp_env_rejects_raw_literal_secrets_and_allows_env_and_auth_references() {
        let (_d, paths) = setup(Some(&default_config_jsonc()), None);
        let cfg_path = paths.config_file();

        // Raw literal secret in secret-named env key must be rejected.
        let bad_secret_key = McpServerConfig {
            enabled: true,
            mode: Some(McpServerMode::Stdio),
            synthetic: false,
            command: Some("node".into()),
            env: BTreeMap::from([("CUSTOM_API_TOKEN".into(), "raw-secret-literal-123".into())]),
            ..Default::default()
        };
        let err = update_mcp_server_in_file_with_env(
            &cfg_path,
            "custom",
            &bad_secret_key,
            &env_from(&[]),
        )
        .unwrap_err();
        assert!(err.to_string().contains("auth.json"), "{err}");

        // Recognized secret pattern even under a non-secret key name must also be rejected.
        let bad_pattern = McpServerConfig {
            enabled: true,
            mode: Some(McpServerMode::Stdio),
            synthetic: false,
            command: Some("node".into()),
            env: BTreeMap::from([("SOME_OPTION".into(), "sk-proj-secret1234567890".into())]),
            ..Default::default()
        };
        assert!(
            update_mcp_server_in_file_with_env(&cfg_path, "custom", &bad_pattern, &env_from(&[]))
                .is_err()
        );

        // Indirect references (`{env:...}`, `auth:...`, `{google_oauth:access_token}`) and non-secret options succeed.
        let good = McpServerConfig {
            enabled: true,
            mode: Some(McpServerMode::Stdio),
            synthetic: false,
            command: Some("node".into()),
            env: BTreeMap::from([
                ("CUSTOM_API_TOKEN".into(), "{env:CUSTOM_MCP_TOKEN}".into()),
                ("SERVICE_SECRET".into(), "auth:mcp:custom".into()),
                (
                    "GOOGLE_OAUTH_ACCESS_TOKEN".into(),
                    "{google_oauth:access_token}".into(),
                ),
                ("LOG_LEVEL".into(), "info".into()),
            ]),
            ..Default::default()
        };
        let mut auth = AuthStore::default();
        auth.set_api_key("mcp:custom", "resolved-from-auth-json");
        auth.save(&paths.auth_file()).unwrap();

        update_mcp_server_in_file_with_env(
            &cfg_path,
            "custom",
            &good,
            &env_from(&[("CUSTOM_MCP_TOKEN", "resolved-from-env")]),
        )
        .unwrap();

        let on_disk = fs::read_to_string(&cfg_path).unwrap();
        assert!(on_disk.contains("{env:CUSTOM_MCP_TOKEN}"), "{on_disk}");
        assert!(on_disk.contains("auth:mcp:custom"), "{on_disk}");
        assert!(!on_disk.contains("resolved-from-env"), "{on_disk}");
        assert!(!on_disk.contains("resolved-from-auth-json"), "{on_disk}");

        // Loading resolves both {env:...} and auth:<key> references cleanly.
        let loaded = Config::load_with_env(
            paths.clone(),
            &env_from(&[("CUSTOM_MCP_TOKEN", "resolved-from-env")]),
        )
        .unwrap();
        assert_eq!(
            loaded.config.mcp_servers["custom"]
                .env
                .get("CUSTOM_API_TOKEN")
                .map(String::as_str),
            Some("resolved-from-env")
        );
        assert_eq!(
            loaded.config.mcp_servers["custom"]
                .env
                .get("SERVICE_SECRET")
                .map(String::as_str),
            Some("resolved-from-auth-json")
        );

        // Legacy literal secrets remain loadable for backward compatibility, are masked in raw view,
        // and are flagged by scan_config_for_literal_secrets.
        let (_d2, legacy_paths) = setup(
            Some(
                r#"{
                    "providers": { "openai": { "apiKey": "sk-legacy-config-1234567890" } },
                    "mcpServers": { "legacy": { "enabled": true, "env": { "LEGACY_TOKEN": "plain-legacy-secret" } } }
                }"#,
            ),
            None,
        );
        let findings = scan_config_for_literal_secrets(&legacy_paths.config_file()).unwrap();
        assert!(
            findings.contains(&"providers.openai.apiKey".to_string()),
            "{findings:?}"
        );
        assert!(
            findings.contains(&"mcpServers.legacy.env.LEGACY_TOKEN".to_string()),
            "{findings:?}"
        );
        let raw_servers = load_raw_mcp_servers(&legacy_paths.config_file()).unwrap();
        assert_eq!(
            raw_servers["legacy"]
                .env
                .get("LEGACY_TOKEN")
                .map(String::as_str),
            Some(crate::redact::REDACTED)
        );
        // Provider save path strips legacy literal apiKey from config.jsonc so it is never echoed back.
        update_provider_in_file_with_env(
            &legacy_paths.config_file(),
            "openai",
            None,
            Some(Some(25.0)),
            Some(true),
            None,
            &env_from(&[]),
        )
        .unwrap();
        let updated_disk = fs::read_to_string(legacy_paths.config_file()).unwrap();
        assert!(
            !updated_disk.contains("sk-legacy-config-1234567890"),
            "{updated_disk}"
        );
    }

    #[test]
    fn default_budgets_are_capped_and_legacy_numeric_caps_load_cleanly() {
        let def = NexusConfig::default();
        assert_eq!(def.budget.monthly_usd["gemini"], 10.0);
        let custom = parse_config(
            r#"{"providers":{"openai":{"monthlyBudgetUsd":7}}}"#,
            Path::new("config.jsonc"),
            &env_from(&[]),
        )
        .unwrap();
        assert_eq!(custom.budget.monthly_usd["openai"], 7.0);
        let unlimited = parse_config(
            r#"{"budget":{"monthlyUsd":{}}}"#,
            Path::new("config.jsonc"),
            &env_from(&[]),
        )
        .unwrap();
        assert!(unlimited.budget.monthly_usd.is_empty());
        assert_eq!(def.providers["openai"].monthly_budget_usd, None);
        assert_eq!(def.providers["gemini"].monthly_budget_usd, None);
        assert_eq!(def.providers["anthropic"].monthly_budget_usd, None);
        assert!(def.budget.enabled);
        assert_eq!(def.budget.billing_cycle_day, 1);
        assert_eq!(def.budget.downgrade_at_percent, 75);
        assert_eq!(def.budget.pause_background_at_percent, 90);
        assert_eq!(
            def.budget.on_limit_reached,
            BudgetLimitAction::DowngradeTriage
        );

        let (_d, paths) = setup(
            Some(
                r#"{
                    "providers": {
                        "openai": { "monthlyBudgetUsd": 40.0 },
                        "gemini": { "monthlyBudgetUsd": 10.0 }
                    }
                }"#,
            ),
            None,
        );
        let loaded = Config::load_with_env(paths, &env_from(&[])).unwrap();
        assert_eq!(loaded.config.budget.monthly_usd.get("openai"), Some(&40.0));
        assert_eq!(loaded.config.budget.monthly_usd.get("gemini"), Some(&10.0));
        assert_eq!(loaded.config.budget.monthly_usd.get("anthropic"), None);
    }

    #[test]
    fn saving_provider_budgets_updates_config_without_touching_auth_json() {
        let (_d, paths) = setup(
            Some(&default_config_jsonc()),
            Some(r#"{"openai":{"key":"sk-keep-me-123456"}}"#),
        );
        let auth_before = fs::read_to_string(paths.auth_file()).unwrap();

        update_provider_in_file_with_env(
            &paths.config_file(),
            "openai",
            None,
            Some(Some(25.0)),
            None,
            None,
            &env_from(&[]),
        )
        .unwrap();
        update_provider_in_file_with_env(
            &paths.config_file(),
            "anthropic",
            None,
            Some(Some(15.0)),
            None,
            None,
            &env_from(&[]),
        )
        .unwrap();
        let after = update_provider_in_file_with_env(
            &paths.config_file(),
            "gemini",
            None,
            Some(None),
            None,
            None,
            &env_from(&[]),
        )
        .unwrap();

        assert_eq!(after.budget.monthly_usd.get("openai"), Some(&25.0));
        assert_eq!(after.budget.monthly_usd.get("anthropic"), Some(&15.0));
        assert_eq!(after.budget.monthly_usd.get("gemini"), None);
        assert_eq!(fs::read_to_string(paths.auth_file()).unwrap(), auth_before);
        let disk = fs::read_to_string(paths.config_file()).unwrap();
        assert!(!disk.contains("sk-keep-me-123456"));
    }
}
