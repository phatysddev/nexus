use std::collections::BTreeMap;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::mcp::ToolPermission;
use super::project::WorkspaceAccess;
/// Agent archetype defined in SRS §2.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AgentArchetype {
    #[default]
    Native,
    External,
    Generative,
}

/// Autonomy level defined in SRS §2.5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AutonomyLevel {
    Manual,
    #[default]
    Adaptive,
    Autonomous,
}

impl AutonomyLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Adaptive => "adaptive",
            Self::Autonomous => "autonomous",
        }
    }
}

/// Supported external coding agent CLI / bridge adapters (BYOA).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExternalAdapterKind {
    #[default]
    Codex,
    ClaudeCode,
    Antigravity,
}

impl ExternalAdapterKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::ClaudeCode => "claude_code",
            Self::Antigravity => "antigravity",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Codex => "Codex CLI",
            Self::ClaudeCode => "Claude Code",
            Self::Antigravity => "Antigravity",
        }
    }

    pub fn default_binaries(self) -> &'static [&'static str] {
        match self {
            Self::Codex => &["codex"],
            Self::ClaudeCode => &["claude"],
            Self::Antigravity => &["agy", "antigravity"],
        }
    }
}

/// Container sandbox network isolation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SandboxNetworkMode {
    #[default]
    None,
    Bridge,
}

impl SandboxNetworkMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Bridge => "bridge",
        }
    }
}

/// Where an external agent executes (`local`, `docker_sandbox`, or `remote`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionRuntime {
    #[default]
    Local,
    DockerSandbox,
    #[serde(alias = "cloud")]
    Remote,
}

impl ExecutionRuntime {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::DockerSandbox => "docker_sandbox",
            Self::Remote => "remote",
        }
    }
}

/// Privacy tier for stored reference images (`private` gates cloud upload via Approval Gate).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReferencePrivacyTier {
    #[default]
    Private,
    Public,
}

impl ReferencePrivacyTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Public => "public",
        }
    }
}

/// Style fidelity mode for generative Asset Variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum VariantFidelity {
    Strict,
    #[default]
    Balanced,
    Creative,
}

impl VariantFidelity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Balanced => "balanced",
            Self::Creative => "creative",
        }
    }
}

/// Stored reference image metadata attached to a Generative Agent.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", default)]
pub struct ReferenceImageEntry {
    pub id: String,
    pub filename: String,
    pub relative_path: String,
    pub mime_type: String,
    pub width: u32,
    pub height: u32,
    pub sha256: String,
    #[serde(default)]
    pub privacy_tier: ReferencePrivacyTier,
}

/// Default settings for Generative Agent `asset_variants` runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", default)]
pub struct VariantDefaults {
    pub count: u8,
    pub fidelity: VariantFidelity,
    pub preserve_palette: bool,
    pub aspect_ratio: String,
}

impl Default for VariantDefaults {
    fn default() -> Self {
        Self {
            count: 4,
            fidelity: VariantFidelity::Balanced,
            preserve_palette: true,
            aspect_ratio: "1:1 (1024x1024)".into(),
        }
    }
}

/// Session isolation lifecycle strategy for external agent runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionStrategy {
    #[default]
    NewPerRun,
    ReuseWorkspace,
}

impl SessionStrategy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NewPerRun => "new_per_run",
            Self::ReuseWorkspace => "reuse_workspace",
        }
    }
}

/// YAML frontmatter of an agent file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct AgentFrontmatter {
    /// Agent id; defaults to the file stem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Agent archetype (`native`, `external`, `generative`). Accepts `kind` or `type` alias.
    #[serde(
        default,
        alias = "type",
        alias = "kind",
        skip_serializing_if = "Option::is_none"
    )]
    pub archetype: Option<AgentArchetype>,
    /// Preferred provider id (e.g. `openai`, `gemini`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Routing tier (`triage`, `primary`, `planning`, `multimodal`, `imageGen`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// Explicit `provider/model` for chat/synthesis, overriding the tier default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Smart Routing triage `provider/model` used for cheap receipt/item filtering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triage_model: Option<String>,
    /// Sampling temperature for native chat/synthesis (`0.0` - `1.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    /// Model used to rewrite user requests into image prompts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_enhancer_model: Option<String>,
    /// Image generation model (`provider/model`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_model: Option<String>,
    /// Style suffix applied to every image prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_prompt: Option<String>,
    /// Style reference paths or URLs for generative agents.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_references: Vec<String>,
    /// Whether the agent is active in the registry (defaults to `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Brain docs to inject as context (relative to `brain/`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub brain: Vec<String>,
    /// Absent in legacy files. Explicit opt-in limits context to the selected documents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brain_enabled: Option<bool>,
    /// Optional agent category label (e.g. `Game Assets`, `Personal Finance`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Generative output type (`Image Generation` or `Asset Variants`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_type: Option<String>,
    /// Capability tags for discovery and routing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    /// Example prompts demonstrating when to route to this agent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routing_examples: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub routing_tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anti_routing_examples: Vec<String>,
    #[serde(default = "auto_route_default", skip_serializing_if = "is_true")]
    pub auto_route_enabled: bool,
    /// Preferred aspect ratio (e.g. `1:1 (1024x1024)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<String>,
    /// Preferred output format (`PNG`, `WEBP`, `Structured summary`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_format: Option<String>,
    /// Preferred currency for native financial/subscription agents (default `THB`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_currency: Option<String>,
    /// Whether to include source citations in responses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_source_references: Option<bool>,
    /// Whether to explicitly report uncertainty or missing data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_uncertainty: Option<bool>,
    /// Governed autonomy policy (`manual`, `adaptive`, `autonomous`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomy: Option<AutonomyLevel>,
    /// Per-run maximum tool call iterations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tool_calls: Option<u32>,
    /// Per-run maximum duration in minutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_duration_mins: Option<u32>,
    /// Per-run USD execution budget ceiling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_budget_usd: Option<f64>,
    /// Connected MCP server ids (e.g. `gmail`, `google-sheets`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp_servers: Vec<String>,
    /// Optional cron expression for proactive agent scheduling (e.g. `0 0 9 1 * *`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<String>,
    /// Per-tool permission overrides keyed by `server:tool` or `tool`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tool_permissions: BTreeMap<String, ToolPermission>,
    /// Background preference (`Transparent`, `Solid Dark`, `Scene`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Number of images generated per run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images_per_run: Option<u8>,
    /// Artifact destination subdirectory under `artifacts/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_destination: Option<String>,
    /// Reference image access policy (`allowed` or `ask`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_image_policy: Option<String>,
    /// Monthly generation budget cap note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation_budget_cap: Option<String>,
    /// Stored reference images for generative `asset_variants` / style-guided generation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_images: Vec<ReferenceImageEntry>,
    /// Default parameters for generative `asset_variants` runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_defaults: Option<VariantDefaults>,
    /// Policy gating transfer of `private` reference images to cloud models (`allow`, `ask`, `deny`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_transfer_policy: Option<ToolPermission>,
    /// External agent adapter (`codex`, `claude_code`, `antigravity`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter: Option<ExternalAdapterKind>,
    /// Execution runtime (`local`, `docker_sandbox`, or `remote`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_runtime: Option<ExecutionRuntime>,
    /// Target remote server id from `runtime.remoteServers` when `execution_runtime == remote`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_server_id: Option<String>,
    /// Per-agent container image override when `execution_runtime == docker_sandbox`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox_image: Option<String>,
    /// Per-agent container network mode override when `execution_runtime == docker_sandbox`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sandbox_network_mode: Option<SandboxNetworkMode>,
    /// Linked project id in the Projects library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// Scoped workspace root directory path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_path: Option<String>,
    /// Workspace access policy (`read_only`, `worktree`, `direct`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_access: Option<WorkspaceAccess>,
    /// Optional explicit executable path override for the external CLI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable_path: Option<String>,
    /// Execution timeout in minutes (default 30 for external agents).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_mins: Option<u32>,
    /// Maximum concurrent runs allowed (default 1 for external agents).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrent_runs: Option<u32>,
    /// Session strategy (`new_per_run` or `reuse_workspace`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_strategy: Option<SessionStrategy>,
}

const fn auto_route_default() -> bool {
    true
}

impl Default for AgentFrontmatter {
    fn default() -> Self {
        Self {
            name: None,
            display_name: None,
            description: String::new(),
            icon: None,
            archetype: None,
            provider: None,
            tier: None,
            model: None,
            triage_model: None,
            temperature: None,
            prompt_enhancer_model: None,
            image_model: None,
            style_prompt: None,
            style_references: vec![],
            enabled: None,
            brain: vec![],
            brain_enabled: None,
            category: None,
            output_type: None,
            capabilities: vec![],
            routing_examples: vec![],
            routing_tags: vec![],
            anti_routing_examples: vec![],
            auto_route_enabled: auto_route_default(),
            aspect_ratio: None,
            output_format: None,
            preferred_currency: None,
            include_source_references: None,
            report_uncertainty: None,
            autonomy: None,
            max_tool_calls: None,
            max_duration_mins: None,
            execution_budget_usd: None,
            mcp_servers: vec![],
            schedule: None,
            tool_permissions: BTreeMap::new(),
            background: None,
            images_per_run: None,
            output_destination: None,
            reference_image_policy: None,
            generation_budget_cap: None,
            reference_images: vec![],
            variant_defaults: None,
            reference_transfer_policy: None,
            adapter: None,
            execution_runtime: None,
            remote_server_id: None,
            sandbox_image: None,
            sandbox_network_mode: None,
            project_id: None,
            workspace_path: None,
            workspace_access: None,
            executable_path: None,
            timeout_mins: None,
            max_concurrent_runs: None,
            session_strategy: None,
        }
    }
}

fn is_true(value: &bool) -> bool {
    *value
}

/// A fully parsed agent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Agent {
    pub name: String,
    pub meta: AgentFrontmatter,
    pub system_prompt: String,
    pub source: PathBuf,
}

impl Agent {
    /// Effective archetype, inferring `Generative` when image fields are set.
    pub fn archetype(&self) -> AgentArchetype {
        if let Some(kind) = self.meta.archetype {
            return kind;
        }
        if self.meta.image_model.is_some() || self.meta.tier.as_deref() == Some("imageGen") {
            AgentArchetype::Generative
        } else if self.meta.adapter.is_some() {
            AgentArchetype::External
        } else {
            AgentArchetype::Native
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.meta.enabled.unwrap_or(true)
    }
}

pub const PIXEL_GEN_STYLE: &str = "pixel-gen-style";
pub const MY_SUBSCRIPTION: &str = "my-subscription";
