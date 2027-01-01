use crate::redact::redact;
fn err_str(err: impl std::fmt::Display) -> String {
    redact(&err.to_string()).into_owned()
}

pub mod artifact_service;
pub use artifact_service::*;
pub mod agent_drafter;
pub mod agent_router;
pub use agent_router::*;
pub mod brain_service;
pub use brain_service::*;
pub mod image_sanitizer;
pub(crate) mod image_target;
pub(crate) mod raster_prompt;
pub mod runtime;
pub use runtime::*;
pub mod runtime_service;
pub use runtime_service::*;
pub(crate) mod activity;
pub use activity::ChatActivityStepEvent;
pub mod chat_service;
pub use chat_service::*;
pub mod doctor;
pub use doctor::*;
pub mod overview_service;
pub use overview_service::*;
pub mod project_service;
pub mod registry_service;
pub use registry_service::*;
pub mod settings_service;
pub use settings_service::*;
mod coding_approval;
pub mod task_service;
pub mod tool_service;
pub use tool_service::*;
mod worker;
pub mod worktree_service;
