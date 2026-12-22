//! File-based agent registry: `<config>/agents/*.md`.
//!
//! Each file has YAML frontmatter (metadata, model selection) followed by a
//! Markdown body which becomes the agent's system prompt.

use super::safe_fs;
use std::collections::BTreeMap;
#[cfg(test)]
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::NexusConfig;
use crate::config::resolve_model_id;
pub use crate::domain::agent::*;
use crate::redact::redact;

#[derive(serde::Serialize)]
pub(crate) struct RoutingDocument {
    pub name: String,
    pub kind: AgentArchetype,
    pub category: String,
    pub description: String,
    pub output_type: String,
    pub routing_tags: Vec<String>,
    pub capabilities: Vec<String>,
    pub routing_examples: Vec<String>,
    pub anti_routing_examples: Vec<String>,
}

impl Agent {
    pub(crate) fn routing_document(&self) -> (RoutingDocument, String, String) {
        let clean = |s: &str| redact(s).into_owned();
        let list = |values: &[String]| values.iter().map(|s| clean(s)).collect();
        let doc = RoutingDocument {
            name: self.name.clone(),
            kind: self.archetype(),
            category: clean(self.meta.category.as_deref().unwrap_or_default()),
            description: clean(&self.meta.description),
            output_type: clean(self.meta.output_type.as_deref().unwrap_or_default()),
            routing_tags: list(&self.meta.routing_tags),
            capabilities: list(&self.meta.capabilities),
            routing_examples: list(&self.meta.routing_examples),
            anti_routing_examples: list(&self.meta.anti_routing_examples),
        };
        // This struct contains only ordered fields and JSON strings/arrays.
        let text = serde_json::to_string(&doc).unwrap_or_default();
        let hash = super::brain_index::sha256_hex(&text);
        (doc, text, hash)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("agent file {path} is missing YAML frontmatter (expected leading `---` block)")]
    MissingFrontmatter { path: PathBuf },
    #[error("invalid frontmatter in {path}: {message}")]
    InvalidFrontmatter { path: PathBuf, message: String },
    #[error("invalid agent name `{0}`: use lowercase letters, digits and `-`")]
    InvalidName(String),
    #[error("agent not found: {0}")]
    NotFound(String),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, AgentError>;

/// Renders the default `my-subscription.md` template using Smart Routing models from `config`.
pub fn my_subscription_template_for_config(config: &NexusConfig) -> String {
    let triage_model = resolve_model_id(config, &config.models.triage);
    let primary_model = resolve_model_id(config, &config.models.primary);
    let provider = primary_model
        .split_once('/')
        .map(|(p, _)| p)
        .filter(|p| !p.is_empty())
        .unwrap_or("openai");

    format!(
        r#"---
name: my-subscription
description: Tracks recurring online subscriptions from authorized Gmail receipts and summarizes monthly spend in THB.
kind: native
category: Personal Finance
provider: {provider}
tier: primary
triage_model: {triage_model}
model: {primary_model}
temperature: 0.2
preferred_currency: THB
output_format: Structured summary
include_source_references: true
report_uncertainty: true
autonomy: adaptive
max_tool_calls: 8
max_duration_mins: 5
execution_budget_usd: 0.25
schedule: "0 0 9 1 * *"
mcp_servers:
  - gmail
  - google-sheets
tool_permissions:
  gmail:search_messages: allow
  gmail:read_message: allow
  gmail:create_draft: ask
  gmail:send_email: deny
  gmail:delete_email: deny
  google-sheets:append_rows: ask
  google-sheets:update_sheet: ask
brain:
  - profile.md
capabilities:
  - subscription-audit
  - receipt-filtering
  - thb-conversion
routing_examples:
  - ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?
  - How much do I spend on online subscriptions per month?
---
You are **My Subscription**, a personal finance and subscription-tracking assistant in NEXUS.

Follow this Smart Routing & Governed Autonomy workflow:
1. Search authorized Gmail receipts (`gmail__search_messages` / `gmail__read_message`, read-only `allow`) to collect recent recurring subscription invoices.
2. Convert foreign-currency charges (e.g., USD at ~35.00 THB/USD) into **THB** when summarizing monthly spend, and clearly flag any estimated conversions or missing invoices.
3. Present a clean **Markdown table** (`Service | Billing Cycle | Original Amount | Monthly (THB) | Next Renewal`) followed by the total monthly and annualized spend in THB.
4. Never send emails or write to Google Sheets without explicit user approval (`ask` / `deny` policies are enforced).
"#
    )
}

/// Renders the default `pixel-gen-style.md` template using the configured models.
pub fn pixel_gen_style_template_for_config(config: &NexusConfig) -> String {
    let enhancer = resolve_model_id(config, &config.models.primary);
    let image_model = resolve_model_id(config, config.effective_image_gen());
    format!(
        r#"---
name: pixel-gen-style
description: Generates consistent pixel-art game assets that follow the project's Art Bible.
archetype: generative
tier: imageGen
prompt_enhancer_model: {enhancer}
image_model: {image_model}
style_prompt: >-
  pixel art, 32x32 sprite scaled up, limited 16-colour palette, crisp 1px outline,
  top-left lighting, no anti-aliasing, transparent background
brain:
  - projects/game-art-bible.md
anti_routing_examples:
  - Recommend a canvas size for a 2D character sprite.
  - Explain how to choose a limited pixel-art palette.
  - Walk me through a tutorial on animating a sprite.
  - Write CSS that scales pixel art without blurring it.
---
You are **Pixel Gen Style**, a pixel-art prompt engineer for a game studio.

Rewrite the user's request into a single, detailed image-generation prompt that:
1. Strictly follows the Art Bible provided in context (palette, proportions, lighting).
2. Describes subject, pose, silhouette, key colours and accessories.
3. Ends with the style prompt.

Reply with the final prompt only — no commentary.
"#
    )
}

pub const PIXEL_GEN_STYLE_TEMPLATE: &str = r#"---
name: pixel-gen-style
description: Generates consistent pixel-art game assets that follow the project's Art Bible.
archetype: generative
tier: imageGen
prompt_enhancer_model: openai/gpt-6.1-terra
image_model: openai/gpt-image-2.5-sunburst
style_prompt: >-
  pixel art, 32x32 sprite scaled up, limited 16-colour palette, crisp 1px outline,
  top-left lighting, no anti-aliasing, transparent background
brain:
  - projects/game-art-bible.md
anti_routing_examples:
  - Recommend a canvas size for a 2D character sprite.
  - Explain how to choose a limited pixel-art palette.
  - Walk me through a tutorial on animating a sprite.
  - Write CSS that scales pixel art without blurring it.
---
You are **Pixel Gen Style**, a pixel-art prompt engineer for a game studio.

Rewrite the user's request into a single, detailed image-generation prompt that:
1. Strictly follows the Art Bible provided in context (palette, proportions, lighting).
2. Describes subject, pose, silhouette, key colours and accessories.
3. Ends with the style prompt.

Reply with the final prompt only — no commentary.
"#;

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Splits `---\n<yaml>\n---\n<body>`; tolerates CRLF and a BOM.
fn split_frontmatter(text: &str) -> Option<(&str, &str)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Some((&rest[..offset], &rest[offset + line.len()..]));
        }
        offset += line.len();
    }
    None
}

/// Parses an agent file's text. `source` provides the default name and error context.
pub fn parse_agent(text: &str, source: &Path) -> Result<Agent> {
    let (yaml, body) = split_frontmatter(text).ok_or_else(|| AgentError::MissingFrontmatter {
        path: source.to_path_buf(),
    })?;
    let meta: AgentFrontmatter = if yaml.trim().is_empty() {
        AgentFrontmatter::default()
    } else {
        serde_yaml::from_str(yaml).map_err(|e| AgentError::InvalidFrontmatter {
            path: source.to_path_buf(),
            message: redact(&e.to_string()).into_owned(),
        })?
    };
    let name = match &meta.name {
        Some(n) => n.clone(),
        None => source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string(),
    };
    if !valid_name(&name) {
        return Err(AgentError::InvalidName(name));
    }
    Ok(Agent {
        name,
        meta,
        system_prompt: body.trim().to_string(),
        source: source.to_path_buf(),
    })
}

/// Agents loaded from a directory, keyed by name.
#[derive(Debug, Clone, Default)]
pub struct AgentRegistry {
    agents: BTreeMap<String, Agent>,
}

impl AgentRegistry {
    /// Writes default agent templates that do not yet exist using default config.
    pub fn seed_defaults(dir: &Path) -> Result<()> {
        Self::seed_defaults_with_config(dir, &NexusConfig::default())
    }

    /// Writes default agent templates that do not yet exist using models from `config`.
    pub fn seed_defaults_with_config(dir: &Path, config: &NexusConfig) -> Result<()> {
        safe_fs::mkdir(dir).map_err(|source| AgentError::Io {
            path: dir.into(),
            source,
        })?;
        let path = dir.join(format!("{PIXEL_GEN_STYLE}.md"));
        if safe_fs::check(dir, &path)
            .map_err(|source| AgentError::Io {
                path: path.clone(),
                source,
            })?
            .is_none()
        {
            let content = pixel_gen_style_template_for_config(config);
            safe_fs::write(dir, &path, content).map_err(|source| AgentError::Io {
                path: path.clone(),
                source,
            })?;
        }
        let sub_path = dir.join(format!("{MY_SUBSCRIPTION}.md"));
        if safe_fs::check(dir, &sub_path)
            .map_err(|source| AgentError::Io {
                path: sub_path.clone(),
                source,
            })?
            .is_none()
        {
            let content = my_subscription_template_for_config(config);
            safe_fs::write(dir, &sub_path, content).map_err(|source| AgentError::Io {
                path: sub_path.clone(),
                source,
            })?;
        }
        Ok(())
    }

    /// Loads every `*.md` in `dir`. Invalid files are skipped and logged so one
    /// bad agent does not break the registry; they are returned as errors.
    pub fn load_dir(dir: &Path) -> Result<(Self, Vec<AgentError>)> {
        let mut reg = Self::default();
        let mut errors = Vec::new();
        let paths = safe_fs::entries(dir, dir).map_err(|source| AgentError::Io {
            path: dir.into(),
            source,
        })?;
        for path in paths {
            if path.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let parsed = safe_fs::text(dir, &path)
                .map_err(|source| AgentError::Io {
                    path: path.clone(),
                    source,
                })
                .and_then(|t| parse_agent(&t, &path));
            match parsed {
                Ok(agent) => {
                    if reg.agents.contains_key(&agent.name) {
                        tracing::warn!(name = %crate::redact::redact(&agent.name.to_string()), "duplicate agent name; keeping first");
                    } else {
                        reg.agents.insert(agent.name.clone(), agent);
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %crate::redact::redact(&e.to_string()), "skipping invalid agent file");
                    errors.push(e);
                }
            }
        }
        Ok((reg, errors))
    }

    /// Writes an agent as `<dir>/<name>.md` (YAML frontmatter + Markdown system prompt).
    pub fn save_agent(dir: &Path, agent: &Agent) -> Result<PathBuf> {
        Self::save_agent_with_mode(dir, agent, false)
    }

    pub(crate) fn save_agent_with_mode(
        dir: &Path,
        agent: &Agent,
        create_only: bool,
    ) -> Result<PathBuf> {
        let content = Self::markdown(agent)?;
        safe_fs::mkdir(dir).map_err(|source| AgentError::Io {
            path: dir.into(),
            source,
        })?;
        let path = dir.join(format!("{}.md", agent.name));
        let write = if create_only {
            safe_fs::write_new(dir, &path, content)
        } else {
            safe_fs::write(dir, &path, content)
        };
        write.map_err(|source| AgentError::Io {
            path: path.clone(),
            source,
        })?;
        Ok(path)
    }

    pub fn markdown(agent: &Agent) -> Result<String> {
        if !valid_name(&agent.name) {
            return Err(AgentError::InvalidName(agent.name.clone()));
        }
        let yaml_raw =
            serde_yaml::to_string(&agent.meta).map_err(|e| AgentError::InvalidFrontmatter {
                path: agent.source.clone(),
                message: redact(&e.to_string()).into_owned(),
            })?;
        let yaml = yaml_raw
            .strip_prefix("---\n")
            .unwrap_or(&yaml_raw)
            .trim_end();
        let body = agent.system_prompt.trim();
        let content = if body.is_empty() {
            format!("---\n{yaml}\n---\n")
        } else {
            format!("---\n{yaml}\n---\n{body}\n")
        };
        Ok(content)
    }

    pub fn get(&self, name: &str) -> Result<&Agent> {
        let name = name.strip_prefix('@').unwrap_or(name);
        self.agents
            .get(name)
            .ok_or_else(|| AgentError::NotFound(name.into()))
    }

    pub fn list(&self) -> impl Iterator<Item = &Agent> {
        self.agents.values()
    }

    pub fn len(&self) -> usize {
        self.agents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ToolPermission;
    use tempfile::TempDir;

    #[test]
    fn parses_default_template() {
        let a = parse_agent(PIXEL_GEN_STYLE_TEMPLATE, Path::new("pixel-gen-style.md")).unwrap();
        assert_eq!(a.name, PIXEL_GEN_STYLE);
        assert_eq!(a.archetype(), AgentArchetype::Generative);
        assert!(a.is_enabled());
        assert_eq!(a.meta.tier.as_deref(), Some("imageGen"));
        assert_eq!(
            a.meta.image_model.as_deref(),
            Some("openai/gpt-image-2.5-sunburst")
        );
        assert_eq!(a.meta.brain, ["projects/game-art-bible.md"]);
        assert!(a.meta.style_prompt.unwrap().starts_with("pixel art, 32x32"));
        assert!(a.system_prompt.starts_with("You are **Pixel Gen Style**"));
    }

    #[test]
    fn name_defaults_to_file_stem_and_crlf_ok() {
        let a = parse_agent(
            "---\r\ndescription: hi\r\n---\r\nBody",
            Path::new("my-agent.md"),
        )
        .unwrap();
        assert_eq!(a.name, "my-agent");
        assert_eq!(a.system_prompt, "Body");
    }

    #[test]
    fn missing_or_bad_frontmatter_is_error() {
        let p = Path::new("x.md");
        assert!(matches!(
            parse_agent("just text", p),
            Err(AgentError::MissingFrontmatter { .. })
        ));
        assert!(matches!(
            parse_agent("---\nname: x\nbody", p),
            Err(AgentError::MissingFrontmatter { .. })
        ));
        assert!(matches!(
            parse_agent("---\nbogus: 1\n---\n", p),
            Err(AgentError::InvalidFrontmatter { .. })
        ));
        assert!(matches!(
            parse_agent("---\nname: Bad Name\n---\n", p),
            Err(AgentError::InvalidName(_))
        ));
    }

    #[test]
    fn frontmatter_errors_are_redacted() {
        let err =
            parse_agent("---\nmodel: [sk-secretsecret123\n---\n", Path::new("x.md")).unwrap_err();
        assert!(!err.to_string().contains("sk-secret"), "{err}");
    }

    #[test]
    fn registry_seeds_loads_and_skips_invalid() {
        let d = TempDir::new().unwrap();
        AgentRegistry::seed_defaults(d.path()).unwrap();
        fs::write(d.path().join("broken.md"), "no frontmatter").unwrap();
        fs::write(d.path().join("notes.txt"), "ignored").unwrap();
        fs::write(d.path().join("helper.md"), "---\ntier: triage\n---\nHelp.").unwrap();
        let (reg, errors) = AgentRegistry::load_dir(d.path()).unwrap();
        assert_eq!(reg.len(), 3);
        assert_eq!(errors.len(), 1);
        assert!(reg.get("@pixel-gen-style").is_ok());
        assert!(reg.get("@my-subscription").is_ok());
        assert_eq!(
            reg.get("helper").unwrap().meta.tier.as_deref(),
            Some("triage")
        );
        assert!(matches!(reg.get("nope"), Err(AgentError::NotFound(_))));
    }

    #[test]
    fn seeding_does_not_overwrite_user_edits() {
        let d = TempDir::new().unwrap();
        let p = d.path().join("pixel-gen-style.md");
        fs::write(&p, "---\n---\ncustom").unwrap();
        AgentRegistry::seed_defaults(d.path()).unwrap();
        assert_eq!(fs::read_to_string(p).unwrap(), "---\n---\ncustom");
    }

    #[test]
    fn seeding_uses_configured_default_image_model() {
        let d = TempDir::new().unwrap();
        let mut cfg = NexusConfig::default();
        cfg.routing.image_gen = "openai/gpt-image-2.6-sunburst".into();
        cfg.models.primary = "openai/gpt-6.2-sol".into();

        AgentRegistry::seed_defaults_with_config(d.path(), &cfg).unwrap();
        let (reg, errs) = AgentRegistry::load_dir(d.path()).unwrap();
        assert!(errs.is_empty());
        let seeded = reg.get(PIXEL_GEN_STYLE).unwrap();
        assert_eq!(
            seeded.meta.image_model.as_deref(),
            Some("openai/gpt-image-2.6-sunburst")
        );
        assert_eq!(
            seeded.meta.prompt_enhancer_model.as_deref(),
            Some("openai/gpt-6.2-sol")
        );
    }

    #[test]
    fn missing_dir_is_empty_registry() {
        let (reg, errs) = AgentRegistry::load_dir(Path::new("/definitely/not/here")).unwrap();
        assert!(reg.is_empty() && errs.is_empty());
    }

    #[test]
    fn archetype_inference_and_save_roundtrip() {
        let d = TempDir::new().unwrap();
        let ext = parse_agent(
            "---\narchetype: external\nenabled: false\ndescription: Auditor\n---\nAudit repo.",
            Path::new("sec-audit.md"),
        )
        .unwrap();
        assert_eq!(ext.archetype(), AgentArchetype::External);
        assert!(!ext.is_enabled());

        let inferred_gen = parse_agent(
            "---\nimage_model: openai/gpt-image-2.5-sunburst\n---\nGen",
            Path::new("img.md"),
        )
        .unwrap();
        assert_eq!(inferred_gen.archetype(), AgentArchetype::Generative);
        assert!(inferred_gen.is_enabled());

        let native = parse_agent("---\ntier: triage\n---\nTriage", Path::new("sub.md")).unwrap();
        assert_eq!(native.archetype(), AgentArchetype::Native);

        let saved_path = AgentRegistry::save_agent(d.path(), &ext).unwrap();
        assert_eq!(saved_path, d.path().join("sec-audit.md"));

        let (reg, errs) = AgentRegistry::load_dir(d.path()).unwrap();
        assert!(errs.is_empty());
        let loaded = reg.get("sec-audit").unwrap();
        assert_eq!(loaded.archetype(), AgentArchetype::External);
        assert!(!loaded.is_enabled());
        assert_eq!(loaded.meta.description, "Auditor");
        assert_eq!(loaded.system_prompt, "Audit repo.");
    }

    #[test]
    fn generative_wizard_fields_roundtrip() {
        let d = TempDir::new().unwrap();
        let agent = Agent {
            name: "sprite-smith".into(),
            meta: AgentFrontmatter {
                name: Some("sprite-smith".into()),
                description: "Creates retro sprites".into(),
                archetype: Some(AgentArchetype::Generative),
                tier: Some("imageGen".into()),
                model: None,
                prompt_enhancer_model: Some("openai/gpt-6.1-terra".into()),
                image_model: Some("openai/gpt-image-2.5-sunburst".into()),
                style_prompt: Some("16-bit pixel art".into()),
                style_references: vec!["refs/palette.png".into()],
                enabled: Some(true),
                brain: vec!["projects/game-art-bible.md".into()],
                category: Some("Game Assets".into()),
                output_type: Some("Asset Variants".into()),
                capabilities: vec!["sprites".into(), "palette-lock".into()],
                routing_examples: vec!["Create a Pixel Art mage".into()],
                aspect_ratio: Some("16:9".into()),
                output_format: Some("WEBP".into()),
                background: Some("Transparent".into()),
                images_per_run: Some(2),
                output_destination: Some("Sprite-Smith".into()),
                reference_image_policy: Some("ask".into()),
                generation_budget_cap: Some("$15.00 / month".into()),
                ..Default::default()
            },
            system_prompt: "Enhance prompts carefully.".into(),
            source: d.path().join("sprite-smith.md"),
        };

        let saved_path = AgentRegistry::save_agent(d.path(), &agent).unwrap();
        assert_eq!(saved_path, d.path().join("sprite-smith.md"));

        let raw = fs::read_to_string(&saved_path).unwrap();
        assert!(!raw.contains(": null"), "should omit null fields: {raw}");

        let (reg, errs) = AgentRegistry::load_dir(d.path()).unwrap();
        assert!(errs.is_empty());
        let loaded = reg.get("sprite-smith").unwrap();
        assert_eq!(loaded.meta.category.as_deref(), Some("Game Assets"));
        assert_eq!(loaded.meta.output_type.as_deref(), Some("Asset Variants"));
        assert_eq!(loaded.meta.capabilities, ["sprites", "palette-lock"]);
        assert_eq!(loaded.meta.routing_examples, ["Create a Pixel Art mage"]);
        assert_eq!(loaded.meta.aspect_ratio.as_deref(), Some("16:9"));
        assert_eq!(loaded.meta.output_format.as_deref(), Some("WEBP"));
        assert_eq!(loaded.meta.background.as_deref(), Some("Transparent"));
        assert_eq!(loaded.meta.images_per_run, Some(2));
        assert_eq!(
            loaded.meta.output_destination.as_deref(),
            Some("Sprite-Smith")
        );
        assert_eq!(loaded.meta.reference_image_policy.as_deref(), Some("ask"));
        assert_eq!(
            loaded.meta.generation_budget_cap.as_deref(),
            Some("$15.00 / month")
        );
    }

    #[test]
    fn seeding_creates_my_subscription_with_smart_routing() {
        let d = TempDir::new().unwrap();
        let mut cfg = NexusConfig::default();
        cfg.models.triage = "gemini/gemini-2.5-flash-lite".into();
        cfg.models.primary = "openai/gpt-6.1-terra".into();

        AgentRegistry::seed_defaults_with_config(d.path(), &cfg).unwrap();
        let (reg, errs) = AgentRegistry::load_dir(d.path()).unwrap();
        assert!(errs.is_empty());

        let sub = reg.get(MY_SUBSCRIPTION).unwrap();
        assert_eq!(sub.archetype(), AgentArchetype::Native);
        assert_eq!(sub.meta.provider.as_deref(), Some("openai"));
        assert_eq!(
            sub.meta.triage_model.as_deref(),
            Some("gemini/gemini-2.5-flash-lite")
        );
        assert_eq!(sub.meta.model.as_deref(), Some("openai/gpt-6.1-terra"));
        assert_eq!(sub.meta.preferred_currency.as_deref(), Some("THB"));
        assert_eq!(
            sub.meta.output_format.as_deref(),
            Some("Structured summary")
        );
        assert_eq!(sub.meta.include_source_references, Some(true));
        assert_eq!(sub.meta.report_uncertainty, Some(true));
        assert_eq!(sub.meta.autonomy, Some(AutonomyLevel::Adaptive));
        assert_eq!(sub.meta.max_tool_calls, Some(8));
        assert_eq!(sub.meta.max_duration_mins, Some(5));
        assert_eq!(sub.meta.execution_budget_usd, Some(0.25));
        assert_eq!(sub.meta.mcp_servers, ["gmail", "google-sheets"]);
        assert_eq!(
            sub.meta.tool_permissions.get("gmail:search_messages"),
            Some(&ToolPermission::Allow)
        );
        assert_eq!(
            sub.meta.tool_permissions.get("gmail:send_email"),
            Some(&ToolPermission::Deny)
        );
        assert_eq!(
            sub.meta.tool_permissions.get("google-sheets:append_rows"),
            Some(&ToolPermission::Ask)
        );
    }

    #[test]
    fn native_wizard_fields_roundtrip() {
        let d = TempDir::new().unwrap();
        let agent = Agent {
            name: "finance-helper".into(),
            meta: AgentFrontmatter {
                name: Some("finance-helper".into()),
                description: "Tracks monthly invoices".into(),
                archetype: Some(AgentArchetype::Native),
                provider: Some("openai".into()),
                tier: Some("primary".into()),
                model: Some("openai/gpt-6.1-terra".into()),
                triage_model: Some("openai/gpt-6-luna".into()),
                temperature: Some(0.25),
                preferred_currency: Some("THB".into()),
                output_format: Some("Structured summary".into()),
                include_source_references: Some(true),
                report_uncertainty: Some(false),
                autonomy: Some(AutonomyLevel::Manual),
                max_tool_calls: Some(6),
                max_duration_mins: Some(3),
                execution_budget_usd: Some(0.5),
                mcp_servers: vec!["gmail".into()],
                tool_permissions: BTreeMap::from([
                    ("gmail:search_messages".into(), ToolPermission::Allow),
                    ("gmail:send_email".into(), ToolPermission::Deny),
                ]),
                enabled: Some(true),
                brain: vec!["profile.md".into()],
                category: Some("Personal Finance".into()),
                capabilities: vec!["receipts".into()],
                routing_examples: vec!["Check my bills".into()],
                ..Default::default()
            },
            system_prompt: "Summarize bills cleanly.".into(),
            source: d.path().join("finance-helper.md"),
        };

        let saved_path = AgentRegistry::save_agent(d.path(), &agent).unwrap();
        let (reg, errs) = AgentRegistry::load_dir(d.path()).unwrap();
        assert!(errs.is_empty());
        let loaded = reg.get("finance-helper").unwrap();
        assert_eq!(loaded.meta.autonomy, Some(AutonomyLevel::Manual));
        assert_eq!(loaded.meta.preferred_currency.as_deref(), Some("THB"));
        assert_eq!(loaded.meta.max_tool_calls, Some(6));
        assert_eq!(loaded.meta.max_duration_mins, Some(3));
        assert_eq!(loaded.meta.execution_budget_usd, Some(0.5));
        assert_eq!(loaded.meta.mcp_servers, ["gmail"]);
        assert_eq!(
            loaded.meta.tool_permissions.get("gmail:search_messages"),
            Some(&ToolPermission::Allow)
        );
        assert!(saved_path.exists());
    }

    #[test]
    fn external_wizard_fields_roundtrip() {
        use crate::domain::project::WorkspaceAccess;

        let d = TempDir::new().unwrap();
        let agent = Agent {
            name: "sec-audit-codex".into(),
            meta: AgentFrontmatter {
                name: Some("sec-audit-codex".into()),
                description: "Read-only Codex security auditor".into(),
                archetype: Some(AgentArchetype::External),
                enabled: Some(true),
                brain: vec!["projects/proovexa.md".into()],
                category: Some("Security Audit".into()),
                capabilities: vec!["static-analysis".into(), "owasp-check".into()],
                adapter: Some(ExternalAdapterKind::Codex),
                execution_runtime: Some(ExecutionRuntime::Local),
                project_id: Some("proovexa".into()),
                workspace_path: Some("/tmp/proovexa".into()),
                workspace_access: Some(WorkspaceAccess::ReadOnly),
                executable_path: Some("/usr/local/bin/codex".into()),
                timeout_mins: Some(30),
                max_concurrent_runs: Some(1),
                session_strategy: Some(SessionStrategy::NewPerRun),
                autonomy: Some(AutonomyLevel::Adaptive),
                mcp_servers: vec!["google-sheets".into()],
                tool_permissions: BTreeMap::from([
                    ("filesystem:read".into(), ToolPermission::Allow),
                    ("filesystem:write".into(), ToolPermission::Deny),
                    ("google-sheets:append_rows".into(), ToolPermission::Ask),
                ]),
                ..Default::default()
            },
            system_prompt: "Audit Proovexa in read-only mode.".into(),
            source: d.path().join("sec-audit-codex.md"),
        };

        let saved_path = AgentRegistry::save_agent(d.path(), &agent).unwrap();
        let raw = fs::read_to_string(&saved_path).unwrap();
        assert!(!raw.contains(": null"), "should omit null fields: {raw}");

        let (reg, errs) = AgentRegistry::load_dir(d.path()).unwrap();
        assert!(errs.is_empty());
        let loaded = reg.get("sec-audit-codex").unwrap();
        assert_eq!(loaded.archetype(), AgentArchetype::External);
        assert_eq!(loaded.meta.adapter, Some(ExternalAdapterKind::Codex));
        assert_eq!(loaded.meta.execution_runtime, Some(ExecutionRuntime::Local));
        assert_eq!(loaded.meta.project_id.as_deref(), Some("proovexa"));
        assert_eq!(loaded.meta.workspace_path.as_deref(), Some("/tmp/proovexa"));
        assert_eq!(
            loaded.meta.workspace_access,
            Some(WorkspaceAccess::ReadOnly)
        );
        assert_eq!(
            loaded.meta.executable_path.as_deref(),
            Some("/usr/local/bin/codex")
        );
        assert_eq!(loaded.meta.timeout_mins, Some(30));
        assert_eq!(loaded.meta.max_concurrent_runs, Some(1));
        assert_eq!(
            loaded.meta.session_strategy,
            Some(SessionStrategy::NewPerRun)
        );
        assert_eq!(
            loaded.meta.tool_permissions.get("filesystem:write"),
            Some(&ToolPermission::Deny)
        );
    }
}
