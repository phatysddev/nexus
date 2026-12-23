use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Workspace access level enforced for a project or external agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceAccess {
    #[default]
    ReadOnly,
    Worktree,
    Direct,
}

impl WorkspaceAccess {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Worktree => "worktree",
            Self::Direct => "direct",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "worktree" => Self::Worktree,
            "direct" => Self::Direct,
            _ => Self::ReadOnly,
        }
    }
}

/// Permission level governing tool execution inside a project-scoped chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectPermissionMode {
    #[default]
    Ask,
    AutoWorkspace,
    FullAccess,
}

impl ProjectPermissionMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::AutoWorkspace => "auto_workspace",
            Self::FullAccess => "full_access",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto_workspace" => Self::AutoWorkspace,
            "full_access" => Self::FullAccess,
            _ => Self::Ask,
        }
    }
}

/// Registered local project workspace stored in SQLite (`projects` table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub git_connected: bool,
    pub git_branch: Option<String>,
    pub default_access: WorkspaceAccess,
    #[serde(default)]
    pub permission_mode: ProjectPermissionMode,
    pub description: String,
    pub brain_doc: Option<String>,
    pub linked_agents: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Input payload for creating or updating a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveProjectInput {
    pub id: Option<String>,
    pub name: String,
    pub root_path: String,
    pub default_access: Option<WorkspaceAccess>,
    #[serde(default)]
    pub permission_mode: Option<ProjectPermissionMode>,
    pub description: Option<String>,
    pub brain_doc: Option<String>,
    pub linked_agents: Option<Vec<String>>,
    pub create_brain_doc: Option<bool>,
}
