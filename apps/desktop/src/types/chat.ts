import type { VariantFidelity } from "./agent";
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
  localOnly?: boolean;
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
  localOnly?: boolean;
  conversationId: string;
  agentName: string;
  prompt: string;
  history: ChatMessage[];
  temporary?: boolean;
}

export interface UploadReferenceImageInput {
  agentId: string;
  filename: string;
  dataBase64?: string | null;
  sourcePath?: string | null;
  privacyTier?: "private" | "public";
}

export interface AdHocReferenceUpload {
  filename: string;
  dataBase64: string;
}

export interface GenerateVariantsInput {
  conversationId?: string;
  agentName?: string;
  prompt: string;
  count?: number;
  fidelity?: VariantFidelity;
  preservePalette?: boolean;
  aspectRatio?: string;
  imageModel?: string;
  referenceIds?: string[];
  referencePaths?: string[];
  referenceUploads?: AdHocReferenceUpload[];
  parentArtifactId?: string | null;
  localOnly?: boolean;
  temporary?: boolean;
}

export interface VariantArtifactOutput {
  artifactId: string;
  variantIndex: number;
  filePath: string;
  imageDataUrl: string;
  revisedPrompt: string | null;
  costUsd: number;
}

export interface GenerateVariantsOutput {
  runId: string;
  agent: string;
  model: string;
  promptUsed: string;
  costUsd: number;
  fellBack: boolean;
  exifStripped: boolean;
  variants: VariantArtifactOutput[];
  pendingApprovals: ApprovalRecord[];
  statusMessage: string | null;
}

export interface ArtifactRecord {
  id: string;
  runId: string;
  agentId: string;
  kind: "image" | "variant";
  parentArtifactId: string | null;
  variantIndex: number;
  filePath: string;
  promptUsed: string;
  provider: string;
  model: string;
  referenceIdsJson: string;
  costUsd: number;
  createdAt: number;
}
