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
import type { RoutingDecision } from "../../types/chat";

export interface AttachedImage {
  id: string;
  filename: string;
  dataUrl: string;
  filePath?: string;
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
  toolCalls?: ToolCallTrace[];
  citations?: SourceCitation[];
  citationItems?: CitationDetailItem[];
  summaryMetrics?: SummaryMetric[];
  uncertaintyNotes?: string[];
  pendingApprovals?: ApprovalRecord[];
  goalResult?: GoalDispatchResult;
  routingDecision?: RoutingDecision;
  needsProject?: boolean;
  ttftMs?: number;
  totalMs?: number;
}

export interface ChatRunActivity {
  id: string;
  startedAt: number;
  requestedAgent?: string;
  kind: "route" | "reply" | "variants";
  routingDecision?: RoutingDecision;
  streamingContent?: string;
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
  selectedAgent: string | null;
  onSelectAgent: (name: string | null) => void;
  models: ModelTiers | null;
  routing?: RoutingConfig | null;
  privacy?: PrivacyConfig | null;
  temporaryChat: boolean;
  onToggleTemporaryChat: (next: boolean) => void;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  runtimeOnline: boolean;
  onOpenSettings: (section: "models" | "privacy") => void;
  enterToSend?: boolean;
  expandSummaryByDefault?: boolean;
  showSourceReferences?: boolean;
  onOpenKnowledge?: (filePath?: string) => void;
  newChatNonce?: number;
  initialDraft?: string | null;
  onConsumeInitialDraft?: () => void;
  onAfterSend: () => Promise<void>;
  onOpenApprovals?: () => void;
  onOpenTasks?: () => void;
  projects?: Project[];
}

export function newId(): string {
  return crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
}
