//! NEXUS core library.
//!
//! All business logic (config, personal brain, agent registry, provider router,
//! budget guard, database, MCP, scheduler) lives here. This crate must remain
//! UI-agnostic and must never depend on `tauri`.
//!

pub mod agents;
pub mod approvals;
pub mod brain;
pub mod config;
pub mod db;
pub mod mcp;
pub mod redact;
pub mod router;
pub mod scheduler;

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
