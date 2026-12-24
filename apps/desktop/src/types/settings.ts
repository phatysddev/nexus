import type { MemoryConfig } from "./brain";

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
  triage: string | null;
  primary: string | null;
  planning: string | null;
  multimodal: string | null;
  imageGen: string | null;
  fallback: string | null;
  imageFallback: string | null;
}

export interface RoutingConfig {
  modelAliases: Record<string, string>;
  imageGen: string | null;
  localInference: string | null;
}

export interface PrivacyConfig {
  cloudModelUsage: boolean;
  localOnlyRequests: boolean;
}

export type ProviderConnectionStatus =
  | "connected"
  | "available"
  | "not_connected";

export type ModelCapability = "text" | "image" | "embedding";

export interface CatalogModel {
  id: string;
  capabilities: ModelCapability[];
}

export interface ProviderStatus {
  id: string;
  label: string;
  connected: boolean;
  status: ProviderConnectionStatus;
  enabled: boolean;
  requiresApiKey: boolean;
  keySource: string | null;
  maskedKey: string | null;
  baseUrl: string | null;
  monthlyCapUsd: number | null;
  models: CatalogModel[];
}

export interface ProvidersStatus {
  configDir: string;
  configPath: string;
  authPath: string;
  authExists: boolean;
  authPermissionsOk: boolean;
  models: ModelTiers;
  routing: RoutingConfig;
  privacy: PrivacyConfig;
  memory: MemoryConfig;
  budget: BudgetConfig;
  providers: ProviderStatus[];
  inCatalog: Partial<Record<string, boolean>>;
}

export interface OllamaModelInfo {
  name: string;
  modelId: string;
  sizeBytes: number | null;
  modifiedAt: string | null;
  parameterSize: string | null;
  quantizationLevel: string | null;
  family: string | null;
}

export interface OllamaModelsResult {
  available: boolean;
  baseUrl: string;
  models: OllamaModelInfo[];
  message: string;
}

export interface UpdatePrivacyRoutingInput {
  cloudModelUsage?: boolean;
  localOnlyRequests?: boolean;
  localInference?: string | null;
  planningModel?: string | null;
  primaryModel?: string | null;
  imageGenModel?: string | null;
  triageModel?: string | null;
  fallbackModel?: string | null;
  imageFallbackModel?: string | null;
  downgradeThreshold?: number;
  pauseThreshold?: number;
}

export interface ConfigureProviderInput {
  provider: string;
  apiKey?: string;
  clearApiKey?: boolean;
  baseUrl?: string;
  monthlyBudgetUsd?: number;
  clearMonthlyBudget?: boolean;
  enabled?: boolean;
  models?: Array<string | CatalogModel>;
}

export interface UpdateBudgetGuardInput {
  enabled?: boolean;
  billingCycleDay?: number;
  downgradeAtPercent?: number;
  pauseBackgroundAtPercent?: number;
  onLimitReached?: BudgetLimitAction;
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

export interface PingProviderModelInput {
  provider: string;
  modelId: string;
  capability: ModelCapability;
  baseUrl?: string | null;
  apiKeyOverride?: string | null;
}

export interface ModelPingResult {
  ok: boolean;
  modelId: string;
  capability: ModelCapability;
  latencyMs: number;
  probeKind: "chat" | "embedding" | "metadata" | "decision";
  httpStatus: number | null;
  detail: string | null;
  inputTokens: number | null;
  outputTokens: number | null;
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

export interface GovernanceConfig {
  autonomyLevel: "manual" | "adaptive" | "autonomous";
  actionMatrix: Record<string, "allow" | "ask" | "deny">;
  maxToolCalls: number;
  maxDurationMins: number;
}

export type BudgetLimitAction = "warn" | "downgrade_triage" | "block_cloud";

export interface BudgetConfig {
  enabled: boolean;
  billingCycleDay: number;
  downgradeAtPercent: number;
  pauseBackgroundAtPercent: number;
  onLimitReached: BudgetLimitAction;
  monthlyUsd: Record<string, number>;
  downgradeThreshold: number;
  pauseThreshold: number;
}

export interface PrivacySettings {
  governance: GovernanceConfig;
  budget: BudgetConfig;
}

export type ContainerEngine = "docker" | "podman";
export type SandboxNetworkMode = "none" | "bridge";

export interface SandboxConfig {
  enabled: boolean;
  engine: ContainerEngine;
  defaultImage: string;
  networkMode: SandboxNetworkMode;
  memoryLimitMb: number;
  cpuLimit: number;
  readOnlyRootfs: boolean;
}

export interface ContainerEngineStatus {
  engine: ContainerEngine;
  available: boolean;
  daemonResponsive: boolean;
  version: string | null;
  binaryPath: string | null;
  message: string;
  remediationHint: string | null;
}

export interface SandboxStatusResponse {
  config: SandboxConfig;
  status: ContainerEngineStatus;
}

export interface RemoteRuntimeConfig {
  id: string;
  name: string;
  url: string;
  enabled: boolean;
  tlsVerify: boolean;
  authTokenRef?: string | null;
  allowLocalLan: boolean;
}

export interface RemoteRuntimeSummary {
  id: string;
  name: string;
  url: string;
  enabled: boolean;
  tlsVerify: boolean;
  authTokenRef: string | null;
  allowLocalLan: boolean;
  hasToken: boolean;
  maskedToken: string | null;
}

export interface SaveRemoteRuntimeInput {
  id?: string | null;
  name: string;
  url: string;
  enabled?: boolean;
  tlsVerify?: boolean;
  authToken?: string | null;
  authTokenRef?: string | null;
  clearAuthToken?: boolean;
  allowLocalLan?: boolean;
}

export type RemoteConnectionStatus =
  | "connected"
  | "unreachable"
  | "auth_failed"
  | "blocked_by_policy";

export interface RemoteRuntimeTestResult {
  id: string;
  ok: boolean;
  status: RemoteConnectionStatus;
  latencyMs: number;
  version: string | null;
  sandboxAvailable: boolean | null;
  message: string;
}

export interface RuntimeConfig {
  errorBodyLimit: number;
  startAtLogin: boolean;
  continueInTray: boolean;
  maxConcurrentRuns: number;
  bridgeEnabled: boolean;
  bridgePort: number;
  maxLogBytesPerRun: number;
  sandbox?: SandboxConfig;
  remoteServers?: RemoteRuntimeConfig[];
}

export interface RuntimeStatus {
  running: boolean;
  uptimeSecs: number;
  activeTasks: number;
  bridgeEnabled: boolean;
  bridgeAddr: string | null;
  bridgeToken: string | null;
  maskedBridgeToken: string | null;
  config: RuntimeConfig;
}

export interface RuntimeLogEntry {
  ts: number;
  level: string;
  target: string;
  message: string;
}

export interface EmergencyStopReport {
  cancelledTasks: number;
  killedProcesses: number;
  ts: number;
  message: string;
}

export interface StorageBreakdown {
  configDir: string;
  databaseBytes: number;
  knowledgeBytes: number;
  artifactsBytes: number;
  logsBytes: number;
  cacheBytes: number;
  totalBytes: number;
}

export interface BackupResult {
  archivePath: string;
  bytes: number;
  filesIncluded: number;
  excludedAuthJson: boolean;
}

export type BackupFrequency = "daily" | "weekly";

export interface BackupConfig {
  autoEnabled: boolean;
  frequency: BackupFrequency;
  retentionCount: number;
  directory?: string | null;
}

export interface BackupManifestFile {
  path: string;
  sizeBytes: number;
  sha256: string;
}

export interface BackupInfo {
  archivePath: string;
  filename: string;
  createdAt: string;
  nexusVersion: string | null;
  bytes: number;
  filesIncluded: number;
}

export interface BackupInspection {
  archivePath: string;
  nexusVersion: string;
  createdAt: string;
  totalBytes: number;
  files: BackupManifestFile[];
  validChecksums: boolean;
  excludesAuthJson: boolean;
}

export interface RestoreResult {
  archivePath: string;
  filesRestored: number;
  safetySnapshotPath: string;
  preservedAuthJson: boolean;
  reindexedChunks: number;
}

export interface ExportPersonalDataResult {
  archivePath: string;
  bytes: number;
  filesIncluded: number;
}

export interface DeleteLocalDataResult {
  removedEntries: number;
  configDir: string;
  resetComplete: boolean;
}

export type ThemePreference = "dark" | "light" | "system";
export type DensityPreference = "comfortable" | "compact";

export interface ProfileConfig {
  displayName: string;
  workspaceSubtitle: string;
  timezone: string;
  displayCurrency: string;
}

export interface PreferencesConfig {
  theme: ThemePreference;
  density: DensityPreference;
  scale: number;
  reduceMotion: boolean;
  chatEnterToSend: boolean;
  chatExpandSummaryByDefault: boolean;
  defaultTemporaryChat: boolean;
  quickBarShortcut: string;
}

export interface CacheClearResult {
  removedFiles: number;
  freedBytes: number;
}

export interface SystemInfo {
  appVersion: string;
  coreVersion: string;
  os: string;
  arch: string;
  tauriVersion: string;
  bridgeEnabled: boolean;
  bridgeAddr: string | null;
}

export interface QuickBarHandoff {
  route: string;
  prompt: string | null;
  agent: string | null;
}

export type UpdateChannel = "stable" | "beta" | "development";

export interface UpdateConfig {
  channel: UpdateChannel;
  autoCheckOnStartup: boolean;
  endpointOverride?: string | null;
}

export interface UpdateCheckResult {
  available: boolean;
  currentVersion: string;
  latestVersion: string | null;
  releaseNotes: string | null;
  publishedAt: string | null;
  blockedByLocalOnly: boolean;
  message: string;
}

export interface UpdateProgressEvent {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number;
  finished: boolean;
}

export type DiagnosticStatus = "pass" | "warn" | "fail";

export interface DiagnosticCheck {
  id: string;
  category: string;
  label: string;
  status: DiagnosticStatus;
  detail: string;
  remediationHint?: string | null;
  osSettingsTarget?: string | null;
}

export interface DoctorReport {
  passed: number;
  warned: number;
  failed: number;
  checks: DiagnosticCheck[];
}
