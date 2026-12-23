import { SkeletonRows } from "../../components/ui";
import { AgentAlerts } from "./components/AgentAlerts";
import { DeliverySettings } from "./components/DeliverySettings";
import { QuietHours } from "./components/QuietHours";
import { TaskAlerts } from "./components/TaskAlerts";
import { useNotifications } from "./hooks/useNotifications";

export function NotificationsView() {
  const model = useNotifications();
  const { cfg, error, loading } = model;
  const form = cfg ? { ...model, cfg } : null;

  return (
    <div className="space-y-5">
      {error && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
          {error}
        </div>
      )}

      {form ? (
        <>
          {/* 1. Notification Delivery */}
          <DeliverySettings model={form} />

          {/* 2. Agent Activity */}
          <AgentAlerts model={form} />

          {/* 3. Tasks & Reminders */}
          <TaskAlerts model={form} />

          {/* 4. Quiet Hours */}
          <QuietHours model={form} />
        </>
      ) : loading ? <SkeletonRows rows={3} /> : null}
    </div>
  );
}
