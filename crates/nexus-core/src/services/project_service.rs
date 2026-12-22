use std::collections::BTreeSet;
use std::path::Path;

use super::NexusRuntime;
use crate::config::{
    DEFAULT_GRACEFUL_SHUTDOWN_SECS, ExternalAdapterConfig, update_external_adapter_config_in_file,
};
use crate::domain::agent::ExternalAdapterKind;
use crate::domain::project::{Project, SaveProjectInput, WorkspaceAccess};
use crate::orchestrator::{
    AdapterConnectionTestResult, AdapterDetectionResult, AdapterOptions, SandboxValidationResult,
    adapter_for,
};
use crate::redact::collapse_home_path;
use crate::storage::agent_store::AgentRegistry;
use crate::storage::brain_store::{Brain, BrainError};
use crate::storage::project_repo::detect_git_status;

fn slugify_project_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn valid_project_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn sync_project_brain_note(
    brain: &Brain,
    rel: &str,
    root_path: &str,
    name: &str,
    access: WorkspaceAccess,
    description: &str,
    create: bool,
) -> Result<(), BrainError> {
    let display_root = collapse_home_path(root_path);
    match brain.read(rel) {
        Ok(existing) => {
            // Older generated notes used this exact field. Preserve user notes
            // and other fields when shortening it on the next project save.
            let updated = existing
                .split_inclusive('\n')
                .map(|line| {
                    if line.starts_with("- Root: `") {
                        collapse_home_path(line)
                    } else {
                        line.to_owned()
                    }
                })
                .collect::<String>();
            if updated != existing {
                brain.write(rel, &updated)?;
            }
        }
        Err(BrainError::NotFound(_)) if create => {
            let notes = if description.is_empty() {
                "Describe repository architecture, audit scope, and conventions here."
            } else {
                description
            };
            let starter = format!(
                "# {name}\n\n- Root: `{display_root}`\n- Default Access: `{}`\n\n## Context & Notes\n\n{notes}\n",
                access.as_str(),
            );
            brain.write(rel, &collapse_home_path(&starter))?;
        }
        Err(BrainError::NotFound(_)) => {}
        Err(err) => return Err(err),
    }
    Ok(())
}

impl NexusRuntime {
    pub fn list_projects(&self) -> Result<Vec<Project>, crate::NexusError> {
        let mut projects = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.list_projects()?
        };

        if let Ok((reg, _)) = AgentRegistry::load_dir(&self.config.paths.agents_dir()) {
            for project in &mut projects {
                let mut linked: BTreeSet<String> = project.linked_agents.iter().cloned().collect();
                for agent in reg.list() {
                    if agent.meta.project_id.as_deref() == Some(&project.id) {
                        linked.insert(agent.name.clone());
                    }
                }
                project.linked_agents = linked.into_iter().collect();
            }
        }

        Ok(projects)
    }

    pub fn save_project(&self, input: SaveProjectInput) -> Result<Project, crate::NexusError> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err("project name is required".into());
        }
        let root_path = input.root_path.trim().to_string();
        if root_path.is_empty() {
            return Err("project root path is required".into());
        }
        let root = Path::new(&root_path);
        if !root.is_dir() {
            return Err(format!("project directory does not exist: {root_path}").into());
        }

        let id = match input.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(explicit) => explicit.to_string(),
            None => slugify_project_id(&name),
        };
        if !valid_project_id(&id) {
            return Err(format!(
                "invalid project id `{id}`: use lowercase letters, digits and `-`"
            )
            .into());
        }

        let root_path = root
            .canonicalize()?
            .to_str()
            .ok_or("Project path must be UTF-8")?
            .to_owned();
        let (git_connected, git_branch) = detect_git_status(root);
        let default_access = input.default_access.unwrap_or(WorkspaceAccess::ReadOnly);
        let description = input.description.unwrap_or_default().trim().to_string();

        let mut brain_doc = input
            .brain_doc
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if input.create_brain_doc.unwrap_or(false) || brain_doc.is_some() {
            let rel = brain_doc
                .clone()
                .unwrap_or_else(|| format!("projects/{id}.md"));
            sync_project_brain_note(
                &self.brain,
                &rel,
                &root_path,
                &name,
                default_access,
                &description,
                input.create_brain_doc.unwrap_or(false),
            )?;
            brain_doc = Some(rel);
        }

        let linked_agents = input
            .linked_agents
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let project = Project {
            id,
            name,
            root_path,
            git_connected,
            git_branch,
            default_access,
            description,
            brain_doc,
            linked_agents,
            created_at: 0,
            updated_at: 0,
        };

        let saved = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.upsert_project(&project)?
        };
        Ok(saved)
    }

    pub fn delete_project(&self, id: String) -> Result<(), crate::NexusError> {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return Err("project id is required".into());
        }
        let deleted = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.delete_project(trimmed)?
        };
        if !deleted {
            return Err(format!("project not found: {trimmed}").into());
        }
        Ok(())
    }

    fn adapter_options(
        &self,
        adapter: ExternalAdapterKind,
        executable_path: Option<String>,
        synthetic: bool,
    ) -> AdapterOptions {
        let cfg = self.reload().config;
        let entry = cfg.adapter_config(adapter.as_str());
        let executable_override = executable_path
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| entry.and_then(|c| c.executable_path.clone()));
        let extra_args = entry.map(|c| c.extra_args.clone()).unwrap_or_default();
        let args_template = entry.map(|c| c.args_template.clone()).unwrap_or_default();
        let graceful_shutdown_secs = entry
            .map(|c| c.graceful_shutdown_secs)
            .unwrap_or(DEFAULT_GRACEFUL_SHUTDOWN_SECS);
        let env_allowlist = entry.map(|c| c.env_allowlist.clone()).unwrap_or_default();
        let use_synthetic = synthetic || entry.is_some_and(|c| c.synthetic);
        AdapterOptions {
            executable_override,
            extra_args,
            args_template,
            graceful_shutdown_secs,
            max_log_bytes: cfg.runtime.max_log_bytes_per_run,
            env_allowlist,
            run_id: None,
            run_log_path: None,
            timeout_secs_override: None,
            synthetic: use_synthetic,
        }
    }

    pub async fn run_adapter_preflight(
        &self,
        adapter: Option<ExternalAdapterKind>,
        executable_path: Option<String>,
        synthetic: bool,
    ) -> Result<Vec<AdapterDetectionResult>, crate::NexusError> {
        let kinds = match adapter {
            Some(kind) => vec![kind],
            None => vec![
                ExternalAdapterKind::Codex,
                ExternalAdapterKind::ClaudeCode,
                ExternalAdapterKind::Antigravity,
            ],
        };
        let mut results = Vec::with_capacity(kinds.len());
        for kind in kinds {
            let override_path = if adapter.is_some() {
                executable_path.clone()
            } else {
                None
            };
            let opts = self.adapter_options(kind, override_path, synthetic);
            let runner = adapter_for(kind);
            results.push(runner.detect_installation(&opts).await?);
        }
        Ok(results)
    }

    pub fn update_external_adapter_config(
        &self,
        adapter: ExternalAdapterKind,
        executable_path: Option<String>,
        extra_args: Vec<String>,
        graceful_shutdown_secs: Option<u64>,
    ) -> Result<ExternalAdapterConfig, crate::NexusError> {
        let current = self.reload().config;
        let mut next = current
            .adapter_config(adapter.as_str())
            .cloned()
            .unwrap_or_default();
        next.executable_path = executable_path
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        next.extra_args = extra_args
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if let Some(secs) = graceful_shutdown_secs {
            next.graceful_shutdown_secs = secs.clamp(1, 60);
        }

        let updated = update_external_adapter_config_in_file(
            &self.config.paths.config_file(),
            adapter.as_str(),
            &next,
        )?;
        let _ = self.refresh();
        self.push_runtime_log(
            "INFO",
            "nexus_core::orchestrator",
            &format!("Updated adapter profile for {}", adapter.as_str()),
        );
        Ok(updated
            .adapter_config(adapter.as_str())
            .cloned()
            .unwrap_or(next))
    }

    pub async fn detect_external_adapter(
        &self,
        adapter: ExternalAdapterKind,
        executable_path: Option<String>,
        synthetic: bool,
    ) -> Result<AdapterDetectionResult, crate::NexusError> {
        let opts = self.adapter_options(adapter, executable_path, synthetic);
        let runner = adapter_for(adapter);
        runner.detect_installation(&opts).await.map_err(Into::into)
    }

    pub async fn test_external_adapter(
        &self,
        adapter: ExternalAdapterKind,
        executable_path: Option<String>,
        synthetic: bool,
    ) -> Result<AdapterConnectionTestResult, crate::NexusError> {
        let opts = self.adapter_options(adapter, executable_path, synthetic);
        let runner = adapter_for(adapter);
        runner.test_connection(&opts).await.map_err(Into::into)
    }

    pub(super) fn registered_workspace(&self, id: &str) -> Result<String, crate::NexusError> {
        let db = self.db.lock().unwrap_or_else(|error| error.into_inner());
        db.list_projects()?
            .into_iter()
            .find(|project| project.id == id)
            .map(|project| project.root_path)
            .ok_or_else(|| "Choose a registered project workspace.".into())
    }

    pub async fn test_studio_external(
        &self,
        project_id: &str,
        input: super::SaveAgentInput,
    ) -> Result<SandboxValidationResult, crate::NexusError> {
        let workspace = self.registered_workspace(project_id)?;
        let adapter = input.adapter.unwrap_or(ExternalAdapterKind::Codex);
        let options = self.adapter_options(adapter, input.executable_path, false);
        if options.synthetic {
            return Err("Disable adapter fixture mode to run a live isolation preflight.".into());
        }
        let access = input.workspace_access.unwrap_or(WorkspaceAccess::ReadOnly);
        adapter_for(adapter)
            .run_sandbox_validation(Some(&workspace), access, &options)
            .await
            .map_err(Into::into)
    }

    pub async fn validate_external_sandbox(
        &self,
        adapter: ExternalAdapterKind,
        workspace_path: Option<String>,
        workspace_access: Option<WorkspaceAccess>,
        executable_path: Option<String>,
        synthetic: bool,
    ) -> Result<SandboxValidationResult, crate::NexusError> {
        let opts = self.adapter_options(adapter, executable_path, synthetic);
        let runner = adapter_for(adapter);
        let access = workspace_access.unwrap_or(WorkspaceAccess::ReadOnly);
        runner
            .run_sandbox_validation(workspace_path.as_deref(), access, &opts)
            .await
            .map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_note_shortens_new_and_legacy_root_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let brain = Brain::new(tmp.path());
        for root in [
            "/Users/fixture-account/workspace/repo",
            "/home/fixture-account/workspace/repo",
            r"C:\Users\fixture-account\workspace\repo",
        ] {
            let rel = "projects/example.md";
            sync_project_brain_note(
                &brain,
                rel,
                root,
                "Example",
                WorkspaceAccess::ReadOnly,
                "",
                true,
            )
            .unwrap();
            let generated = brain.read(rel).unwrap();
            assert!(
                generated.contains("- Root: `~/workspace/repo`"),
                "{generated}"
            );
            assert!(!generated.contains("fixture-account"));

            let legacy =
                format!("# Example\n\n- Root: `{root}`\n\n## Context\nKeep these notes.\n");
            brain.write(rel, &legacy).unwrap();
            sync_project_brain_note(
                &brain,
                rel,
                root,
                "Example",
                WorkspaceAccess::ReadOnly,
                "",
                false,
            )
            .unwrap();
            assert_eq!(
                brain.read(rel).unwrap(),
                legacy.replace(root, "~/workspace/repo")
            );
            brain.delete(rel).unwrap();
        }
    }
}
