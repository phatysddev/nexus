import { Card } from "../../../components/ui";
import { type NotificationsModel } from "../hooks/useNotifications";
import { NotificationToggles } from "./NotificationToggles";

export function TaskAlerts({ model }: { model: NotificationsModel }) {
  return (
    <Card as="section" variant="compact">
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
        Tasks &amp; Reminders
      </div>
      <NotificationToggles
        model={model}
        rows={
          [
            [
              "taskReminders",
              "Task reminders",
              "Proactive reminders for upcoming renewals and due tasks.",
            ],
            [
              "scheduledDigest",
              "Scheduled digest",
              "Periodic summary after recurring cron schedules complete.",
            ],
          ]
        }
      />
    </Card>
  );
}
