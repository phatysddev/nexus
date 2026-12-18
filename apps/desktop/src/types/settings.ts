export type BudgetLevel = "normal" | "downgrade" | "pause" | "exhausted";

export interface BudgetStatus {
  provider: string;
  month: string;
  spentUsd: number;
  capUsd: number | null;
  fraction: number;
  level: BudgetLevel;
}

export interface ModelTiers {
  triage: string;
  primary: string;
  planning: string;
  multimodal: string;
  imageGen: string;
  fallback: string;
  imageFallback: string;
}

export interface ProviderStatus {
  id: string;
  label: string;
  connected: boolean;
  keySource: string | null;
  maskedKey: string | null;
  baseUrl: string | null;
  monthlyCapUsd: number | null;
}

export interface ProvidersStatus {
  configDir: string;
  configPath: string;
  authPath: string;
  authExists: boolean;
  authPermissionsOk: boolean;
  models: ModelTiers;
  providers: ProviderStatus[];
}

export interface ProviderTestResult {
  provider: string;
  ok: boolean;
  statusCode: number | null;
  latencyMs: number;
  keySource: string | null;
  maskedKey: string | null;
  message: string;
}

export interface QuietHoursConfig {
  enabled: boolean;
  start: string;
  end: string;
  urgentOverride: boolean;
}

export interface NotificationsConfig {
  desktopEnabled: boolean;
  inAppEnabled: boolean;
  hideSensitivePreviews: boolean;
  agentCompleted: boolean;
  agentFailed: boolean;
  approvalRequired: boolean;
  runtimeDisconnected: boolean;
  taskReminders: boolean;
  scheduledDigest: boolean;
  quietHours: QuietHoursConfig;
}

export interface NotificationTestResult {
  delivered: boolean;
  suppressedByQuietHours: boolean;
  message: string;
}
