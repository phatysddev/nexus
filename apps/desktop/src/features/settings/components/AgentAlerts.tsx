import { Card } from "../../../components/ui";
import { type NotificationsModel } from "../hooks/useNotifications";
import { NotificationToggles } from "./NotificationToggles";

export function AgentAlerts({ model }: { model: NotificationsModel }) {
  return (
    <Card as="section" variant="compact">
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
        Agent Activity
      </div>
      <NotificationToggles
        model={model}
        rows={
          [
            [
              "agentCompleted",
              "Agent completed",
              "Notify when a proactive or background agent finishes its run.",
            ],
            [
              "agentFailed",
              "Agent failed",
              "Notify immediately when an agent run hits an error or budget limit.",
            ],
            [
              "approvalRequired",
              "Approval required",
              "Notify when Governed Autonomy pauses an Ask-policy action.",
            ],
            [
              "runtimeDisconnected",
              "Runtime disconnected",
              "Warn if the local runtime or an MCP stdio bridge disconnects.",
            ],
          ]
        }
      />
    </Card>
  );
}
