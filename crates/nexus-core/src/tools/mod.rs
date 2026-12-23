//! Governed, local-first built-in core tools available to General Chat and Native Agents.

pub mod builtins;
pub(crate) mod coding;
mod creative;
pub mod project_fs;

pub use builtins::{
    BUILTIN_FN_PREFIX, BUILTIN_SERVER_ID, BuiltinImageArtifact, BuiltinToolContext,
    BuiltinToolError, BuiltinToolInfo, BuiltinToolOutput, BuiltinToolSpec, builtin_fn_name,
    builtin_tool_specs, effective_builtin_permission, effective_builtin_permission_with_config,
    execute_builtin_tool, find_builtin_tool,
};
pub use project_fs::is_secret_or_blocked_path as is_secret_file;
pub use project_fs::{
    is_secret_or_blocked_path, read_project_file_bounded, resolve_project_file,
    search_project_files,
};

#[cfg(test)]
mod phase2a_tests;
#[cfg(test)]
mod project_scoping_tests;
#[cfg(test)]
mod tests;
