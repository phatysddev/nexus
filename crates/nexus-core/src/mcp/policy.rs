use crate::config::{McpServerConfig, ToolPermission};
use std::collections::BTreeMap;
impl McpServerConfig {
    /// Resolves the effective permission for `tool_name`.
    pub fn permission_for(&self, tool_name: &str) -> ToolPermission {
        self.permissions
            .get(tool_name)
            .copied()
            .unwrap_or(self.default_permission)
    }
}

pub fn effective_permission(
    overrides: &BTreeMap<String, ToolPermission>,
    server_id: &str,
    tool: &super::McpTool,
) -> ToolPermission {
    let scoped_key = format!("{server_id}:{}", tool.name);
    let inherited = match overrides.get(&format!("{server_id}:*")) {
        Some(ToolPermission::Ask) if tool.permission == ToolPermission::Allow => {
            ToolPermission::Ask
        }
        _ => tool.permission,
    };
    overrides
        .get(&scoped_key)
        .or_else(|| overrides.get(&tool.name))
        .copied()
        .unwrap_or(inherited)
}
