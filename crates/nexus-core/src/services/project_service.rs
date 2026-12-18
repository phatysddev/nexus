use std::collections::BTreeSet;
use std::path::Path;

use super::NexusRuntime;
use crate::domain::agent::ExternalAdapterKind;
use crate::domain::project::{Project, SaveProjectInput, WorkspaceAccess};
use crate::orchestrator::{
    AdapterConnectionTestResult, AdapterDetectionResult, AdapterOptions, SandboxValidationResult,
    adapter_for,
};
use crate::storage::agent_store::AgentRegistry;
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

        let (git_connected, git_branch) = detect_git_status(root);
        let default_access = input.default_access.unwrap_or(WorkspaceAccess::ReadOnly);
        let description = input.description.unwrap_or_default().trim().to_string();

        let mut brain_doc = input
            .brain_doc
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if input.create_brain_doc.unwrap_or(false) {
            let rel = brain_doc
                .clone()
                .unwrap_or_else(|| format!("projects/{id}.md"));
            let full_brain = self.brain.resolve(&rel)?;
            if !full_brain.exists() {
                let starter = format!(
                    "# {name}\n\n- Root: `{root_path}`\n- Default Access: `{}`\n\n## Context & Notes\n\n{}\n",
                    default_access.as_str(),
                    if description.is_empty() {
                        "Describe repository architecture, audit scope, and conventions here."
                    } else {
                        &description
                    }
                );
                self.brain.write(&rel, &starter)?;
            }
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
        let cfg = self.current_config();
        let entry = cfg.external_adapters.get(adapter.as_str());
        let executable_override = executable_path
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| entry.and_then(|c| c.executable_path.clone()));
        let extra_args = entry.map(|c| c.extra_args.clone()).unwrap_or_default();
        let use_synthetic = synthetic || entry.is_some_and(|c| c.synthetic);
        AdapterOptions {
            executable_override,
            extra_args,
            synthetic: use_synthetic,
        }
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
