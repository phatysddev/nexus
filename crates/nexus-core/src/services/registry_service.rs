use super::NexusRuntime;
use crate::config::{NexusConfig, ToolPermission};
use crate::domain::agent::{
    ExecutionRuntime, ExternalAdapterKind, ReferenceImageEntry, SandboxNetworkMode,
    SessionStrategy, VariantDefaults,
};
use crate::domain::project::WorkspaceAccess;
use crate::providers::router::resolve_model_id;
use crate::storage::agent_store::{
    Agent, AgentArchetype, AgentFrontmatter, AgentRegistry, AutonomyLevel,
};
use crate::storage::brain_store::{Brain, BrainDoc, BrainScope};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::UNIX_EPOCH;

fn parse_scope(scope: &str) -> Result<BrainScope, crate::NexusError> {
    match scope.trim().to_ascii_lowercase().as_str() {
        "personal" => Ok(BrainScope::Personal),
        "agents" => Ok(BrainScope::Agents),
        "projects" => Ok(BrainScope::Projects),
        other => Err(format!("unknown brain scope `{other}`").into()),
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

fn parse_archetype(raw: &str) -> Result<AgentArchetype, crate::NexusError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "native" => Ok(AgentArchetype::Native),
        "external" => Ok(AgentArchetype::External),
        "generative" => Ok(AgentArchetype::Generative),
        other => Err(format!("unknown agent archetype `{other}`").into()),
    }
}

fn build_memory_entry(brain: &Brain, doc: BrainDoc) -> Result<MemoryEntry, crate::NexusError> {
    let content = brain.read(&doc.path)?;
    let full_path = brain.resolve(&doc.path)?;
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
    pub display_name: Option<String>,
    pub schedule: Option<String>,
    pub description: String,
    pub icon: Option<String>,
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
    pub brain_enabled: Option<bool>,
    pub system_prompt: String,
    pub source_path: String,
    pub category: Option<String>,
    pub output_type: Option<String>,
    pub capabilities: Vec<String>,
    pub routing_examples: Vec<String>,
    pub routing_tags: Vec<String>,
    pub anti_routing_examples: Vec<String>,
    pub auto_route_enabled: bool,
    pub routing_vector_ready: bool,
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
    pub reference_images: Vec<ReferenceImageEntry>,
    pub variant_defaults: Option<VariantDefaults>,
    pub reference_transfer_policy: Option<ToolPermission>,
    pub adapter: Option<ExternalAdapterKind>,
    pub execution_runtime: Option<ExecutionRuntime>,
    pub remote_server_id: Option<String>,
    pub sandbox_image: Option<String>,
    pub sandbox_network_mode: Option<SandboxNetworkMode>,
    pub project_id: Option<String>,
    pub workspace_path: Option<String>,
    pub workspace_access: Option<WorkspaceAccess>,
    pub executable_path: Option<String>,
    pub timeout_mins: Option<u32>,
    pub max_concurrent_runs: Option<u32>,
    pub session_strategy: Option<SessionStrategy>,
}

impl AgentSummary {
    pub(super) fn from_agent(a: &Agent, config: &NexusConfig) -> Self {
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
                (a.archetype() == AgentArchetype::Generative)
                    .then(|| config.effective_image_gen())
                    .flatten()
                    .map(|id| resolve_model_id(config, id).to_string())
            });

        Self {
            name: a.name.clone(),
            display_name: a.meta.display_name.clone(),
            schedule: a.meta.schedule.clone(),
            description: a.meta.description.clone(),
            icon: a.meta.icon.clone(),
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
            brain_enabled: a.meta.brain_enabled,
            system_prompt: a.system_prompt.clone(),
            source_path: a.source.display().to_string(),
            category: a.meta.category.clone(),
            output_type: a.meta.output_type.clone(),
            capabilities: a.meta.capabilities.clone(),
            routing_examples: a.meta.routing_examples.clone(),
            routing_tags: a.meta.routing_tags.clone(),
            anti_routing_examples: a.meta.anti_routing_examples.clone(),
            auto_route_enabled: a.meta.auto_route_enabled,
            routing_vector_ready: false,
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
            reference_images: a.meta.reference_images.clone(),
            variant_defaults: a.meta.variant_defaults.clone(),
            reference_transfer_policy: a.meta.reference_transfer_policy,
            adapter: a.meta.adapter,
            execution_runtime: a.meta.execution_runtime,
            remote_server_id: a.meta.remote_server_id.clone(),
            sandbox_image: a.meta.sandbox_image.clone(),
            sandbox_network_mode: a.meta.sandbox_network_mode,
            project_id: a.meta.project_id.clone(),
            workspace_path: a.meta.workspace_path.clone(),
            workspace_access: a.meta.workspace_access,
            executable_path: a.meta.executable_path.clone(),
            timeout_mins: a.meta.timeout_mins,
            max_concurrent_runs: a.meta.max_concurrent_runs,
            session_strategy: a.meta.session_strategy,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAgentInput {
    pub name: String,
    pub display_name: Option<String>,
    pub schedule: Option<String>,
    #[serde(default)]
    pub studio: bool,
    #[serde(default)]
    pub create_only: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: Option<String>,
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
    pub brain_enabled: Option<bool>,
    #[serde(default)]
    pub system_prompt: String,
    pub category: Option<String>,
    pub output_type: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    pub routing_examples: Option<Vec<String>>,
    pub routing_tags: Option<Vec<String>>,
    pub anti_routing_examples: Option<Vec<String>>,
    pub auto_route_enabled: Option<bool>,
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
    #[serde(default)]
    pub reference_images: Vec<ReferenceImageEntry>,
    pub variant_defaults: Option<VariantDefaults>,
    pub reference_transfer_policy: Option<ToolPermission>,
    pub adapter: Option<ExternalAdapterKind>,
    pub execution_runtime: Option<ExecutionRuntime>,
    pub remote_server_id: Option<String>,
    pub sandbox_image: Option<String>,
    pub sandbox_network_mode: Option<SandboxNetworkMode>,
    pub project_id: Option<String>,
    pub workspace_path: Option<String>,
    pub workspace_access: Option<WorkspaceAccess>,
    pub executable_path: Option<String>,
    pub timeout_mins: Option<u32>,
    pub max_concurrent_runs: Option<u32>,
    pub session_strategy: Option<SessionStrategy>,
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

impl NexusRuntime {
    pub fn list_agents(&self) -> Result<Vec<AgentSummary>, crate::NexusError> {
        let (reg, errors) = AgentRegistry::load_dir(&self.config.paths.agents_dir())?;
        for err in errors {
            tracing::warn!(error = %crate::redact::redact(&err.to_string()), "skipped invalid agent file");
        }
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        reg.list()
            .map(|a| {
                let mut summary = AgentSummary::from_agent(a, &self.config.config);
                summary.routing_vector_ready = crate::storage::agent_index::vector_ready(&db, a)?;
                Ok(summary)
            })
            .collect()
    }

    pub(super) fn build_agent(
        &self,
        mut input: SaveAgentInput,
    ) -> Result<Agent, crate::NexusError> {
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

        let is_external = archetype == Some(AgentArchetype::External) || input.adapter.is_some();
        let name = input.name.trim().to_string();
        let (registry, _) = AgentRegistry::load_dir(&self.paths().agents_dir())?;
        let previous = registry.get(&name).ok().map(|a| &a.meta);
        if input.create_only && previous.is_some() {
            return Err("An agent already uses this ID. Choose a different name or ID.".into());
        }
        if input.studio {
            input.workspace_path = match input.project_id.as_deref() {
                Some(id) if is_external => Some(self.registered_workspace(id)?),
                _ => None,
            };
        }
        let schedule = if input.studio {
            let schedule = clean_opt(input.schedule);
            if let Some(expr) = &schedule {
                tokio_cron_scheduler::Job::new(
                    crate::scheduler::normalize_cron(expr).as_str(),
                    |_, _| {},
                )
                .map_err(|_| "Enter a valid 5- or 6-field cron expression.")?;
            }
            schedule
        } else {
            previous.and_then(|meta| meta.schedule.clone())
        };
        Ok(Agent {
            name: name.clone(),
            meta: AgentFrontmatter {
                name: Some(name),
                display_name: clean_opt(input.display_name)
                    .or_else(|| previous.and_then(|meta| meta.display_name.clone())),
                description: input.description.trim().to_string(),
                icon: clean_opt(input.icon).or_else(|| previous.and_then(|meta| meta.icon.clone())),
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
                brain_enabled: input
                    .brain_enabled
                    .or_else(|| previous.and_then(|meta| meta.brain_enabled)),
                category: clean_opt(input.category),
                output_type: clean_opt(input.output_type),
                capabilities: clean_vec(input.capabilities),
                routing_examples: input
                    .routing_examples
                    .map(clean_vec)
                    .or_else(|| previous.map(|meta| meta.routing_examples.clone()))
                    .unwrap_or_default(),
                routing_tags: input
                    .routing_tags
                    .map(clean_vec)
                    .or_else(|| previous.map(|meta| meta.routing_tags.clone()))
                    .unwrap_or_default(),
                anti_routing_examples: input
                    .anti_routing_examples
                    .map(clean_vec)
                    .or_else(|| previous.map(|meta| meta.anti_routing_examples.clone()))
                    .unwrap_or_default(),
                auto_route_enabled: input
                    .auto_route_enabled
                    .or_else(|| previous.map(|meta| meta.auto_route_enabled))
                    .unwrap_or(true),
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
                schedule,
                tool_permissions: {
                    let mut permissions = input.tool_permissions;
                    if input.workspace_access == Some(WorkspaceAccess::Worktree) {
                        permissions.insert("filesystem:delete".into(), ToolPermission::Deny);
                        let git_push = permissions
                            .entry("git:push".into())
                            .or_insert(ToolPermission::Ask);
                        if *git_push == ToolPermission::Allow {
                            *git_push = ToolPermission::Ask;
                        }
                    }
                    permissions
                },
                background: clean_opt(input.background),
                images_per_run: input.images_per_run,
                output_destination: clean_opt(input.output_destination),
                reference_image_policy: clean_opt(input.reference_image_policy),
                generation_budget_cap: clean_opt(input.generation_budget_cap),
                reference_images: input.reference_images,
                variant_defaults: input.variant_defaults,
                reference_transfer_policy: input.reference_transfer_policy,
                adapter: input.adapter,
                execution_runtime: input
                    .execution_runtime
                    .or_else(|| is_external.then_some(ExecutionRuntime::Local)),
                remote_server_id: clean_opt(input.remote_server_id),
                sandbox_image: clean_opt(input.sandbox_image),
                sandbox_network_mode: input.sandbox_network_mode,
                project_id: clean_opt(input.project_id),
                workspace_path: clean_opt(input.workspace_path),
                workspace_access: input
                    .workspace_access
                    .or_else(|| is_external.then_some(WorkspaceAccess::ReadOnly)),
                executable_path: clean_opt(input.executable_path),
                timeout_mins: input.timeout_mins.or_else(|| is_external.then_some(30)),
                max_concurrent_runs: input
                    .max_concurrent_runs
                    .or_else(|| is_external.then_some(1)),
                session_strategy: input
                    .session_strategy
                    .or_else(|| is_external.then_some(SessionStrategy::NewPerRun)),
            },
            system_prompt: input.system_prompt.trim().to_string(),
            source: self
                .config
                .paths
                .agents_dir()
                .join(format!("{}.md", input.name.trim())),
        })
    }

    pub fn preview_agent_markdown(
        &self,
        input: SaveAgentInput,
    ) -> Result<String, crate::NexusError> {
        Ok(AgentRegistry::markdown(&self.build_agent(input)?)?)
    }

    pub fn save_agent(&self, input: SaveAgentInput) -> Result<AgentSummary, crate::NexusError> {
        let create_only = input.create_only;
        let agent = self.build_agent(input)?;
        let saved_path = AgentRegistry::save_agent_with_mode(
            &self.config.paths.agents_dir(),
            &agent,
            create_only,
        )?;
        self.reconcile_agent_catalog()?;
        let raw = crate::storage::safe_fs::text(&self.config.paths.agents_dir(), &saved_path)?;
        let reloaded = crate::agents::parse_agent(&raw, &saved_path)?;
        let mut summary = AgentSummary::from_agent(&reloaded, &self.config.config);
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        summary.routing_vector_ready = crate::storage::agent_index::vector_ready(&db, &reloaded)?;
        Ok(summary)
    }

    pub fn delete_agent(&self, name: &str) -> Result<(), crate::NexusError> {
        let dir = self.paths().agents_dir();
        let (registry, _) = AgentRegistry::load_dir(&dir)?;
        let agent = registry.get(name)?;
        crate::storage::safe_fs::remove(&dir, &agent.source)?;
        self.reconcile_agent_catalog()?;
        Ok(())
    }

    pub fn list_memories(
        &self,
        scope: Option<String>,
    ) -> Result<Vec<MemoryEntry>, crate::NexusError> {
        let docs = match scope.as_deref() {
            Some(raw) if !raw.trim().is_empty() && raw.trim() != "all" => {
                self.brain.list_by_scope(parse_scope(raw)?)?
            }
            _ => self.brain.list()?,
        };

        let mut out = Vec::with_capacity(docs.len());
        for doc in docs {
            out.push(build_memory_entry(&self.brain, doc)?);
        }
        Ok(out)
    }

    pub fn save_memory(&self, input: SaveMemoryInput) -> Result<MemoryEntry, crate::NexusError> {
        let rel_path = if let Some(path) = input.path.as_deref().filter(|p| !p.trim().is_empty()) {
            let trimmed = path.trim().to_string();
            self.brain.write(&trimmed, &input.content)?;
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
            self.brain.write_scoped(scope, &file_name, &input.content)?
        };

        let docs = self.brain.list()?;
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
        build_memory_entry(&self.brain, doc)
    }

    pub fn delete_memory(&self, path: String) -> Result<(), crate::NexusError> {
        self.brain.delete(path.trim()).map_err(Into::into)
    }
}
