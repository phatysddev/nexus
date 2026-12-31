use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Deserialize;

use crate::config::NexusConfig;
use crate::domain::agent::{Agent, AgentArchetype, ExternalAdapterKind};
use crate::domain::project::{Project, WorkspaceAccess};
use crate::domain::prompt_boundary::wrap_untrusted_context;
use crate::domain::task::{ExecutionPlan, PlannedSubTask};
use crate::providers::router::{ChatMessage, ChatRequest, Router, Tier};
use crate::storage::brain_index::{
    brain_root_has_markdown, has_brain_index_entries, search_brain_with_contents, sync_brain_index,
};
use crate::storage::brain_store::Brain;
use crate::storage::sqlite::Database;

use super::isolation::OrchestratorError;

pub(crate) fn requests_code_change(goal: &str) -> bool {
    goal.split_whitespace()
        .map(|v| v.trim_start_matches('/').to_ascii_lowercase())
        .find(|v| !matches!(v.as_str(), "please" | "can" | "could" | "you"))
        .is_some_and(|v| {
            matches!(
                v.as_str(),
                "fix"
                    | "implement"
                    | "modify"
                    | "update"
                    | "refactor"
                    | "edit"
                    | "write"
                    | "patch"
                    | "add"
            )
        })
}

/// One writer, scoped to the selected project. The audit planner cannot grant write access.
pub(crate) fn select_writer<'a>(
    plan: &mut ExecutionPlan,
    projects: &'a [Project],
    agents: &[Agent],
) -> Result<&'a Project, crate::NexusError> {
    let project = projects
        .iter()
        .find(|p| {
            Some(&p.id) == plan.project_id.as_ref() && p.default_access == WorkspaceAccess::Worktree
        })
        .ok_or("Select a project with Isolated Worktree access")?;
    let repo = std::path::Path::new(&project.root_path).canonicalize()?;
    let mut writer = plan
        .sub_tasks
        .iter()
        .find(|s| {
            s.adapter != crate::domain::agent::ExternalAdapterKind::Antigravity
                && agents.iter().any(|a| {
                    a.name == s.agent_id
                        && a.meta.workspace_access == Some(WorkspaceAccess::Worktree)
                        && a.meta.tool_permissions.get("filesystem:write")
                            != Some(&crate::config::ToolPermission::Deny)
                        && a.meta
                            .project_id
                            .as_ref()
                            .is_none_or(|id| id == &project.id)
                        && a.meta
                            .workspace_path
                            .as_deref()
                            .filter(|v| !v.is_empty())
                            .is_none_or(|v| {
                                std::path::Path::new(v)
                                    .canonicalize()
                                    .is_ok_and(|path| path == repo)
                            })
                })
        })
        .cloned()
        .ok_or("Enable Isolated Worktree for a Codex or Claude Code agent in this project")?;
    writer.focus_area = "Local code changes".into();
    writer.prompt = writer
        .prompt
        .lines()
        .filter(|l| !l.starts_with("Focus Area:"))
        .collect::<Vec<_>>()
        .join("\n");
    plan.workspace_access = WorkspaceAccess::Worktree;
    writer.workspace_access = WorkspaceAccess::Worktree;
    plan.sub_tasks = vec![writer];
    plan.title = format!("Code changes · {}", project.name);
    plan.export_to_sheets = false;

    Ok(project)
}

const DEFAULT_FOCUS_AREAS: &[&str] = &[
    "Authentication, Authorization & Session Security",
    "Injection, Secrets Exposure & Input Validation",
    "Dependencies, API Boundaries & Configuration Hardening",
];

pub fn goal_requests_sheets_export(goal_prompt: &str) -> bool {
    let lower = goal_prompt.to_ascii_lowercase();
    lower.contains("google sheets")
        || lower.contains("sheets")
        || lower.contains("spreadsheet")
        || goal_prompt.contains("ส่งออก")
}

fn pick_target_project<'a>(
    projects: &'a [Project],
    project_id: Option<&str>,
    goal_prompt: &str,
) -> Option<&'a Project> {
    if let Some(pid) = project_id.map(str::trim).filter(|s| !s.is_empty())
        && let Some(found) = projects.iter().find(|p| p.id == pid)
    {
        return Some(found);
    }
    let lower = goal_prompt.to_ascii_lowercase();
    projects.iter().find(|p| {
        lower.contains(&p.name.to_ascii_lowercase()) || lower.contains(&p.id.to_ascii_lowercase())
    })
}

fn select_external_agents<'a>(agents: &'a [Agent], project_id: Option<&str>) -> Vec<&'a Agent> {
    let external: Vec<&Agent> = agents
        .iter()
        .filter(|a| a.is_enabled() && a.archetype() == AgentArchetype::External)
        .collect();
    if external.is_empty() {
        return Vec::new();
    }
    if let Some(pid) = project_id {
        let project_scoped: Vec<&Agent> = external
            .iter()
            .copied()
            .filter(|a| a.meta.project_id.as_deref() == Some(pid))
            .collect();
        if !project_scoped.is_empty() {
            return project_scoped;
        }
    }
    external
}

#[derive(Deserialize)]
struct LlmPlanPayload {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    sub_tasks: Vec<LlmSubTaskItem>,
}

#[derive(Deserialize)]
struct LlmSubTaskItem {
    adapter: Option<String>,
    focus_area: String,
}

fn parse_llm_plan(raw: &str) -> Option<LlmPlanPayload> {
    let trimmed = raw.trim();
    let json_slice = if let Some(start) = trimmed.find('{')
        && let Some(end) = trimmed.rfind('}')
        && end >= start
    {
        &trimmed[start..=end]
    } else {
        trimmed
    };
    serde_json::from_str::<LlmPlanPayload>(json_slice).ok()
}

pub struct PlanContext<'a> {
    pub goal_prompt: &'a str,
    pub project_id: Option<&'a str>,
    pub projects: &'a [Project],
    pub agents: &'a [Agent],
    pub brain: &'a Brain,
    pub db: Option<&'a Arc<Mutex<Database>>>,
    pub config: Option<&'a NexusConfig>,
    pub router: Option<&'a Router>,
    pub fallback_workspace: &'a Path,
    pub planning_model: &'a str,
    pub synthetic: bool,
}

/// Builds a strict Read-only execution plan splitting sub-tasks across available
/// External Agents (`codex`, `claude_code`, `antigravity`).
pub async fn build_execution_plan(
    ctx: PlanContext<'_>,
) -> Result<ExecutionPlan, OrchestratorError> {
    let goal = ctx.goal_prompt.trim();
    if goal.is_empty() {
        return Err(OrchestratorError::AdapterExecution(
            "goal prompt cannot be empty".into(),
        ));
    }

    let matched_project = pick_target_project(ctx.projects, ctx.project_id, goal);
    let project_id = matched_project.map(|p| p.id.clone());
    let project_name = matched_project
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "Workspace Audit".to_string());
    let workspace_path = matched_project
        .map(|p| p.root_path.clone())
        .filter(|p| Path::new(p).is_dir())
        .unwrap_or_else(|| ctx.fallback_workspace.display().to_string());

    let selected_agents = select_external_agents(ctx.agents, project_id.as_deref());

    let shared_brain = selected_agents
        .iter()
        .all(|agent| agent.meta.brain_enabled.is_none());
    let mut pinned_sources = BTreeSet::new();
    if let Some(doc) = matched_project.and_then(|p| p.brain_doc.as_ref()) {
        pinned_sources.insert(doc.clone());
    }
    for ag in &selected_agents {
        for doc in &ag.meta.brain {
            pinned_sources.insert(doc.clone());
        }
    }

    let mut retrieved_sources = BTreeSet::new();
    let mut brain_text = String::new();

    if shared_brain
        && let (Some(db), Some(cfg), Some(router)) = (ctx.db, ctx.config, ctx.router)
        && cfg.memory.semantic_search_enabled
    {
        let already_indexed = {
            let guard = db.lock().unwrap_or_else(|e| e.into_inner());
            has_brain_index_entries(&guard).unwrap_or(false)
        };
        if !already_indexed && brain_root_has_markdown(ctx.brain.root()) {
            let _ = sync_brain_index(ctx.brain, db, router, cfg, false).await;
        }
        let local_only = cfg.privacy.is_local_only_enforced();
        if let Ok(hits) =
            search_brain_with_contents(db, router, cfg, goal, None, None, local_only).await
            && !hits.is_empty()
        {
            let mut blocks = Vec::with_capacity(hits.len());
            for item in hits {
                retrieved_sources.insert(item.hit.file_path.clone());
                blocks.push(format!(
                    "<brain path=\"{}\" heading=\"{}\" score=\"{:.3}\">\n{}\n</brain>",
                    item.hit.file_path,
                    item.hit.heading,
                    item.hit.score,
                    item.content.trim()
                ));
            }
            brain_text = blocks.join("\n");
        }
    }

    if shared_brain && brain_text.trim().is_empty() {
        let pinned_list: Vec<String> = pinned_sources.iter().cloned().collect();
        brain_text = ctx.brain.context_for(&pinned_list).unwrap_or_default();
        for doc in pinned_list {
            if ctx.brain.exists(&doc) {
                retrieved_sources.insert(doc);
            }
        }
    }

    let mut model_used = if ctx.synthetic {
        format!("{} (synthetic-planner)", ctx.planning_model)
    } else {
        format!("{} (deterministic-fallback)", ctx.planning_model)
    };
    let mut custom_title: Option<String> = None;
    let mut llm_focuses: Vec<(Option<String>, String)> = Vec::new();

    if !ctx.synthetic
        && let Some(router) = ctx.router
    {
        let sys = "You are the NEXUS Goal Planner. Decompose the user's goal into 2-3 parallel read-only audit sub-tasks across codex, claude_code, and antigravity. Return strict JSON: {\"title\":\"...\",\"sub_tasks\":[{\"adapter\":\"codex\",\"focus_area\":\"...\"}]}.";
        let user_msg = format!(
            "Goal: {goal}\nProject: {project_name}\nWorkspace: {workspace_path}\nContext:\n{brain_text}"
        );
        if let Ok(resp) = router
            .chat(ChatRequest {
                tier: Tier::Planning,
                messages: vec![ChatMessage::system(sys), ChatMessage::user(user_msg)],
                model: None,
                background: false,
                local_only: false,
                attached_images: Vec::new(),
            })
            .await
            && let Some(parsed) = parse_llm_plan(&resp.content)
        {
            model_used = resp.model;
            custom_title = parsed.title.filter(|t| !t.trim().is_empty());
            llm_focuses = parsed
                .sub_tasks
                .into_iter()
                .filter(|s| !s.focus_area.trim().is_empty())
                .map(|s| (s.adapter, s.focus_area))
                .collect();
        }
    }

    let mut sub_tasks = Vec::new();
    if selected_agents.is_empty() {
        let default_adapters = [
            ("codex-auditor", ExternalAdapterKind::Codex),
            ("claude-code-auditor", ExternalAdapterKind::ClaudeCode),
            ("antigravity-auditor", ExternalAdapterKind::Antigravity),
        ];
        for (idx, (agent_id, adapter)) in default_adapters.into_iter().enumerate() {
            let focus = llm_focuses
                .iter()
                .find(|(a, _)| a.as_deref() == Some(adapter.as_str()))
                .or_else(|| llm_focuses.get(idx))
                .map(|(_, f)| f.clone())
                .unwrap_or_else(|| DEFAULT_FOCUS_AREAS[idx % DEFAULT_FOCUS_AREAS.len()].into());
            sub_tasks.push(PlannedSubTask {
                agent_id: agent_id.into(),
                adapter,
                focus_area: focus.clone(),
                prompt: format!("Goal: {goal}\nProject: {project_name}\nFocus Area: {focus}"),
                workspace_access: WorkspaceAccess::ReadOnly,
                timeout_mins: 30,
                max_concurrent_runs: 1,
                executable_path: None,
            });
        }
    } else {
        for (idx, agent) in selected_agents.into_iter().enumerate() {
            let adapter = agent.meta.adapter.unwrap_or(ExternalAdapterKind::Codex);
            let focus = llm_focuses
                .iter()
                .find(|(a, _)| a.as_deref() == Some(adapter.as_str()))
                .or_else(|| llm_focuses.get(idx))
                .map(|(_, f)| f.clone())
                .unwrap_or_else(|| DEFAULT_FOCUS_AREAS[idx % DEFAULT_FOCUS_AREAS.len()].into());
            let mut prompt = format!("Goal: {goal}\nProject: {project_name}\nFocus Area: {focus}");
            if !agent.system_prompt.trim().is_empty() {
                prompt = format!("{}\n\n{prompt}", agent.system_prompt.trim());
            }
            let context = match agent.meta.brain_enabled {
                Some(false) => String::new(),
                Some(true) => {
                    let context = ctx.brain.context_for(&agent.meta.brain).unwrap_or_default();
                    if !context.is_empty() {
                        retrieved_sources.extend(
                            agent
                                .meta
                                .brain
                                .iter()
                                .filter(|doc| ctx.brain.exists(doc))
                                .cloned(),
                        );
                        wrap_untrusted_context("project_context", &context)
                    } else {
                        context
                    }
                }
                None => brain_text.clone(),
            };
            if !context.trim().is_empty() {
                prompt = format!("{prompt}\n\nProject Brain Context:\n{context}");
            }
            sub_tasks.push(PlannedSubTask {
                agent_id: agent.name.clone(),
                adapter,
                focus_area: focus,
                prompt,
                // Story 2 audits enforce Read-only workspace isolation regardless of higher defaults.
                workspace_access: WorkspaceAccess::ReadOnly,
                timeout_mins: agent.meta.timeout_mins.unwrap_or(30),
                max_concurrent_runs: agent.meta.max_concurrent_runs.unwrap_or(1).max(1),
                executable_path: agent.meta.executable_path.clone(),
            });
        }
    }

    let brain_list: Vec<String> = retrieved_sources.into_iter().collect();
    let export_to_sheets = goal_requests_sheets_export(goal);
    let title = custom_title.unwrap_or_else(|| {
        if export_to_sheets {
            format!("Security Audit & Export · {project_name}")
        } else {
            format!("Security Audit · {project_name}")
        }
    });

    Ok(ExecutionPlan {
        goal_prompt: goal.to_string(),
        title,
        project_id,
        project_name,
        workspace_path,
        workspace_access: WorkspaceAccess::ReadOnly,
        export_to_sheets,
        model_used,
        brain_sources: brain_list,
        sub_tasks,
    })
}
