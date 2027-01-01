import type { ProviderStatus } from "../../types/settings";
import {
  type AgentSummary,
  type ApprovalRecord,
  type BrainCitation,
  type GoalDispatchResult,
  type ModelTiers,
  type PrivacyConfig,
  type Project,
  type RoutingConfig,
  type SourceCitation,
  type ToolCallTrace,
  type VariantArtifactOutput,
} from "../../types";
import type { ApprovalDelivery } from "../../types/approval";
import type { ChatActivityStepEvent, ChatToolProgressEvent, RoutingDecision } from "../../types/chat";

export interface AttachedImage {
  id: string;
  filename: string;
  dataUrl: string;
  previewUrl?: string;
  filePath?: string;
  artifactId?: string;
  variantReference?: boolean;
}

export interface UiUserAttachment {
  id: string;
  artifactId?: string;
  filename: string;
  mimeType?: string;
  width?: number;
  height?: number;
  previewSrc?: string | null;
}

export interface SummaryMetric {
  label: string;
  value: string;
  unit?: string;
  title?: string;
}

export interface CitationDetailItem {
  kind: "gmail" | "brain" | "sheets" | "drive" | "calendar" | "workspace" | "web" | "mcp";
  groupLabel?: string;
  title: string;
  meta?: string;
  path?: string;
  url?: string;
  copyText?: string;
  isFile?: boolean;
}

export interface UiMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  createdAt?: number;
  sourcePrompt?: string;
  agent?: string;
  model?: string;
  tier?: string;
  requestedTier?: string;
  runId?: string;
  imageModel?: string | null;
  imageMimeType?: string | null;
  enhancedPrompt?: string | null;
  imageDataUrl?: string | null;
  artifactPath?: string | null;
  artifactId?: string | null;
  editedFrom?: string | null;
  variants?: VariantArtifactOutput[];
  exifStripped?: boolean;
  variantLineageLabel?: string | null;
  brainSources?: string[];
  brainCitations?: BrainCitation[];
  inputTokens?: number;
  cachedTokens?: number;
  outputTokens?: number;
  costUsd?: number;
  fellBack?: boolean;
  statusMessage?: string | null;
  completionStatus?: import("../../types/chat").ChatCompletionStatus;
  toolCalls?: ToolCallTrace[];
  citations?: SourceCitation[];
  citationItems?: CitationDetailItem[];
  summaryMetrics?: SummaryMetric[];
  uncertaintyNotes?: string[];
  pendingApprovals?: ApprovalRecord[];
  approvalOutcomes?: ApprovalDelivery[];
  goalResult?: GoalDispatchResult;
  routingDecision?: RoutingDecision;
  editSourceChoices?: string[];
  needsProject?: boolean;
  steps?: ChatActivityStepEvent[];
  ttftMs?: number;
  totalMs?: number;
  attachments?: UiUserAttachment[];
}

export interface ChatRunActivity {
  id: string;
  startedAt: number;
  requestedAgent?: string;
  kind: "route" | "reply" | "variants";
  routingDecision?: RoutingDecision;
  toolProgress?: ChatToolProgressEvent;
  steps?: (ChatActivityStepEvent & { startedAt?: number })[];
  streamingContent?: string;
  continuationMessageId?: string;
  stopNotice?: string;
  failure?: string;
}

export function formatAgentDisplayName(slug: string): string {
  return slug
    .split("-")
    .map((part) => (part ? part[0].toUpperCase() + part.slice(1) : ""))
    .join(" ");
}

export interface ChatViewProps {
  agents: AgentSummary[];
  providers: ProviderStatus[];
  models: ModelTiers | null;
  routing?: RoutingConfig | null;
  privacy?: PrivacyConfig | null;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  runtimeOnline: boolean;
  onOpenSettings: (section: "models" | "privacy") => void;
  enterToSend?: boolean;
  chatExpandSummaryByDefault?: boolean;
  showSourceReferences?: boolean;
  onOpenKnowledge?: (filePath?: string) => void;
  onOpenApprovals?: (approvalId?: number) => void;
  onOpenTasks?: () => void;
  projects?: Project[];
}

export function newId(): string {
  return crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
}
