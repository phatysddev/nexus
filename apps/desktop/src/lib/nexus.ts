import { invoke } from "@tauri-apps/api/core";

export type BudgetLevel = "normal" | "downgrade" | "pause" | "exhausted";

export interface BudgetStatus {
  provider: string;
  month: string;
  spentUsd: number;
  capUsd: number | null;
  fraction: number;
  level: BudgetLevel;
}

export type AgentArchetype = "native" | "external" | "generative";
export type AutonomyLevel = "manual" | "adaptive" | "autonomous";

export interface AgentSummary {
  name: string;
  description: string;
  archetype: AgentArchetype;
  enabled: boolean;
  provider: string | null;
  tier: string | null;
  model: string | null;
  triageModel: string | null;
  temperature: number | null;
  promptEnhancerModel: string | null;
  imageModel: string | null;
  stylePrompt: string | null;
  styleReferences: string[];
  brain: string[];
  systemPrompt: string;
  sourcePath: string;
  category: string | null;
  outputType: string | null;
  capabilities: string[];
  routingExamples: string[];
  aspectRatio: string | null;
  outputFormat: string | null;
  preferredCurrency: string | null;
  includeSourceReferences: boolean | null;
  reportUncertainty: boolean | null;
  autonomy: AutonomyLevel | null;
  maxToolCalls: number | null;
  maxDurationMins: number | null;
  executionBudgetUsd: number | null;
  mcpServers: string[];
  toolPermissions: Record<string, ToolPermission>;
  background: string | null;
  imagesPerRun: number | null;
  outputDestination: string | null;
  referenceImagePolicy: string | null;
  generationBudgetCap: string | null;
}

export interface SaveAgentInput {
  name: string;
  description: string;
  archetype?: AgentArchetype;
  provider?: string | null;
  tier?: string | null;
  model?: string | null;
  triageModel?: string | null;
  temperature?: number | null;
  promptEnhancerModel?: string | null;
  imageModel?: string | null;
  stylePrompt?: string | null;
  styleReferences?: string[];
  enabled?: boolean;
  brain?: string[];
  systemPrompt: string;
  category?: string | null;
  outputType?: string | null;
  capabilities?: string[];
  routingExamples?: string[];
  aspectRatio?: string | null;
  outputFormat?: string | null;
  preferredCurrency?: string | null;
  includeSourceReferences?: boolean | null;
  reportUncertainty?: boolean | null;
  autonomy?: AutonomyLevel | null;
  maxToolCalls?: number | null;
  maxDurationMins?: number | null;
  executionBudgetUsd?: number | null;
  mcpServers?: string[];
  toolPermissions?: Record<string, ToolPermission>;
  background?: string | null;
  imagesPerRun?: number | null;
  outputDestination?: string | null;
  referenceImagePolicy?: string | null;
  generationBudgetCap?: string | null;
}

export type BrainScope = "personal" | "agents" | "projects";

export interface MemoryEntry {
  path: string;
  title: string;
  scope: BrainScope;
  content: string;
  updatedAtUnix: number;
}

export interface SaveMemoryInput {
  path?: string;
  scope?: BrainScope;
  filename?: string;
  content: string;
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

export interface ChatMessage {
  role: "system" | "user" | "assistant";
  content: string;
}

export interface ChatOutput {
  content: string;
  model: string;
  requestedTier: string;
  tier: string;
  brainSources: string[];
  inputTokens: number;
  cachedTokens: number;
  outputTokens: number;
  costUsd: number;
  fellBack: boolean;
}

export interface ToolCallTrace {
  serverId: string;
  toolName: string;
  status: string;
  sourceCount: number | null;
  summary: string;
}

export interface SourceCitation {
  label: string;
  count: number;
  serverId: string;
}

export interface AgentRunOutput {
  agent: string;
  content: string;
  model: string;
  tier: string;
  imageModel: string | null;
  imageMimeType: string | null;
  enhancedPrompt: string | null;
  imageDataUrl: string | null;
  artifactPath: string | null;
  brainSources: string[];
  inputTokens: number;
  cachedTokens: number;
  outputTokens: number;
  costUsd: number;
  fellBack: boolean;
  statusMessage: string | null;
  toolCalls: ToolCallTrace[];
  citations: SourceCitation[];
  pendingApprovals: ApprovalRecord[];
}

export type RiskLevel = "high" | "medium";
export type ApprovalStatus =
  | "pending"
  | "approved_once"
  | "approved_scoped"
  | "denied";
export type ApprovalDecision = "approve_once" | "approve_scoped" | "deny";

export interface ApprovalRecord {
  id: number;
  runId: string;
  agentId: string;
  projectName: string;
  serverId: string;
  toolName: string;
  actionLabel: string;
  destination: string;
  riskLevel: RiskLevel;
  status: ApprovalStatus;
  payloadJson: string;
  createdAt: number;
  resolvedAt: number | null;
}

export interface ApprovalResolutionResult {
  approval: ApprovalRecord;
  executed: boolean;
  executionOutcome: string;
  toolResult: Record<string, unknown> | null;
}

export interface SyntheticTestCheck {
  label: string;
  passed: boolean;
  detail: string;
}

export interface NativeSyntheticTestRequest {
  agentName: string;
  prompt: string;
  preferredCurrency?: string | null;
  mcpServers: string[];
  toolPermissions: Record<string, ToolPermission>;
  maxToolCalls?: number | null;
  executionBudgetUsd?: number | null;
}

export interface NativeSyntheticTestResult {
  passed: boolean;
  previewMarkdown: string;
  statusMessage: string;
  totalMonthlyThb: number;
  currency: string;
  checks: SyntheticTestCheck[];
  citations: SourceCitation[];
  toolCalls: ToolCallTrace[];
}

export interface RunGenerativeAgentInput {
  conversationId?: string;
  agentName?: string;
  prompt: string;
  history?: ChatMessage[];
  temporary?: boolean;
  systemPrompt?: string;
  stylePrompt?: string;
  promptEnhancerModel?: string;
  imageModel?: string;
  brain?: string[];
  artifactSubdir?: string;
  size?: string;
}

export type ToolPermission = "allow" | "ask" | "deny";

export interface PermissionSummary {
  allow: number;
  ask: number;
  deny: number;
}

export interface McpServerSummary {
  id: string;
  label: string;
  description: string;
  enabled: boolean;
  synthetic: boolean;
  command: string | null;
  args: string[];
  env: Record<string, string>;
  permissions: Record<string, ToolPermission>;
  defaultPermission: ToolPermission;
  status: "connected" | "disabled" | "unconfigured" | string;
  permissionSummary: PermissionSummary;
}

export interface McpTool {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
  permission: ToolPermission;
}

export interface McpConnectionTestResult {
  serverId: string;
  ok: boolean;
  mode: string;
  latencyMs: number;
  protocolVersion: string | null;
  serverInfo: string | null;
  toolCount: number;
  message: string;
}

export interface UpdateMcpServerInput {
  serverId: string;
  label: string | null;
  description: string | null;
  enabled: boolean;
  synthetic: boolean;
  command: string | null;
  args: string[];
  env: Record<string, string>;
  permissions: Record<string, ToolPermission>;
  defaultPermission: ToolPermission;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getCoreVersion(): Promise<string> {
  return invoke<string>("core_version");
}

export async function getConfigDir(): Promise<string> {
  return invoke<string>("get_config_dir");
}

export async function openConfigDir(): Promise<string> {
  return invoke<string>("open_config_dir");
}

export async function revealArtifact(path: string): Promise<void> {
  return invoke<void>("reveal_artifact", { path });
}

export async function listAgents(): Promise<AgentSummary[]> {
  return invoke<AgentSummary[]>("list_agents");
}

export async function saveAgent(input: SaveAgentInput): Promise<AgentSummary> {
  return invoke<AgentSummary>("save_agent", { input });
}

export async function listMemories(scope?: BrainScope): Promise<MemoryEntry[]> {
  return invoke<MemoryEntry[]>("list_memories", { scope: scope ?? null });
}

export async function saveMemory(input: SaveMemoryInput): Promise<MemoryEntry> {
  return invoke<MemoryEntry>("save_memory", { input });
}

export async function deleteMemory(path: string): Promise<void> {
  return invoke<void>("delete_memory", { path });
}

export async function getBudgetStatus(): Promise<BudgetStatus[]> {
  return invoke<BudgetStatus[]>("get_budget_status");
}

export async function getProvidersStatus(): Promise<ProvidersStatus> {
  return invoke<ProvidersStatus>("get_providers_status");
}

export async function testProviderConnection(
  provider: string,
): Promise<ProviderTestResult> {
  return invoke<ProviderTestResult>("test_provider_connection", { provider });
}

export async function sendChat(params: {
  conversationId: string;
  messages: ChatMessage[];
  tier?: string;
  model?: string;
  temporary?: boolean;
}): Promise<ChatOutput> {
  return invoke<ChatOutput>("chat", { input: params });
}

export async function runAgent(params: {
  conversationId: string;
  agentName: string;
  prompt: string;
  history: ChatMessage[];
  temporary?: boolean;
}): Promise<AgentRunOutput> {
  return invoke<AgentRunOutput>("run_agent", { input: params });
}

export async function runGenerativeAgent(
  input: RunGenerativeAgentInput,
): Promise<AgentRunOutput> {
  return invoke<AgentRunOutput>("run_generative_agent", { input });
}

export async function testNativeAgent(
  input: NativeSyntheticTestRequest,
): Promise<NativeSyntheticTestResult> {
  return invoke<NativeSyntheticTestResult>("test_native_agent", { input });
}

export async function listMcpServers(): Promise<McpServerSummary[]> {
  return invoke<McpServerSummary[]>("list_mcp_servers");
}

export async function testMcpConnection(
  serverId: string,
): Promise<McpConnectionTestResult> {
  return invoke<McpConnectionTestResult>("test_mcp_connection", { serverId });
}

export async function listMcpTools(serverId: string): Promise<McpTool[]> {
  return invoke<McpTool[]>("list_mcp_tools", { serverId });
}

export async function updateMcpServerConfig(
  input: UpdateMcpServerInput,
): Promise<McpServerSummary> {
  return invoke<McpServerSummary>("update_mcp_server_config", { input });
}

export async function listApprovals(
  status?: "pending" | "history" | "all",
): Promise<ApprovalRecord[]> {
  return invoke<ApprovalRecord[]>("list_approvals", { status: status ?? null });
}

export async function getPendingApprovalCount(): Promise<number> {
  return invoke<number>("get_pending_approval_count");
}

export async function resolveApproval(
  id: number,
  decision: ApprovalDecision,
): Promise<ApprovalResolutionResult> {
  return invoke<ApprovalResolutionResult>("resolve_approval", { id, decision });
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

export interface ScheduledJobView {
  id: string;
  label: string;
  agentId: string;
  cron: string;
  prompt: string;
  enabled: boolean;
  lastStatus: string | null;
  lastRunAt: number | null;
  lastSummary: string | null;
}

export interface ActivityRecord {
  id: number;
  ts: number;
  kind: string;
  agentId: string;
  title: string;
  detail: string;
  status: string;
}

export interface JobRunRecord {
  id: number;
  jobId: string;
  agentId: string;
  cron: string;
  status: string;
  summary: string;
  startedAt: number;
  finishedAt: number;
}

export interface OverviewSummary {
  tasksToday: number;
  agentsWorking: number;
  pendingApprovals: number;
  scheduledJobs: ScheduledJobView[];
  recentActivity: ActivityRecord[];
  pendingApprovalItems: ApprovalRecord[];
}

export async function getNotificationsConfig(): Promise<NotificationsConfig> {
  return invoke<NotificationsConfig>("get_notifications_config");
}

export async function updateNotificationsConfig(
  input: NotificationsConfig,
): Promise<NotificationsConfig> {
  return invoke<NotificationsConfig>("update_notifications_config", { input });
}

export async function sendTestNotification(): Promise<NotificationTestResult> {
  return invoke<NotificationTestResult>("send_test_notification");
}

export async function getOverviewSummary(): Promise<OverviewSummary> {
  return invoke<OverviewSummary>("get_overview_summary");
}

export async function runScheduledJobNow(jobId: string): Promise<JobRunRecord> {
  return invoke<JobRunRecord>("run_scheduled_job_now", { jobId });
}
