//! NEXUS core library.
//!
//! All business logic (config, personal brain, agent registry, provider router,
//! budget guard, database, MCP, scheduler) lives here. This crate must remain
//! UI-agnostic and must never depend on `tauri`.
//!

pub mod bridge;
pub mod config;
pub mod domain;
pub mod error;
pub mod governance;
pub mod mcp;
pub mod orchestrator;
pub mod providers;
pub mod scheduler;
pub mod services;
pub mod storage;
pub mod tools;

pub use error::NexusError;
pub use services::runtime::NexusRuntime;
// Preserve existing Rust import paths.
pub use config::redact;
pub use governance::approvals;
pub mod router {
    pub use crate::providers::router::*;
    pub use crate::services::chat_service::{AgenticChatRequest, AgenticChatResponse};
}
pub use storage::{agent_store as agents, brain_store as brain, sqlite as db};

/// Crate version, useful for diagnostics in front-ends.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Returns the `nexus-core` version string.
pub fn version() -> &'static str {
    VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_not_empty() {
        assert!(!version().is_empty());
    }
}
