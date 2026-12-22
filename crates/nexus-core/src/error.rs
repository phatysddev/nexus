use crate::redact::redact;
#[derive(thiserror::Error)]
pub enum NexusError {
    #[error("{}", redact(&.0.to_string()))]
    Restore(#[from] crate::storage::backup::RestoreError),
    #[error("Execution unavailable: {}",redact(.0))]
    Unavailable(String),
    #[error(
        "Worktree conflict. The patch no longer applies cleanly. Your checkout was left unchanged."
    )]
    WorktreeConflict,
    #[error("{}",redact(.0))]
    Message(String),
    #[error("{}", redact(&.0.to_string()))]
    Io(#[from] std::io::Error),
    #[error("{}", redact(&.0.to_string()))]
    Config(#[from] crate::config::ConfigError),
    #[error("{}", redact(&.0.to_string()))]
    Db(#[from] crate::db::DbError),
    #[error("{}", redact(&.0.to_string()))]
    Router(crate::router::RouterError),
    #[error("{}", redact(.0))]
    LocalOnlyPolicyBlocked(String),
    #[error("{}", redact(.0))]
    BudgetLimitExceeded(String),
    #[error("emergency_stopped: {}", redact(.0))]
    EmergencyStopped(String),
    #[error("Google OAuth re-authentication required: {}", redact(.0))]
    ReauthRequired(String),
    #[error("{}", redact(&.0.to_string()))]
    Mcp(crate::mcp::McpError),
    #[error("{}", redact(&.0.to_string()))]
    Scheduler(#[from] crate::scheduler::SchedulerError),
    #[error("{}", redact(&.0.to_string()))]
    Brain(#[from] crate::brain::BrainError),
    #[error("{}", redact(&.0.to_string()))]
    Agent(#[from] crate::agents::AgentError),
    #[error("{}", redact(&.0.to_string()))]
    Orchestrator(#[from] crate::orchestrator::OrchestratorError),
}
impl std::fmt::Debug for NexusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}
impl From<crate::router::RouterError> for NexusError {
    fn from(err: crate::router::RouterError) -> Self {
        match err {
            crate::router::RouterError::LocalOnlyPolicyBlocked(msg) => {
                Self::LocalOnlyPolicyBlocked(msg)
            }
            crate::router::RouterError::BudgetExhausted { provider } => {
                Self::BudgetLimitExceeded(format!(
                    "Monthly budget limit reached for `{provider}`"
                ))
            }
            other => Self::Router(other),
        }
    }
}

impl From<crate::mcp::McpError> for NexusError {
    fn from(err: crate::mcp::McpError) -> Self {
        match err {
            crate::mcp::McpError::LocalOnly => {
                Self::LocalOnlyPolicyBlocked("Cloud MCP blocked by Local-only mode".into())
            }
            crate::mcp::McpError::EmergencyStopped(msg) => Self::EmergencyStopped(msg),
            crate::mcp::McpError::ReauthRequired(msg) => Self::ReauthRequired(msg),
            other => Self::Mcp(other),
        }
    }
}

impl From<String> for NexusError {
    fn from(s: String) -> Self {
        Self::Message(s)
    }
}

impl From<&str> for NexusError {
    fn from(s: &str) -> Self {
        Self::Message(s.into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redacts_nested_and_plain_errors() {
        let err = NexusError::from(crate::router::RouterError::InvalidModel("sk-secret".into()));
        assert!(!format!("{err:?}").contains("sk-secret"));
        assert_eq!(
            NexusError::from("sk-short AIza123").to_string(),
            "[REDACTED] [REDACTED]"
        );
    }
}
