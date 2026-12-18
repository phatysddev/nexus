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

export interface AgentSummary {
  name: string;
  description: string;
  tier: string | null;
  model: string | null;
  promptEnhancerModel: string | null;
  imageModel: string | null;
  brain: string[];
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
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
  fellBack: boolean;
}

export interface AgentRunOutput {
  agent: string;
  content: string;
  model: string;
  imageModel: string | null;
  enhancedPrompt: string | null;
  imageDataUrl: string | null;
  artifactPath: string | null;
  costUsd: number;
  fellBack: boolean;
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

export async function getBudgetStatus(): Promise<BudgetStatus[]> {
  return invoke<BudgetStatus[]>("get_budget_status");
}

export async function sendChat(params: {
  conversationId: string;
  messages: ChatMessage[];
  tier?: string;
}): Promise<ChatOutput> {
  return invoke<ChatOutput>("chat", { input: params });
}

export async function runAgent(params: {
  conversationId: string;
  agentName: string;
  prompt: string;
  history: ChatMessage[];
}): Promise<AgentRunOutput> {
  return invoke<AgentRunOutput>("run_agent", { input: params });
}
