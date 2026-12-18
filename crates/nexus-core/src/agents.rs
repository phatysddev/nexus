//! File-based agent registry: `<config>/agents/*.md`.
//!
//! Each file has YAML frontmatter (metadata, model selection) followed by a
//! Markdown body which becomes the agent's system prompt.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::redact::redact;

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

/// YAML frontmatter of an agent file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct AgentFrontmatter {
    /// Agent id; defaults to the file stem.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: String,
    /// Routing tier (`triage`, `primary`, `planning`, `multimodal`, `imageGen`).
    #[serde(default)]
    pub tier: Option<String>,
    /// Explicit `provider/model` for chat, overriding the tier default.
    #[serde(default)]
    pub model: Option<String>,
    /// Model used to rewrite user requests into image prompts.
    #[serde(default)]
    pub prompt_enhancer_model: Option<String>,
    /// Image generation model (`provider/model`).
    #[serde(default)]
    pub image_model: Option<String>,
    /// Style suffix applied to every image prompt.
    #[serde(default)]
    pub style_prompt: Option<String>,
    /// Brain docs to inject as context (relative to `brain/`).
    #[serde(default)]
    pub brain: Vec<String>,
}

/// A fully parsed agent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Agent {
    pub name: String,
    pub meta: AgentFrontmatter,
    pub system_prompt: String,
    pub source: PathBuf,
}

pub const PIXEL_GEN_STYLE: &str = "pixel-gen-style";

pub const PIXEL_GEN_STYLE_TEMPLATE: &str = r#"---
name: pixel-gen-style
description: Generates consistent pixel-art game assets that follow the project's Art Bible.
tier: imageGen
prompt_enhancer_model: openai/gpt-6.1-terra
image_model: openai/gpt-image-1
style_prompt: >-
  pixel art, 32x32 sprite scaled up, limited 16-colour palette, crisp 1px outline,
  top-left lighting, no anti-aliasing, transparent background
brain:
  - projects/game-art-bible.md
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
    /// Writes default agent templates that do not yet exist.
    pub fn seed_defaults(dir: &Path) -> Result<()> {
        fs::create_dir_all(dir).map_err(|source| AgentError::Io {
            path: dir.into(),
            source,
        })?;
        let path = dir.join(format!("{PIXEL_GEN_STYLE}.md"));
        if !path.exists() {
            fs::write(&path, PIXEL_GEN_STYLE_TEMPLATE).map_err(|source| AgentError::Io {
                path: path.clone(),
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
        if !dir.is_dir() {
            return Ok((reg, errors));
        }
        let entries = fs::read_dir(dir).map_err(|source| AgentError::Io {
            path: dir.into(),
            source,
        })?;
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md"))
            .collect();
        paths.sort();
        for path in paths {
            let parsed = fs::read_to_string(&path)
                .map_err(|source| AgentError::Io {
                    path: path.clone(),
                    source,
                })
                .and_then(|t| parse_agent(&t, &path));
            match parsed {
                Ok(agent) => {
                    if reg.agents.contains_key(&agent.name) {
                        tracing::warn!(name = %agent.name, "duplicate agent name; keeping first");
                    } else {
                        reg.agents.insert(agent.name.clone(), agent);
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "skipping invalid agent file");
                    errors.push(e);
                }
            }
        }
        Ok((reg, errors))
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
    use tempfile::TempDir;

    #[test]
    fn parses_default_template() {
        let a = parse_agent(PIXEL_GEN_STYLE_TEMPLATE, Path::new("pixel-gen-style.md")).unwrap();
        assert_eq!(a.name, PIXEL_GEN_STYLE);
        assert_eq!(a.meta.tier.as_deref(), Some("imageGen"));
        assert_eq!(a.meta.image_model.as_deref(), Some("openai/gpt-image-1"));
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
        assert_eq!(reg.len(), 2);
        assert_eq!(errors.len(), 1);
        assert!(reg.get("@pixel-gen-style").is_ok());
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
    fn missing_dir_is_empty_registry() {
        let (reg, errs) = AgentRegistry::load_dir(Path::new("/definitely/not/here")).unwrap();
        assert!(reg.is_empty() && errs.is_empty());
    }
}
