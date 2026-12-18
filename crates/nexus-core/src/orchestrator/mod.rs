//! External Agent (BYOA) orchestration, adapter detection, and workspace isolation.

pub mod adapter;
pub mod isolation;

pub use adapter::{
    AdapterConnectionTestResult, AdapterDetectionResult, AdapterOptions, AntigravityAdapter,
    ClaudeCodeAdapter, CodexAdapter, ExternalAgentAdapter, ExternalTaskRequest, ExternalTaskResult,
    SandboxCheckItem, SandboxValidationResult, adapter_for, check_auth_status, resolve_executable,
};
pub use isolation::{OrchestratorError, WorkspaceIsolation, run_sandbox_checks};
