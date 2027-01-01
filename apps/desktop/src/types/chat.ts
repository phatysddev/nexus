import type { AgentArchetype, VariantFidelity } from "./agent";
import type { GoalDispatchResult } from "./task";
import type { ApprovalRecord } from "./approval";
import type { BrainCitation } from "./brain";
import type { SourceCitation, ToolCallTrace } from "./mcp";

export interface ChatMessage {
  role: "system" | "user" | "assistant";
  content: string;
}

export interface ChatActivityStepEvent {
  requestId: string;
  threadId: string;
  stepId: string;
  index: number;
  kind: "thinking" | "routing" | "tool_call" | "generating_image" | "awaiting_approval" | "responding";
  status: "running" | "done" | "waiting_approval" | "error";
  label: string;
  detail?: string;
  toolName?: string;
  model?: string;
  durationMs?: number;
}

export interface ChatToolProgressEvent {
  requestId: string;
  threadId: string;
  phase: "generating_image";
  toolName: string;
  model: string;
  count: number;
  aspectRatio?: string | null;
}

export interface UserMessageAttachment {
  artifactId: string;
  filename: string;
  path?: string;
  mimeType: string;
  width?: number;
  height?: number;
  imageDataUrl?: string | null;
}

export type ChatCompletionStatus = "stopped" | "completed";

export interface ChatOutput {
  messageId?: string;
  completionStatus?: ChatCompletionStatus;
  steps?: ChatActivityStepEvent[];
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
  routingDecision: RoutingDecision | null;
  agentRun: AgentRunOutput | null;
  variantsRun: GenerateVariantsOutput | null;
  goalResult: GoalDispatchResult | null;
  editSourceChoices?: string[];
  needsProject: boolean;
  toolCalls?: ToolCallTrace[];
  citations?: SourceCitation[];
  pendingApprovals?: ApprovalRecord[];
  statusMessage?: string | null;
  ttftMs?: number;
  totalMs?: number;
  threadId?: string | null;
  runId?: string | null;
  imageModel?: string | null;
  imageMimeType?: string | null;
  enhancedPrompt?: string | null;
  imageDataUrl?: string | null;
  artifactPath?: string | null;
  artifactId?: string | null;
  parentArtifactId?: string | null;
  editedFrom?: string | null;
  exifStripped?: boolean | null;
  userAttachments?: UserMessageAttachment[];
}

export interface ChatThreadSummary {
  id: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  lastActivityAt: number;
  messageCount: number;
  lastAgentId: string | null;
  lastModelId: string | null;
  isArchived: boolean;
  projectId?: string | null;
  draftText?: string | null;
}

export interface PersistedChatMessage {
  id: string;
  threadId: string;
  role: string;
  content: string;
  metadata: Record<string, unknown>;
  createdAt: number;
}

export interface ChatThreadDetail {
  thread: ChatThreadSummary;
  messages: PersistedChatMessage[];
}

export type ActiveSessionStatus = "resumed" | "expired_reset" | "empty";

export interface ActiveSessionResolution {
  status: ActiveSessionStatus;
  thread: ChatThreadSummary | null;
  messages: PersistedChatMessage[];
  expiredPreviousThread: ChatThreadSummary | null;
  sessionIdleResetHours: number;
}

type UserIntent =
  | "informational_advice"
  | "generate_visual_asset"
  | "edit_existing_visual_asset"
  | "inspect_visual_assets"
  | "execute_tool_workflow"
  | "code_workspace_task"
  | "general_conversation";

export interface RoutingDecision {
  selectedAgentId: string | null;
  selectedAgentName: string | null;
  selectedAgentKind: AgentArchetype | null;
  source: "explicit_mention" | "explicit_selection" | "decision_model" | "local_vector" | "general_fallback" | "disabled";
  userIntent: UserIntent | null;
  useRecentArtifact?: boolean;
  targetArtifactId?: string | null;
  variantCount?: number | null;
  generalChatScore: number | null;
  scores: { agent_id: string; score: number; reason: string }[];
  winnerScore: number | null;
  runnerUpScore: number | null;
  reason: string;
  candidates: { agentId: string; confidence: number; retrievalScore: number }[];
  candidateCount: number;
  decisionModelUsed: string | null;
  latencyMs: number;
}

export interface AutoRoutingSettings {
  enabled: boolean;
  topK: number;
  decisionProvider: string | null;
  decisionModel: string | null;
  decisionThreshold: number;
  minMargin: number;
  timeoutMs: number;
  minRetrievalScore?: number;
  localFallbackMode: "ollama_then_general" | "vector_threshold" | "general_only";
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
  artifactId?: string | null;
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
  continueFromMessageId?: string;
  conversationId: string;
  messages: ChatMessage[];
  tier?: string;
  model?: string;
  temporary?: boolean;
  localOnly?: boolean;
  autoRoute?: boolean;
  agentName?: string;
  projectId?: string;
  activeArtifactId?: string | null;
  sourceArtifactId?: string | null;
  referenceUploads?: AdHocReferenceUpload[];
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
  referenceArtifactIds?: string[];
  referenceUploads?: AdHocReferenceUpload[];
  parentArtifactId?: string | null;
  localOnly?: boolean;
  temporary?: boolean;
}

export interface VariantArtifactOutput {
  artifactId: string;
  parentArtifactId?: string | null;
  variantIndex: number;
  filePath: string;
  imageDataUrl: string;
  revisedPrompt: string | null;
  costUsd: number;
}

export interface GenerateVariantsOutput {
  steps?: ChatActivityStepEvent[];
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
  editedFrom?: string | null;
  threadId?: string | null;
  userAttachments?: UserMessageAttachment[];
}

export interface ArtifactRecord {
  id: string;
  runId: string;
  agentId: string;
  kind: "image" | "variant";
  parentArtifactId: string | null;
  editedFrom?: string | null;
  variantIndex: number;
  filePath: string;
  promptUsed: string;
  provider: string;
  model: string;
  referenceIdsJson: string;
  costUsd: number;
  createdAt: number;
}
