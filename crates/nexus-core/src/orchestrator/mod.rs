//! External Agent (BYOA) orchestration, adapter detection, and workspace isolation.

pub mod adapter;
pub mod dispatcher;
pub mod isolation;
pub mod planner;
pub mod process;
pub mod sandbox;
pub mod synthesizer;
pub mod worktree;

pub use adapter::{
    AdapterConnectionTestResult, AdapterDetectionResult, AdapterOptions, AdapterPreflightStatus,
    AntigravityAdapter, ClaudeCodeAdapter, CodexAdapter, ExternalAgentAdapter, ExternalTaskRequest,
    ExternalTaskResult, SandboxCheckItem, SandboxValidationResult, adapter_for, check_auth_status,
    resolve_executable,
};
pub use dispatcher::{
    AdapterFactory, default_adapter_factory, dispatch_plan, dispatch_plan_with_token,
};
pub use isolation::{OrchestratorError, WorkspaceIsolation, run_sandbox_checks};
pub use planner::{PlanContext, build_execution_plan, goal_requests_sheets_export};
pub use process::{ManagedProcess, ProcessHandle, ProcessRegistry};
pub use sandbox::{
    ContainerCleanupHook, ContainerEngineStatus, ContainerRegistry, ContainerSandboxRunner,
    SandboxRunResult, SandboxRunSpec, detect_container_engine,
};
pub use synthesizer::{
    ExtractionResult, deduplicate_and_sort_findings, extract_structured_findings,
    queue_sheets_export_approval, save_audit_report,
};
