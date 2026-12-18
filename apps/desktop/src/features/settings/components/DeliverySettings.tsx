import { Bell, Send } from "lucide-react";
import { Button, Card, StatusPill } from "../../../components/ui";
import { type NotificationsModel } from "../hooks/useNotifications";
import { NotificationToggles } from "./NotificationToggles";

export function DeliverySettings({ model }: { model: NotificationsModel }) {
  const {
    loading, testing,
    testResult, saveNotice, handleSendTest,
  } = model;
  return (
    <Card as="section" variant="form">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <Bell className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">
              Notification Delivery
            </h2>
            <p className="text-xs text-secondary">
              Control native OS alerts via{" "}
              <code className="font-mono text-primary">
                tauri-plugin-notification
              </code>
              .
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {saveNotice && <StatusPill tone="mint" label={saveNotice} />}
          <Button
            onClick={() => void handleSendTest()}
            disabled={testing || loading}
            variant="outlinedAction"
         >
            <Send className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
            <span>{testing ? "Sending…" : "Send test notification"}</span>
          </Button>
        </div>
      </div>

      {testResult && (
        <div
          className={`rounded-lg border px-3 py-2 font-mono text-[11px] ${
            testResult.delivered
              ? "border-mint/30 bg-mint-bg text-mint"
              : "border-amber/30 bg-amber-bg text-amber"
          }`}
        >
          {testResult.message}
        </div>
      )}

      <NotificationToggles
        model={model}
        rows={
          [
            [
              "desktopEnabled",
              "Desktop OS notifications",
              "Dispatch native macOS / Linux / Windows notifications for proactive events.",
            ],
            [
              "inAppEnabled",
              "In-app activity alerts",
              "Show status badges and banners inside Overview and Chat.",
            ],
            [
              "hideSensitivePreviews",
              "Hide sensitive previews",
              "Omit receipt amounts, email subjects, and paths from OS notification banners.",
            ],
          ]
        }
      />
    </Card>
  );
}
