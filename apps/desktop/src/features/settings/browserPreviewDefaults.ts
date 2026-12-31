import type { NotificationsConfig, PrivacySettings } from "../../types";

export const BROWSER_PREVIEW_PRIVACY: PrivacySettings = {
  governance: {
    autonomyLevel: "adaptive",
    actionMatrix: {
      local_file_read: "allow",
      local_file_write: "ask",
      terminal_shell: "ask",
      git_operations: "ask",
      external_cloud_read: "allow",
      external_cloud_write: "ask",
    },
    maxToolCalls: 12,
    maxDurationMins: 30,
  },
  budget: {
    enabled: true,
    billingCycleDay: 1,
    downgradeAtPercent: 75,
    pauseBackgroundAtPercent: 90,
    onLimitReached: "downgrade_triage",
    monthlyUsd: { openai: 40, gemini: 10 },
    downgradeThreshold: 0.75,
    pauseThreshold: 0.9,
  },
};

export const BROWSER_PREVIEW_NOTIFICATIONS: NotificationsConfig = {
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
