import type { ToolPermission } from "./mcp";
import type { WorkspaceAccess } from "./project";
import type { SandboxNetworkMode } from "./settings";

export type AgentArchetype = "native" | "external" | "generative";
export type AutonomyLevel = "manual" | "adaptive" | "autonomous";
export type ExternalAdapterKind = "codex" | "claude_code" | "antigravity";
export type ExecutionRuntime = "local" | "docker_sandbox" | "remote";
export type SessionStrategy = "new_per_run" | "reuse_workspace";
export type ReferencePrivacyTier = "private" | "public";
export type VariantFidelity = "strict" | "balanced" | "creative";

export interface ReferenceImageEntry {
  id: string;
  filename: string;
  relative_path: string;
  mime_type: string;
  width: number;
  height: number;
  sha256: string;
  privacy_tier: ReferencePrivacyTier;
}

export interface VariantDefaults {
  count: number;
  fidelity: VariantFidelity;
  preserve_palette: boolean;
  aspect_ratio: string;
}

export type AdapterPreflightStatus =
  | "ready"
  | "missing_binary"
  | "auth_required"
  | "version_unsupported"
  | "error";

export interface ExternalAdapterConfig {
  executablePath?: string | null;
  extraArgs: string[];
  argsTemplate: string[];
  gracefulShutdownSecs: number;
  envAllowlist: string[];
  synthetic: boolean;
}

export interface AdapterDetectionResult {
  adapter: ExternalAdapterKind;
  status: AdapterPreflightStatus;
  installed: boolean;
  executablePath: string | null;
  binaryPath: string | null;
  executableOk: boolean;
  version: string | null;
  authStatus: string;
  authDetail: string;
  latencyMs: number;
  remediationHint: string | null;
  extraArgs: string[];
  gracefulShutdownSecs: number;
  synthetic: boolean;
  message: string;
}

export interface AdapterConnectionTestResult {
  adapter: ExternalAdapterKind;
  status: AdapterPreflightStatus;
  ok: boolean;
  latencyMs: number;
  executablePath: string | null;
  version: string | null;
  authStatus: string;
  remediationHint: string | null;
  synthetic: boolean;
  message: string;
}

export interface SandboxCheckItem {
  id: string;
  label: string;
  passed: boolean;
  detail: string;
}

export interface SandboxValidationResult {
  adapter: ExternalAdapterKind;
  passed: boolean;
  workspacePath: string;
  workspaceAccess: WorkspaceAccess;
  synthetic: boolean;
  checks: SandboxCheckItem[];
  summary: string;
}

export interface AgentSummary {
  name: string;
  displayName?: string | null;
  schedule?: string | null;
  icon?: string | null;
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
  brainEnabled?: boolean | null;
  systemPrompt: string;
  sourcePath: string;
  category: string | null;
  outputType: string | null;
  capabilities: string[];
  routingExamples: string[];
  routingTags: string[];
  antiRoutingExamples: string[];
  autoRouteEnabled: boolean;
  routingVectorReady: boolean;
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
  referenceImages: ReferenceImageEntry[];
  variantDefaults: VariantDefaults | null;
  referenceTransferPolicy: ToolPermission | null;
  adapter: ExternalAdapterKind | null;
  executionRuntime: ExecutionRuntime | null;
  remoteServerId: string | null;
  sandboxImage: string | null;
  sandboxNetworkMode: SandboxNetworkMode | null;
  projectId: string | null;
  workspacePath: string | null;
  workspaceAccess: WorkspaceAccess | null;
  executablePath: string | null;
  timeoutMins: number | null;
  maxConcurrentRuns: number | null;
  sessionStrategy: SessionStrategy | null;
}

export interface SaveAgentInput {
  name: string;
  displayName?: string | null;
  schedule?: string | null;
  studio?: boolean;
  createOnly?: boolean;
  icon?: string | null;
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
  brainEnabled?: boolean | null;
  systemPrompt: string;
  category?: string | null;
  outputType?: string | null;
  capabilities?: string[];
  routingExamples?: string[];
  routingTags?: string[];
  antiRoutingExamples?: string[];
  autoRouteEnabled?: boolean;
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
  referenceImages?: ReferenceImageEntry[];
  variantDefaults?: VariantDefaults | null;
  referenceTransferPolicy?: ToolPermission | null;
  adapter?: ExternalAdapterKind | null;
  executionRuntime?: ExecutionRuntime | null;
  remoteServerId?: string | null;
  sandboxImage?: string | null;
  sandboxNetworkMode?: SandboxNetworkMode | null;
  projectId?: string | null;
  workspacePath?: string | null;
  workspaceAccess?: WorkspaceAccess | null;
  executablePath?: string | null;
  timeoutMins?: number | null;
  maxConcurrentRuns?: number | null;
  sessionStrategy?: SessionStrategy | null;
}

export interface DraftAgentRequest {
  description: string;
  local_only?: boolean;
}

export interface AgentDraftSuggestion {
  kind: AgentArchetype;
  name: string;
  id_slug: string;
  icon: string;
  category: string;
  description: string;
  system_prompt: string;
  style_prompt: string | null;
  output_type: "image_generation" | "asset_variants" | null;
  capabilities: string[];
  routing_tags: string[];
  routing_examples: string[];
  anti_routing_examples: string[];
  suggested_tools: string[];
  attachable_mcp_servers: string[];
  draft_notes: string | null;
  model_used: string;
  workspace_access: "read_only" | null;
  workspace_path: null;
  tool_permissions: Record<string, ToolPermission>;
  autonomy: "adaptive";
}

export interface NativePromptTest {
  agent?: SaveAgentInput;
  prompt: string;
  systemPrompt: string;
  model?: string | null;
  localOnly?: boolean;
}
