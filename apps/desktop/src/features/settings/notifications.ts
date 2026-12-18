import { type NotificationsConfig } from "../../types";

export const DEFAULT_NOTIFICATIONS: NotificationsConfig = {
  desktopEnabled: true,
  inAppEnabled: true,
  hideSensitivePreviews: true,
  agentCompleted: true,
  agentFailed: true,
  approvalRequired: true,
  runtimeDisconnected: true,
  taskReminders: true,
  scheduledDigest: true,
  quietHours: {
    enabled: true,
    start: "23:00",
    end: "07:00",
    urgentOverride: true,
  },
};
