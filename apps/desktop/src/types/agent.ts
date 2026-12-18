import type { ToolPermission } from "./mcp";
import type { WorkspaceAccess } from "./project";

export type AgentArchetype = "native" | "external" | "generative";
export type AutonomyLevel = "manual" | "adaptive" | "autonomous";
export type ExternalAdapterKind = "codex" | "claude_code" | "antigravity";
export type ExecutionRuntime = "local" | "cloud";
export type SessionStrategy = "new_per_run" | "reuse_workspace";

export interface AdapterDetectionResult {
  adapter: ExternalAdapterKind;
  installed: boolean;
  executablePath: string | null;
  version: string | null;
  authStatus: string;
  authDetail: string;
  synthetic: boolean;
  message: string;
}

export interface AdapterConnectionTestResult {
  adapter: ExternalAdapterKind;
  ok: boolean;
  latencyMs: number;
  executablePath: string | null;
  authStatus: string;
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
  adapter: ExternalAdapterKind | null;
  executionRuntime: ExecutionRuntime | null;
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
  adapter?: ExternalAdapterKind | null;
  executionRuntime?: ExecutionRuntime | null;
  projectId?: string | null;
  workspacePath?: string | null;
  workspaceAccess?: WorkspaceAccess | null;
  executablePath?: string | null;
  timeoutMins?: number | null;
  maxConcurrentRuns?: number | null;
  sessionStrategy?: SessionStrategy | null;
}
