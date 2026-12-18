import type { ApprovalRecord } from "./approval";
import type { BrainCitation } from "./brain";
import type { SourceCitation, ToolCallTrace } from "./mcp";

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
  brainCitations: BrainCitation[];
  inputTokens: number;
  cachedTokens: number;
  outputTokens: number;
  costUsd: number;
  fellBack: boolean;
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
  brainCitations: BrainCitation[];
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

export interface ChatInput {
  conversationId: string;
  messages: ChatMessage[];
  tier?: string;
  model?: string;
  temporary?: boolean;
  localOnly?: boolean;
}

export interface RunAgentInput {
  conversationId: string;
  agentName: string;
  prompt: string;
  history: ChatMessage[];
  temporary?: boolean;
}
