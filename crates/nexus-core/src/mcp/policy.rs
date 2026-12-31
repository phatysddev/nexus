use crate::config::{AutonomyLevel, GovernanceConfig, McpServerConfig, ToolPermission};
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

impl GovernanceConfig {
    pub(crate) fn restrict(&self, category: &str, permission: ToolPermission) -> ToolPermission {
        use ToolPermission::*;
        match (permission, self.action_matrix.get(category)) {
            (Deny, _) | (_, Some(Deny)) => Deny,
            (Ask, _) | (_, Some(Ask)) => Ask,
            _ => permission,
        }
    }

    pub(crate) fn builtin_policy(&self, name: &str, permission: ToolPermission) -> ToolPermission {
        match name {
            "project_read_file"
            | "project_search_files"
            | "git_status_diff"
            | "brain_read"
            | "brain_search" => self.restrict("local_file_read", permission),
            "project_write_file" | "brain_write" => self.restrict("local_file_write", permission),
            "shell_run" => self.restrict("terminal_shell", permission),
            _ => permission,
        }
    }
}

impl AutonomyLevel {
    /// Global Manual is a safety lock. Otherwise an explicit agent level wins.
    pub(crate) fn for_agent(self, level: Option<Self>) -> Self {
        if self == Self::Manual {
            self
        } else {
            level.unwrap_or(self)
        }
    }

    pub(crate) fn permission(self, permission: ToolPermission, write: bool) -> ToolPermission {
        match (self, permission) {
            (_, ToolPermission::Deny) => ToolPermission::Deny,
            (Self::Manual, _) => ToolPermission::Ask,
            (Self::Adaptive, _) if write => ToolPermission::Ask,
            _ => permission,
        }
    }

    pub(crate) fn allows_scopes(self) -> bool {
        self == Self::Autonomous
    }
}

// Only the known read operations of first-party connectors have a read contract.
pub(crate) fn is_read(server: &str, name: &str) -> bool {
    matches!(
        (server, name),
        ("gmail", "search_messages" | "read_message")
            | ("google-sheets", "read_sheet")
            | (
                "google-drive",
                "search_files" | "list_folder" | "read_file_metadata" | "export_text"
            )
            | (
                "google-calendar",
                "list_events" | "get_event" | "find_free_slots"
            )
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use AutonomyLevel::*;
    use ToolPermission::*;

    #[test]
    fn autonomy_never_elevates_denied_or_ask() {
        for level in [Manual, Adaptive, Autonomous] {
            for write in [false, true] {
                assert_eq!(level.permission(Deny, write), Deny);
                assert_eq!(level.permission(Ask, write), Ask);
            }
        }
        assert_eq!(Manual.for_agent(Some(Autonomous)), Manual);
        assert_eq!(Autonomous.for_agent(Some(Manual)), Manual);
        assert_eq!(Adaptive.for_agent(Some(Autonomous)), Autonomous);
        assert_eq!(Manual.permission(Allow, false), Ask);
        assert_eq!(Adaptive.permission(Allow, false), Allow);
        assert_eq!(Adaptive.permission(Allow, true), Ask);
        assert_eq!(Autonomous.permission(Allow, true), Allow);
        assert!(!Manual.allows_scopes() && !Adaptive.allows_scopes() && Autonomous.allows_scopes());
        assert!(!is_read("other", "read_message"));
    }
}
