import { AgentAlerts } from "./components/AgentAlerts";
import { DeliverySettings } from "./components/DeliverySettings";
import { QuietHours } from "./components/QuietHours";
import { TaskAlerts } from "./components/TaskAlerts";
import { useNotifications } from "./hooks/useNotifications";

export function NotificationsView() {
  const model = useNotifications();
  const { error } = model;

  return (
    <div className="space-y-5">
      {error && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
          {error}
        </div>
      )}

      {/* 1. Notification Delivery */}
      <DeliverySettings model={model} />

      {/* 2. Agent Activity */}
      <AgentAlerts model={model} />

      {/* 3. Tasks & Reminders */}
      <TaskAlerts model={model} />

      {/* 4. Quiet Hours */}
      <QuietHours model={model} />
    </div>
  );
}
