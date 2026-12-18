use crate::{
    error::{err_str, ipc_error},
    state::AppState,
};
use nexus_core::{
    approvals::{ApprovalRecord, ApprovalResolutionResult},
    config::NotificationsConfig,
    db::BudgetStatus,
    mcp::{
        GoogleAuthStatus, McpConnectionTestResult, McpServerMode, McpServerSummary, McpTool,
        NativeSyntheticTestRequest, NativeSyntheticTestResult, StartGoogleOAuthInput,
        StartGoogleOAuthResponse, run_native_synthetic_test,
    },
    router::ProviderTestResult,
    scheduler::JobRunRecord,
    services::*,
};
use tauri::{AppHandle, State};
mod system;
pub use system::*;
mod agents;
pub use agents::*;
mod brain;
pub use brain::*;
mod budget;
pub use budget::*;
mod settings;
pub use settings::*;
mod tasks;
pub use tasks::*;
mod chat;
pub use chat::*;
mod mcp;
pub use mcp::*;
mod approvals;
pub use approvals::*;
mod overview;
pub use overview::*;
mod projects;
pub use projects::*;
mod runtime;
pub use runtime::*;
