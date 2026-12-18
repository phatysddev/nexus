use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::agent::ExternalAdapterKind;
use super::approval::ApprovalRecord;
use super::project::WorkspaceAccess;

/// Execution lifecycle status of a task or run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    Todo,
    InProgress,
    AwaitingApproval,
    Done,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::AwaitingApproval => "awaiting_approval",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "in_progress" => Self::InProgress,
            "awaiting_approval" => Self::AwaitingApproval,
            "done" => Self::Done,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Todo,
        }
    }
}

/// Task priority tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TaskPriority {
    High,
    Medium,
    #[default]
    Normal,
}

impl TaskPriority {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Normal => "normal",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "high" => Self::High,
            "medium" => Self::Medium,
            _ => Self::Normal,
        }
    }
}

/// Persistent goal/task record stored in SQLite (`tasks` table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecord {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub goal_prompt: String,
    pub assigned_agent_id: Option<String>,
    pub participating_agents: Vec<String>,
    pub status: TaskStatus,
    pub priority: TaskPriority,
    pub scheduled_at: Option<i64>,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
    pub output_artifact_path: Option<String>,
    pub approval_id: Option<i64>,
    pub summary: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Per-agent execution record belonging to a `TaskRecord` (`task_runs` table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRunRecord {
    pub id: String,
    pub task_id: String,
    pub agent_id: String,
    pub adapter: Option<ExternalAdapterKind>,
    pub status: TaskStatus,
    pub focus_area: String,
    pub started_at: i64,
    pub completed_at: Option<i64>,
    pub exit_code: Option<i32>,
    pub log_lines: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse_warning: Option<String>,
}

/// Live streamed log line emitted while an external agent run executes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskLogEvent {
    pub task_id: String,
    pub run_id: String,
    pub agent_id: String,
    pub stream: String,
    pub line: String,
    pub ts: i64,
}

/// Input payload for creating a manual task (`todo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskInput {
    pub title: String,
    pub project_id: Option<String>,
    pub goal_prompt: String,
    pub assigned_agent_id: Option<String>,
    pub priority: Option<TaskPriority>,
    pub scheduled_at: Option<i64>,
}

/// Structured audit finding normalized across external agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditFinding {
    pub severity: String,
    pub finding: String,
    pub file: String,
    pub recommendation: String,
    pub reported_by: Vec<String>,
}

/// One decomposed sub-task assigned to an external agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedSubTask {
    pub agent_id: String,
    pub adapter: ExternalAdapterKind,
    pub focus_area: String,
    pub prompt: String,
    pub workspace_access: WorkspaceAccess,
    pub timeout_mins: u32,
    pub max_concurrent_runs: u32,
    pub executable_path: Option<String>,
}

/// Structured read-only execution plan produced for a Goal prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionPlan {
    pub goal_prompt: String,
    pub title: String,
    pub project_id: Option<String>,
    pub project_name: String,
    pub workspace_path: String,
    pub workspace_access: WorkspaceAccess,
    pub export_to_sheets: bool,
    pub model_used: String,
    pub brain_sources: Vec<String>,
    pub sub_tasks: Vec<PlannedSubTask>,
}

/// Input payload for planning and dispatching a Goal across External Agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanAndDispatchInput {
    pub goal_prompt: String,
    pub project_id: Option<String>,
    pub priority: Option<TaskPriority>,
    pub synthetic: Option<bool>,
}

/// Outcome returned after planning, parallel execution, synthesis, and approval gating.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalDispatchResult {
    pub task: TaskRecord,
    pub plan: ExecutionPlan,
    pub runs: Vec<TaskRunRecord>,
    pub findings: Vec<AuditFinding>,
    pub artifact_path: Option<String>,
    pub pending_approval: Option<ApprovalRecord>,
    pub markdown_summary: String,
}
