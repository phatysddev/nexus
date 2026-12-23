import type { AgentDraftSuggestion, DraftAgentRequest, NativePromptTest } from "../types/agent";
import type { Worktree, WorktreeDiff, WorktreeStrategy } from "../types/worktree";
import { invoke as invokeCommand } from "@tauri-apps/api/core";
import { listen as listenEvent } from "@tauri-apps/api/event";
import type {
  AdapterConnectionTestResult,
  AdapterDetectionResult,
  AgentSummary,
  ExternalAdapterConfig,
  ExternalAdapterKind,
  ReferenceImageEntry,
  ReferencePrivacyTier,
  SandboxValidationResult,
  SaveAgentInput,
} from "../types/agent";
import type {
  ApprovalDecision,
  ApprovalDelivery,
  ApprovalRecord,
  ApprovalResolutionResult,
  AuditLogPage,
  AuditLogQuery,
  ScopedApprovalConfigInput,
  ScopedApprovalRule,
} from "../types/approval";
import type {
  BrainIndexStatus,
  BrainIndexSyncReport,
  BrainScope,
  BrainSearchHit,
  MemoryConfig,
  MemoryEntry,
  SaveMemoryInput,
  SearchBrainInput,
  UpdateMemorySearchSettingsInput,
} from "../types/brain";
import type {
  ActiveSessionResolution,
  AgentRunOutput,
  AutoRoutingSettings,
  ArtifactRecord,
  ChatInput,
  ChatOutput,
  ChatThreadDetail,
  ChatThreadSummary,
  GenerateVariantsInput,
  GenerateVariantsOutput,
  RunAgentInput,
  RunGenerativeAgentInput,
  RoutingDecision,
  UploadReferenceImageInput,
} from "../types/chat";
import type {
  BuiltinToolsSettings,
  GoogleAuthStatus,
  GoogleOAuthCompletedEvent,
  McpConnectionTestResult,
  McpServerMode,
  McpServerSummary,
  McpTool,
  NativeSyntheticTestRequest,
  UpdateBuiltinToolsSettingsInput,
  NativeSyntheticTestResult,
  StartGoogleOAuthInput,
  StartGoogleOAuthResponse,
  UpdateMcpServerInput,
} from "../types/mcp";
import type { JobRunRecord, OverviewSummary } from "../types/overview";
import type { Project, SaveProjectInput, WorkspaceAccess } from "../types/project";
import type {
  BackupConfig,
  BackupInfo,
  BackupInspection,
  BackupResult,
  BudgetStatus,
  CacheClearResult,
  ConfigureProviderInput,
  DeleteLocalDataResult,
  DoctorReport,
  EmergencyStopReport,
  ExportPersonalDataResult,
  ModelPingResult,
  NotificationsConfig,
  NotificationTestResult,
  OllamaModelsResult,
  PingProviderModelInput,
  PreferencesConfig,
  PrivacySettings,
  ProvidersStatus,
  ProviderTestResult,
  QuickBarHandoff,
  RemoteRuntimeSummary,
  RemoteRuntimeTestResult,
  RestoreResult,
  RuntimeConfig,
  RuntimeLogEntry,
  RuntimeStatus,
  SandboxConfig,
  SandboxStatusResponse,
  SaveRemoteRuntimeInput,
  StorageBreakdown,
  SystemInfo,
  UpdateBudgetGuardInput,
  UpdateCheckResult,
  UpdateConfig,
  UpdateProgressEvent,
  CatalogModel,
  UpdatePrivacyRoutingInput,
} from "../types/settings";
import type {
  CreateTaskInput,
  GoalDispatchResult,
  PlanAndDispatchInput,
  SaveSprintInput,
  SprintRecord,
  TaskLogEvent,
  TaskRecord,
  TaskRunRecord,
  UpdateTaskInput,
} from "../types/task";

interface RuntimeEvents {
  "approval:created": ApprovalRecord;
  "approval:resolved": ApprovalDelivery;
  "activity:updated": null;
  "brain:index_updated": BrainIndexSyncReport;
  "chat:agent_routed": { conversationId: string; routingDecision: RoutingDecision };
  "chat:delta": { conversationId: string; delta: string };
  "job:completed": JobRunRecord;
  "task:updated": TaskRecord;
  "task:log": TaskLogEvent;
  "runtime:emergency_stopped": EmergencyStopReport;
  "quickbar:handoff": QuickBarHandoff;
  "mcp:oauth_completed": GoogleOAuthCompletedEvent;
  "runtime:status": string;
  "updater:progress": UpdateProgressEvent;
}

function ipcError(reason: unknown): string {
  if (reason instanceof Error) return reason.message;
  if (reason && typeof reason === "object" && "message" in reason) {
    return String(reason.message);
  }
  return String(reason);
}

export interface PathSelection {
  path: string;
  token: string;
}

type Command<Result, Args = undefined> = {
  result: Result;
  args: Args extends undefined ? [] : [Args];
};

interface Commands {
  core_version: Command<string>;
  get_config_dir: Command<string>;
  open_config_dir: Command<string>;
  reveal_artifact: Command<void, { path: string }>;
  list_agents: Command<AgentSummary[]>;
  save_agent: Command<AgentSummary, { input: SaveAgentInput }>;
  draft_agent_from_prompt: Command<AgentDraftSuggestion, { input: DraftAgentRequest }>;
  preview_agent_markdown: Command<string, { input: SaveAgentInput }>;
  preview_studio_route: Command<RoutingDecision, { prompt: string; input: SaveAgentInput; localOnly?: boolean }>;
  test_studio_external: Command<SandboxValidationResult, { projectId: string; input: SaveAgentInput }>;
  test_studio_native: Command<{ content: string; model: string; awaiting_approval: boolean }, { input: NativePromptTest }>;
  delete_agent: Command<void, { name: string }>;
  preview_agent_route: Command<RoutingDecision, { prompt: string; localOnly?: boolean; input?: SaveAgentInput }>;
  reindex_agent_routing: Command<{ documentsChanged: number; vectorsAdded: number }>;
  get_auto_routing: Command<AutoRoutingSettings>;
  update_auto_routing: Command<AutoRoutingSettings, { input: AutoRoutingSettings }>;
  upload_agent_reference_image: Command<
    ReferenceImageEntry,
    { input: UploadReferenceImageInput; selectionToken?: string | null; stageOnly?: boolean }
  >;
  preview_agent_reference_image: Command<string, { relativePath: string }>;
  delete_agent_reference_image: Command<void, { agentId: string; refId: string }>;
  update_reference_privacy_tier: Command<
    ReferenceImageEntry,
    { agentId: string; refId: string; privacyTier: ReferencePrivacyTier }
  >;
  list_memories: Command<MemoryEntry[], { scope: BrainScope | null }>;
  save_memory: Command<MemoryEntry, { input: SaveMemoryInput }>;
  delete_memory: Command<void, { path: string }>;
  search_brain: Command<BrainSearchHit[], { input: SearchBrainInput }>;
  get_brain_index_status: Command<BrainIndexStatus>;
  reindex_brain: Command<BrainIndexSyncReport>;
  update_memory_search_settings: Command<MemoryConfig, { input: UpdateMemorySearchSettingsInput }>;
  get_budget_status: Command<BudgetStatus[]>;
  get_providers_status: Command<ProvidersStatus>;
  test_provider_connection: Command<
    ProviderTestResult,
    { provider: string; baseUrl?: string | null; apiKeyOverride?: string | null }
  >;
  ping_provider_model: Command<ModelPingResult, { input: PingProviderModelInput }>;
  list_ollama_models: Command<OllamaModelsResult>;
  list_provider_models: Command<CatalogModel[], { provider: string; refresh: boolean }>;
  clear_provider_api_key: Command<ProvidersStatus, { provider: string }>;
  update_privacy_routing_flags: Command<ProvidersStatus, { input: UpdatePrivacyRoutingInput }>;
  configure_provider: Command<ProvidersStatus, { input: ConfigureProviderInput }>;
  update_budget_guard_config: Command<ProvidersStatus, { input: UpdateBudgetGuardInput }>;
  chat: Command<ChatOutput, { input: ChatInput }>;
  resolve_active_chat_session: Command<ActiveSessionResolution>;
  list_chat_threads: Command<
    ChatThreadSummary[],
    { query: string | null; limit: number | null }
  >;
  get_chat_thread: Command<ChatThreadDetail | null, { threadId: string }>;
  delete_chat_thread: Command<boolean, { threadId: string }>;
  run_agent: Command<AgentRunOutput, { input: RunAgentInput }>;
  run_generative_agent: Command<AgentRunOutput, { input: RunGenerativeAgentInput }>;
  list_artifacts: Command<ArtifactRecord[], { agentId: string | null; limit: number | null }>;
  generate_asset_variants: Command<
    GenerateVariantsOutput,
    { input: GenerateVariantsInput; selectionTokens?: string[] | null }
  >;
  save_artifact_as: Command<
    string,
    { artifactPath: string; destinationPath: string; selectionToken?: string | null }
  >;
  test_native_agent: Command<NativeSyntheticTestResult, { input: NativeSyntheticTestRequest }>;
  list_mcp_servers: Command<McpServerSummary[]>;
  test_mcp_connection: Command<McpConnectionTestResult, { serverId: string }>;
  list_mcp_tools: Command<McpTool[], { serverId: string }>;
  update_mcp_server_config: Command<McpServerSummary, { input: UpdateMcpServerInput }>;
  start_google_oauth: Command<StartGoogleOAuthResponse, { input: StartGoogleOAuthInput | null }>;
  get_google_auth_status: Command<GoogleAuthStatus>;
  disconnect_google_oauth: Command<GoogleAuthStatus>;
  set_plugin_mode: Command<McpServerSummary, { serverId: string; mode: McpServerMode }>;
  get_approval_deliveries: Command<ApprovalDelivery[], { ids: number[] }>;
  list_approvals: Command<
    ApprovalRecord[],
    {
      status: "pending" | "history" | "all" | null;
      origin?: ApprovalRecord["origin"] | "all" | null;
    }
  >;
  get_pending_approval_count: Command<number>;
  get_pending_autonomous_count: Command<number>;
  list_worktrees: Command<Worktree[]>;
  get_worktree_diff: Command<WorktreeDiff, { runId: string }>;
  cleanup_worktree: Command<void, { runId: string }>;
  resolve_approval: Command<
    ApprovalResolutionResult,
    {
      id: number;
      decision: ApprovalDecision;
      strategy?: WorktreeStrategy;
      scopedConfig?: ScopedApprovalConfigInput | null;
    }
  >;
  list_scoped_approvals: Command<ScopedApprovalRule[], { includeInactive?: boolean }>;
  revoke_scoped_approval: Command<ScopedApprovalRule, { id: string }>;
  revoke_all_scoped_approvals: Command<number>;
  query_audit_log: Command<AuditLogPage, { query: AuditLogQuery }>;
  export_audit_log: Command<string, { query: AuditLogQuery; format: "json" | "csv" }>;
  get_notifications_config: Command<NotificationsConfig>;
  update_notifications_config: Command<NotificationsConfig, { input: NotificationsConfig }>;
  send_test_notification: Command<NotificationTestResult>;
  get_overview_summary: Command<OverviewSummary>;
  run_scheduled_job_now: Command<JobRunRecord, { jobId: string }>;
  list_projects: Command<Project[]>;
  save_project: Command<Project, { input: SaveProjectInput }>;
  delete_project: Command<void, { id: string }>;
  pick_directory: Command<string | null>;
  detect_external_adapter: Command<
    AdapterDetectionResult,
    { adapter: ExternalAdapterKind; executablePath: string | null; synthetic?: boolean }
  >;
  test_external_adapter: Command<
    AdapterConnectionTestResult,
    { adapter: ExternalAdapterKind; executablePath: string | null; synthetic?: boolean }
  >;
  validate_external_sandbox: Command<
    SandboxValidationResult,
    {
      adapter: ExternalAdapterKind;
      workspacePath: string | null;
      workspaceAccess: WorkspaceAccess | null;
      executablePath: string | null;
      synthetic?: boolean;
    }
  >;
  list_tasks: Command<TaskRecord[]>;
  create_task: Command<TaskRecord, { input: CreateTaskInput }>;
  update_task: Command<TaskRecord, { id: string; input: UpdateTaskInput }>;
  move_task_status: Command<TaskRecord, { id: string; status: string; position?: number | null }>;
  accept_task: Command<TaskRecord, { id: string }>;
  list_sprints: Command<SprintRecord[], { projectId: string | null }>;
  save_sprint: Command<SprintRecord, { input: SaveSprintInput }>;
  plan_and_dispatch_goal: Command<
    GoalDispatchResult,
    { input: PlanAndDispatchInput }
  >;
  cancel_task_run: Command<TaskRecord, { taskId: string }>;
  get_task_logs: Command<TaskRunRecord[], { taskId: string }>;
  get_runtime_status: Command<RuntimeStatus>;
  get_runtime_logs: Command<RuntimeLogEntry[], { filter: string | null }>;
  emergency_stop_all: Command<EmergencyStopReport>;
  restart_bridge: Command<RuntimeStatus>;
  run_adapter_preflight: Command<
    AdapterDetectionResult[],
    { adapter: ExternalAdapterKind | null; executablePath: string | null; synthetic?: boolean }
  >;
  update_external_adapter_config: Command<
    ExternalAdapterConfig,
    {
      adapter: ExternalAdapterKind;
      executablePath: string | null;
      extraArgs: string[];
      gracefulShutdownSecs: number | null;
    }
  >;
  open_run_log: Command<string, { runId: string }>;
  update_runtime_settings: Command<RuntimeConfig, { input: RuntimeConfig }>;
  get_sandbox_status: Command<SandboxStatusResponse>;
  update_sandbox_settings: Command<SandboxConfig, { input: SandboxConfig }>;
  list_remote_runtimes: Command<RemoteRuntimeSummary[]>;
  save_remote_runtime: Command<RemoteRuntimeSummary, { input: SaveRemoteRuntimeInput }>;
  delete_remote_runtime: Command<void, { id: string }>;
  test_remote_runtime: Command<RemoteRuntimeTestResult, { id: string }>;
  get_privacy_settings: Command<PrivacySettings>;
  update_privacy_settings: Command<PrivacySettings, { input: PrivacySettings }>;
  get_builtin_tools_settings: Command<BuiltinToolsSettings>;
  update_builtin_tools_settings: Command<
    BuiltinToolsSettings,
    { input: UpdateBuiltinToolsSettingsInput }
  >;
  hide_quickbar: Command<void>;
  handoff_to_main: Command<
    void,
    { route: string; prompt: string | null; agent: string | null }
  >;
  get_storage_breakdown: Command<StorageBreakdown>;
  pick_open_file: Command<PathSelection | null, { kind: "image" | "backup" }>;
  pick_save_path: Command<PathSelection | null, { defaultName?: string | null }>;
  create_backup: Command<BackupResult, { destPath?: string | null; selectionToken?: string | null }>;
  list_backups: Command<BackupInfo[]>;
  inspect_backup: Command<BackupInspection, { archivePath: string; selectionToken?: string | null }>;
  restore_backup: Command<RestoreResult, { archivePath: string; selectionToken?: string | null }>;
  export_personal_data: Command<
    ExportPersonalDataResult,
    { destPath?: string | null; selectionToken?: string | null }
  >;
  get_backup_settings: Command<BackupConfig>;
  update_backup_settings: Command<BackupConfig, { input: BackupConfig }>;
  get_preferences: Command<PreferencesConfig>;
  update_preferences: Command<PreferencesConfig, { input: PreferencesConfig }>;
  update_quickbar_shortcut: Command<PreferencesConfig, { shortcut: string }>;
  delete_all_local_data: Command<DeleteLocalDataResult, { confirmPhrase: string }>;
  clear_cache: Command<CacheClearResult>;
  get_system_info: Command<SystemInfo>;
  get_update_settings: Command<UpdateConfig>;
  update_update_settings: Command<UpdateConfig, { input: UpdateConfig }>;
  check_for_updates: Command<UpdateCheckResult, { manual: boolean | null }>;
  download_and_install_update: Command<void>;
  restart_app: Command<void>;
  run_system_doctor: Command<DoctorReport>;
  open_os_settings: Command<void, { target: string }>;
  open_external_url: Command<void, { url: string }>;
}

async function invoke<K extends keyof Commands>(
  command: K,
  ...args: Commands[K]["args"]
): Promise<Commands[K]["result"]> {
  try {
    return await invokeCommand<Commands[K]["result"]>(command, args[0]);
  } catch (error) {
    throw ipcError(error);
  }
}

// StrictMode can dispose an effect before Tauri resolves its listener handle.
export function subscribe<K extends keyof RuntimeEvents>(
  event: K,
  receive: (payload: RuntimeEvents[K]) => void,
): () => void {
  let disposed = false;
  const registration = listenEvent<RuntimeEvents[K]>(event, ({ payload }) => {
    if (!disposed) receive(payload);
  }).catch((reason: unknown) => {
    console.warn(`Unable to subscribe to ${event}`, ipcError(reason));
  });
  return () => {
    if (disposed) return;
    disposed = true;
    void registration.then((unlisten) => unlisten?.());
  };
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getCoreVersion(): Promise<string> {
  return invoke("core_version");
}

export async function getConfigDir(): Promise<string> {
  return invoke("get_config_dir");
}

export async function openConfigDir(): Promise<string> {
  return invoke("open_config_dir");
}

export async function revealArtifact(path: string): Promise<void> {
  return invoke("reveal_artifact", { path });
}

export async function listAgents(): Promise<AgentSummary[]> {
  return invoke("list_agents");
}

export async function deleteAgent(name: string): Promise<void> {
  return invoke("delete_agent", { name });
}

export async function saveAgent(input: SaveAgentInput): Promise<AgentSummary> {
  return invoke("save_agent", { input });
}

export function previewAgentRoute(prompt: string, localOnly?: boolean, input?: SaveAgentInput): Promise<RoutingDecision> {
  return invoke("preview_agent_route", { prompt, localOnly, input });
}

export function reindexAgentRouting() {
  return invoke("reindex_agent_routing");
}

export function getAutoRouting() {
  return invoke("get_auto_routing");
}

export function updateAutoRouting(input: AutoRoutingSettings) {
  return invoke("update_auto_routing", { input });
}

export async function uploadAgentReferenceImage(
  input: UploadReferenceImageInput,
  selectionToken?: string | null,
  stageOnly = false,
): Promise<ReferenceImageEntry> {
  return invoke("upload_agent_reference_image", {
    input,
    selectionToken: selectionToken ?? null,
    stageOnly,
  });
}

export async function deleteAgentReferenceImage(
  agentId: string,
  refId: string,
): Promise<void> {
  return invoke("delete_agent_reference_image", { agentId, refId });
}

export async function updateReferencePrivacyTier(
  agentId: string,
  refId: string,
  privacyTier: ReferencePrivacyTier,
): Promise<ReferenceImageEntry> {
  return invoke("update_reference_privacy_tier", { agentId, refId, privacyTier });
}

export async function listMemories(scope?: BrainScope): Promise<MemoryEntry[]> {
  return invoke("list_memories", { scope: scope ?? null });
}

export async function saveMemory(input: SaveMemoryInput): Promise<MemoryEntry> {
  return invoke("save_memory", { input });
}

export async function deleteMemory(path: string): Promise<void> {
  return invoke("delete_memory", { path });
}

export async function searchBrain(
  input: SearchBrainInput,
): Promise<BrainSearchHit[]> {
  return invoke("search_brain", { input });
}

export async function getBrainIndexStatus(): Promise<BrainIndexStatus> {
  return invoke("get_brain_index_status");
}

export async function reindexBrain(): Promise<BrainIndexSyncReport> {
  return invoke("reindex_brain");
}

export async function updateMemorySearchSettings(
  input: UpdateMemorySearchSettingsInput,
): Promise<MemoryConfig> {
  return invoke("update_memory_search_settings", { input });
}

export async function getBudgetStatus(): Promise<BudgetStatus[]> {
  return invoke("get_budget_status");
}

export async function getProvidersStatus(): Promise<ProvidersStatus> {
  return invoke("get_providers_status");
}

export async function testProviderConnection(
  provider: string,
  options?: { baseUrl?: string | null; apiKeyOverride?: string | null },
): Promise<ProviderTestResult> {
  return invoke("test_provider_connection", {
    provider,
    baseUrl: options?.baseUrl ?? null,
    apiKeyOverride: options?.apiKeyOverride ?? null,
  });
}

export async function pingProviderModel(
  input: PingProviderModelInput,
): Promise<ModelPingResult> {
  return invoke("ping_provider_model", { input });
}

export async function listProviderModels(provider: string, refresh: boolean): Promise<CatalogModel[]> {
  return invoke("list_provider_models", { provider, refresh });
}

export async function clearProviderApiKey(provider: string): Promise<ProvidersStatus> {
  return invoke("clear_provider_api_key", { provider });
}

export async function listOllamaModels(): Promise<OllamaModelsResult> {
  return invoke("list_ollama_models");
}

export async function updatePrivacyRoutingFlags(
  input: UpdatePrivacyRoutingInput,
): Promise<ProvidersStatus> {
  return invoke("update_privacy_routing_flags", { input });
}

export async function configureProvider(
  input: ConfigureProviderInput,
): Promise<ProvidersStatus> {
  return invoke("configure_provider", { input });
}

export async function updateBudgetGuardConfig(
  input: UpdateBudgetGuardInput,
): Promise<ProvidersStatus> {
  return invoke("update_budget_guard_config", { input });
}

export async function sendChat(params: ChatInput): Promise<ChatOutput> {
  return invoke("chat", { input: params });
}

export async function resolveActiveChatSession(): Promise<ActiveSessionResolution> {
  return invoke("resolve_active_chat_session");
}

export async function listChatThreads(params?: {
  query?: string | null;
  limit?: number | null;
}): Promise<ChatThreadSummary[]> {
  return invoke("list_chat_threads", {
    query: params?.query ?? null,
    limit: params?.limit ?? null,
  });
}

export async function getChatThread(threadId: string): Promise<ChatThreadDetail | null> {
  return invoke("get_chat_thread", { threadId });
}

export async function deleteChatThread(threadId: string): Promise<boolean> {
  return invoke("delete_chat_thread", { threadId });
}

export async function runAgent(params: RunAgentInput): Promise<AgentRunOutput> {
  return invoke("run_agent", { input: params });
}

export async function runGenerativeAgent(
  input: RunGenerativeAgentInput,
): Promise<AgentRunOutput> {
  return invoke("run_generative_agent", {
    input: { ...input, localOnly: input.localOnly ?? false },
  });
}

export async function listArtifacts(params?: {
  agentId?: string | null;
  limit?: number | null;
}): Promise<ArtifactRecord[]> {
  return invoke("list_artifacts", {
    agentId: params?.agentId ?? null,
    limit: params?.limit ?? null,
  });
}

export async function generateAssetVariants(
  input: GenerateVariantsInput,
): Promise<GenerateVariantsOutput> {
  return invoke("generate_asset_variants", { input });
}

export async function saveArtifactAs(
  artifactPath: string,
  destinationPath: string,
  selectionToken?: string | null,
): Promise<string> {
  return invoke("save_artifact_as", {
    artifactPath,
    destinationPath,
    selectionToken: selectionToken ?? null,
  });
}

export async function testNativeAgent(
  input: NativeSyntheticTestRequest,
): Promise<NativeSyntheticTestResult> {
  return invoke("test_native_agent", { input });
}

export async function listMcpServers(): Promise<McpServerSummary[]> {
  return invoke("list_mcp_servers");
}

export async function testMcpConnection(
  serverId: string,
): Promise<McpConnectionTestResult> {
  return invoke("test_mcp_connection", { serverId });
}

export async function listMcpTools(serverId: string): Promise<McpTool[]> {
  return invoke("list_mcp_tools", { serverId });
}

export async function updateMcpServerConfig(
  input: UpdateMcpServerInput,
): Promise<McpServerSummary> {
  return invoke("update_mcp_server_config", { input });
}

export async function startGoogleOAuth(
  input?: StartGoogleOAuthInput,
): Promise<StartGoogleOAuthResponse> {
  return invoke("start_google_oauth", { input: input ?? null });
}

export async function getGoogleAuthStatus(): Promise<GoogleAuthStatus> {
  return invoke("get_google_auth_status");
}

export async function disconnectGoogleOAuth(): Promise<GoogleAuthStatus> {
  return invoke("disconnect_google_oauth");
}

export async function setPluginMode(
  serverId: string,
  mode: McpServerMode,
): Promise<McpServerSummary> {
  return invoke("set_plugin_mode", { serverId, mode });
}

export async function listApprovals(
  status?: "pending" | "history" | "all",
  origin?: ApprovalRecord["origin"] | "all",
): Promise<ApprovalRecord[]> {
  return invoke("list_approvals", { status: status ?? null, origin: origin ?? null });
}

export async function getPendingApprovalCount(): Promise<number> {
  return invoke("get_pending_approval_count");
}

export async function getPendingAutonomousCount(): Promise<number> {
  return invoke("get_pending_autonomous_count");
}

export const listWorktrees = () => invoke("list_worktrees");
export const getWorktreeDiff = (runId: string) => invoke("get_worktree_diff", { runId });
export const cleanupWorktree = (runId: string) => invoke("cleanup_worktree", { runId });

export const getApprovalDeliveries = (ids: number[]) => invoke("get_approval_deliveries", { ids });

export async function resolveApproval(
  id: number,
  decision: ApprovalDecision,
  strategy?: WorktreeStrategy,
  scopedConfig?: ScopedApprovalConfigInput | null,
): Promise<ApprovalResolutionResult> {
  return invoke("resolve_approval", { id, decision, strategy, scopedConfig });
}

export async function listScopedApprovals(
  includeInactive = false,
): Promise<ScopedApprovalRule[]> {
  return invoke("list_scoped_approvals", { includeInactive });
}

export async function revokeScopedApproval(
  id: string,
): Promise<ScopedApprovalRule> {
  return invoke("revoke_scoped_approval", { id });
}

export async function revokeAllScopedApprovals(): Promise<number> {
  return invoke("revoke_all_scoped_approvals");
}

export async function queryAuditLog(
  query: AuditLogQuery = {},
): Promise<AuditLogPage> {
  return invoke("query_audit_log", { query });
}

export async function exportAuditLog(
  query: AuditLogQuery,
  format: "json" | "csv",
): Promise<string> {
  return invoke("export_audit_log", { query, format });
}

export async function getNotificationsConfig(): Promise<NotificationsConfig> {
  return invoke("get_notifications_config");
}

export async function updateNotificationsConfig(
  input: NotificationsConfig,
): Promise<NotificationsConfig> {
  return invoke("update_notifications_config", { input });
}

export async function sendTestNotification(): Promise<NotificationTestResult> {
  return invoke("send_test_notification");
}

export async function getOverviewSummary(): Promise<OverviewSummary> {
  return invoke("get_overview_summary");
}

export async function runScheduledJobNow(jobId: string): Promise<JobRunRecord> {
  return invoke("run_scheduled_job_now", { jobId });
}

export async function listProjects(): Promise<Project[]> {
  return invoke("list_projects");
}

export async function saveProject(input: SaveProjectInput): Promise<Project> {
  return invoke("save_project", { input });
}

export async function deleteProject(id: string): Promise<void> {
  return invoke("delete_project", { id });
}

export async function pickDirectory(): Promise<string | null> {
  return invoke("pick_directory");
}

export async function detectExternalAdapter(
  adapter: ExternalAdapterKind,
  executablePath?: string | null,
  synthetic = false,
): Promise<AdapterDetectionResult> {
  return invoke("detect_external_adapter", {
    adapter,
    executablePath: executablePath ?? null,
    synthetic,
  });
}

export async function testExternalAdapter(
  adapter: ExternalAdapterKind,
  executablePath?: string | null,
  synthetic = false,
): Promise<AdapterConnectionTestResult> {
  return invoke("test_external_adapter", {
    adapter,
    executablePath: executablePath ?? null,
    synthetic,
  });
}

export async function validateExternalSandbox(params: {
  adapter: ExternalAdapterKind;
  workspacePath?: string | null;
  workspaceAccess?: WorkspaceAccess | null;
  executablePath?: string | null;
  synthetic?: boolean;
}): Promise<SandboxValidationResult> {
  return invoke("validate_external_sandbox", {
    adapter: params.adapter,
    workspacePath: params.workspacePath ?? null,
    workspaceAccess: params.workspaceAccess ?? null,
    executablePath: params.executablePath ?? null,
    synthetic: params.synthetic ?? false,
  });
}

export async function listTasks(): Promise<TaskRecord[]> {
  return invoke("list_tasks");
}

export async function createTask(input: CreateTaskInput): Promise<TaskRecord> {
  return invoke("create_task", { input });
}

export async function updateTask(
  id: string,
  input: UpdateTaskInput,
): Promise<TaskRecord> {
  return invoke("update_task", { id, input });
}

export async function moveTaskStatus(
  id: string,
  status: string,
  position?: number | null,
): Promise<TaskRecord> {
  return invoke("move_task_status", { id, status, position: position ?? null });
}

export async function acceptTask(id: string): Promise<TaskRecord> {
  return invoke("accept_task", { id });
}

export async function listSprints(
  projectId?: string | null,
): Promise<SprintRecord[]> {
  return invoke("list_sprints", { projectId: projectId ?? null });
}

export async function saveSprint(input: SaveSprintInput): Promise<SprintRecord> {
  return invoke("save_sprint", { input });
}

export async function planAndDispatchGoal(
  input: PlanAndDispatchInput,
): Promise<GoalDispatchResult> {
  return invoke("plan_and_dispatch_goal", { input });
}

export async function cancelTaskRun(taskId: string): Promise<TaskRecord> {
  return invoke("cancel_task_run", { taskId });
}

export async function getTaskLogs(taskId: string): Promise<TaskRunRecord[]> {
  return invoke("get_task_logs", { taskId });
}

export async function getRuntimeStatus(): Promise<RuntimeStatus> {
  return invoke("get_runtime_status");
}

export async function getRuntimeLogs(
  filter?: string | null,
): Promise<RuntimeLogEntry[]> {
  return invoke("get_runtime_logs", { filter: filter ?? null });
}

export async function emergencyStopAll(): Promise<EmergencyStopReport> {
  return invoke("emergency_stop_all");
}

export async function restartBridge(): Promise<RuntimeStatus> {
  return invoke("restart_bridge");
}

export async function runAdapterPreflight(params?: {
  adapter?: ExternalAdapterKind | null;
  executablePath?: string | null;
  synthetic?: boolean;
}): Promise<AdapterDetectionResult[]> {
  return invoke("run_adapter_preflight", {
    adapter: params?.adapter ?? null,
    executablePath: params?.executablePath ?? null,
    synthetic: params?.synthetic ?? false,
  });
}

export async function updateExternalAdapterConfig(params: {
  adapter: ExternalAdapterKind;
  executablePath?: string | null;
  extraArgs: string[];
  gracefulShutdownSecs?: number | null;
}): Promise<ExternalAdapterConfig> {
  return invoke("update_external_adapter_config", {
    adapter: params.adapter,
    executablePath: params.executablePath ?? null,
    extraArgs: params.extraArgs,
    gracefulShutdownSecs: params.gracefulShutdownSecs ?? null,
  });
}

export async function openRunLog(runId: string): Promise<string> {
  return invoke("open_run_log", { runId });
}

export async function updateRuntimeSettings(
  input: RuntimeConfig,
): Promise<RuntimeConfig> {
  return invoke("update_runtime_settings", { input });
}

export async function getSandboxStatus(): Promise<SandboxStatusResponse> {
  return invoke("get_sandbox_status");
}

export async function updateSandboxSettings(
  input: SandboxConfig,
): Promise<SandboxConfig> {
  return invoke("update_sandbox_settings", { input });
}

export async function listRemoteRuntimes(): Promise<RemoteRuntimeSummary[]> {
  return invoke("list_remote_runtimes");
}

export async function saveRemoteRuntime(
  input: SaveRemoteRuntimeInput,
): Promise<RemoteRuntimeSummary> {
  return invoke("save_remote_runtime", { input });
}

export async function deleteRemoteRuntime(id: string): Promise<void> {
  return invoke("delete_remote_runtime", { id });
}

export async function testRemoteRuntime(
  id: string,
): Promise<RemoteRuntimeTestResult> {
  return invoke("test_remote_runtime", { id });
}

export async function getPrivacySettings(): Promise<PrivacySettings> {
  return invoke("get_privacy_settings");
}

export async function updatePrivacySettings(
  input: PrivacySettings,
): Promise<PrivacySettings> {
  return invoke("update_privacy_settings", { input });
}

export async function getBuiltinToolsSettings(): Promise<BuiltinToolsSettings> {
  return invoke("get_builtin_tools_settings");
}

export async function updateBuiltinToolsSettings(
  input: UpdateBuiltinToolsSettingsInput,
): Promise<BuiltinToolsSettings> {
  return invoke("update_builtin_tools_settings", { input });
}

export async function hideQuickbar(): Promise<void> {
  return invoke("hide_quickbar");
}

export async function handoffToMain(params: {
  route: string;
  prompt?: string | null;
  agent?: string | null;
}): Promise<void> {
  return invoke("handoff_to_main", {
    route: params.route,
    prompt: params.prompt ?? null,
    agent: params.agent ?? null,
  });
}

export async function getStorageBreakdown(): Promise<StorageBreakdown> {
  return invoke("get_storage_breakdown");
}

export async function pickOpenFile(
  kind: "image" | "backup",
): Promise<PathSelection | null> {
  return invoke("pick_open_file", { kind });
}

export async function pickSavePath(
  defaultName?: string | null,
): Promise<PathSelection | null> {
  return invoke("pick_save_path", { defaultName: defaultName ?? null });
}

export async function createBackup(
  destPath?: string | null,
  selectionToken?: string | null,
): Promise<BackupResult> {
  return invoke("create_backup", {
    destPath: destPath ?? null,
    selectionToken: selectionToken ?? null,
  });
}

export async function listBackups(): Promise<BackupInfo[]> {
  return invoke("list_backups");
}

export async function inspectBackup(
  archivePath: string,
  selectionToken?: string | null,
): Promise<BackupInspection> {
  return invoke("inspect_backup", {
    archivePath,
    selectionToken: selectionToken ?? null,
  });
}

export async function restoreBackup(
  archivePath: string,
  selectionToken?: string | null,
): Promise<RestoreResult> {
  return invoke("restore_backup", {
    archivePath,
    selectionToken: selectionToken ?? null,
  });
}

export async function exportPersonalData(
  destPath?: string | null,
  selectionToken?: string | null,
): Promise<ExportPersonalDataResult> {
  return invoke("export_personal_data", {
    destPath: destPath ?? null,
    selectionToken: selectionToken ?? null,
  });
}

export async function getBackupSettings(): Promise<BackupConfig> {
  return invoke("get_backup_settings");
}

export async function updateBackupSettings(
  input: BackupConfig,
): Promise<BackupConfig> {
  return invoke("update_backup_settings", { input });
}

export async function getPreferences(): Promise<PreferencesConfig> {
  return invoke("get_preferences");
}

export async function updatePreferences(
  input: PreferencesConfig,
): Promise<PreferencesConfig> {
  return invoke("update_preferences", { input });
}

export async function updateQuickbarShortcut(
  shortcut: string,
): Promise<PreferencesConfig> {
  return invoke("update_quickbar_shortcut", { shortcut });
}

export async function deleteAllLocalData(
  confirmPhrase: string,
): Promise<DeleteLocalDataResult> {
  return invoke("delete_all_local_data", { confirmPhrase });
}

export async function clearCache(): Promise<CacheClearResult> {
  return invoke("clear_cache");
}

export async function getSystemInfo(): Promise<SystemInfo> {
  return invoke("get_system_info");
}

export async function getUpdateSettings(): Promise<UpdateConfig> {
  return invoke("get_update_settings");
}

export async function updateUpdateSettings(
  input: UpdateConfig,
): Promise<UpdateConfig> {
  return invoke("update_update_settings", { input });
}

export async function checkForUpdates(
  manual?: boolean | null,
): Promise<UpdateCheckResult> {
  return invoke("check_for_updates", { manual: manual ?? null });
}

export async function downloadAndInstallUpdate(): Promise<void> {
  return invoke("download_and_install_update");
}

export async function restartApp(): Promise<void> {
  return invoke("restart_app");
}

export async function runSystemDoctor(): Promise<DoctorReport> {
  return invoke("run_system_doctor");
}

export async function openOsSettings(target: string): Promise<void> {
  return invoke("open_os_settings", { target });
}

export async function openExternalUrl(url: string): Promise<void> {
  return invoke("open_external_url", { url });
}

export function draftAgentFromPrompt(input: DraftAgentRequest) {
  return invoke("draft_agent_from_prompt", { input });
}

export function previewAgentMarkdown(input: SaveAgentInput) {
  return invoke("preview_agent_markdown", { input });
}

export function previewStudioRoute(prompt: string, input: SaveAgentInput, localOnly?: boolean) {
  return invoke("preview_studio_route", { prompt, input, localOnly });
}

export function testStudioNative(input: NativePromptTest) {
  return invoke("test_studio_native", { input });
}


export function previewAgentReferenceImage(relativePath: string) {
  return invoke("preview_agent_reference_image", { relativePath });
}


export function testStudioExternal(projectId: string, input: SaveAgentInput) {
  return invoke("test_studio_external", { projectId, input });
}
