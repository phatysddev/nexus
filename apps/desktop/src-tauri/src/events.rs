use nexus_core::scheduler::{EventEmitter, RuntimeEvent};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
pub struct DesktopEvents(pub AppHandle);
impl EventEmitter for DesktopEvents {
    fn emit(&self, event: RuntimeEvent<'_>) {
        let _ = match event {
            RuntimeEvent::ActivityUpdated => self.0.emit("activity:updated", ()),
            RuntimeEvent::BrainIndexUpdated(report) => self.0.emit("brain:index_updated", report),
            RuntimeEvent::AgentRouted(event) => self.0.emit("chat:agent_routed", event),
            RuntimeEvent::ChatActivityStep(event) => self.0.emit("chat:activity_step", event),
            RuntimeEvent::ChatDelta(event) => self.0.emit("chat:stream_delta", event),
            RuntimeEvent::ChatToolProgress(event) => self.0.emit("chat:tool_progress", event),
            RuntimeEvent::ApprovalCreated(a) => self.0.emit("approval:created", a),
            RuntimeEvent::ApprovalResolved(a) => self.0.emit("approval:resolved", a),
            RuntimeEvent::JobCompleted(j) => self.0.emit("job:completed", j),
            RuntimeEvent::TaskUpdated(t) => self.0.emit("task:updated", t),
            RuntimeEvent::TaskDeleted(id) => self.0.emit("task:deleted", id),
            RuntimeEvent::TaskLog(l) => self.0.emit("task:log", l),
            RuntimeEvent::EmergencyStopped(report) => {
                self.0.emit("runtime:emergency_stopped", report)
            }
            RuntimeEvent::McpOAuthCompleted(evt) => self.0.emit("mcp:oauth_completed", evt),
            RuntimeEvent::Status(s) => self.0.emit("runtime:status", s),
        };
    }
    fn notify(&self, title: &str, body: &str) -> Result<(), String> {
        self.0
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show()
            .map_err(crate::error::err_str)
    }
}
