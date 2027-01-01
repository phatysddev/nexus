import type {
  ApprovalDelivery,
  ApprovalRecord,
  BrainCitation,
  ChatActivityStepEvent,
  ChatThreadSummary,
  GoalDispatchResult,
  PersistedChatMessage,
  RoutingDecision,
  SourceCitation,
  ToolCallTrace,
  VariantArtifactOutput,
} from "../../types";
import type { CitationDetailItem, SummaryMetric, UiMessage, UiUserAttachment } from "./chat";
import { safeAttachmentBasename, toSafeAttachmentPreviewSrc } from "./components/imageShowcaseUtils";

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value.length > 0 ? value : undefined;
}

function asNullableString(value: unknown): string | null | undefined {
  if (value === null) return null;
  return typeof value === "string" ? value : undefined;
}

function asNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function asBoolean(value: unknown): boolean | undefined {
  return typeof value === "boolean" ? value : undefined;
}

function asArray<T>(value: unknown): T[] | undefined {
  return Array.isArray(value) ? (value as T[]) : undefined;
}

function normalizeVariants(value: unknown): VariantArtifactOutput[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out: VariantArtifactOutput[] = [];
  for (const item of value) {
    if (!item || typeof item !== "object") continue;
    const rec = item as Record<string, unknown>;
    const artifactId = asString(rec.artifactId);
    const filePath = asString(rec.filePath) ?? "";
    const imageDataUrl = asString(rec.imageDataUrl) ?? "";
    if (!artifactId) continue;
    out.push({
      artifactId,
      parentArtifactId: asNullableString(rec.parentArtifactId),
      variantIndex: asNumber(rec.variantIndex) ?? out.length,
      filePath,
      imageDataUrl,
      revisedPrompt: asNullableString(rec.revisedPrompt) ?? null,
      costUsd: asNumber(rec.costUsd) ?? 0,
    });
  }
  return out.length > 0 ? out : undefined;
}

function normalizeUserAttachments(value: unknown): UiUserAttachment[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out: UiUserAttachment[] = [];
  for (let i = 0; i < value.length; i += 1) {
    const item = value[i];
    if (!item || typeof item !== "object") continue;
    const rec = item as Record<string, unknown>;
    const artifactId = asString(rec.artifactId);
    const filename = safeAttachmentBasename(asString(rec.filename) ?? asString(rec.path));
    const mimeType = asString(rec.mimeType);
    const width = asNumber(rec.width);
    const height = asNumber(rec.height);
    const previewSrc = toSafeAttachmentPreviewSrc(asString(rec.imageDataUrl));
    out.push({
      id: artifactId ?? `att-${i}-${filename}`,
      artifactId,
      filename,
      mimeType,
      width: width && width > 0 ? width : undefined,
      height: height && height > 0 ? height : undefined,
      previewSrc,
    });
  }
  return out.length > 0 ? out : undefined;
}

export function persistedMessageToUiMessage(msg: PersistedChatMessage): UiMessage {
  const role: "user" | "assistant" = msg.role === "assistant" ? "assistant" : "user";
  const meta = msg.metadata && typeof msg.metadata === "object" ? msg.metadata : {};
  const createdAt = msg.createdAt > 0 ? msg.createdAt * 1000 : undefined;

  if (role === "user") {
    return {
      id: msg.id,
      role,
      content: msg.content,
      createdAt,
      agent: asString(meta.agent),
      attachments: normalizeUserAttachments(meta.attachments),
    };
  }

  return {
    id: msg.id,
    role,
    content: msg.content,
    createdAt,
    sourcePrompt: asString(meta.sourcePrompt),
    agent: asString(meta.agent),
    model: asString(meta.model),
    tier: asString(meta.tier),
    requestedTier: asString(meta.requestedTier),
    runId: asString(meta.runId),
    imageModel: asNullableString(meta.imageModel),
    imageMimeType: asNullableString(meta.imageMimeType),
    enhancedPrompt: asNullableString(meta.enhancedPrompt),
    imageDataUrl: asNullableString(meta.imageDataUrl),
    artifactPath: asNullableString(meta.artifactPath),
    artifactId: asNullableString(meta.artifactId),
    editedFrom: asNullableString(meta.editedFrom),
    variants: normalizeVariants(meta.variants),
    exifStripped: asBoolean(meta.exifStripped),
    variantLineageLabel: asNullableString(meta.variantLineageLabel),
    brainSources: asArray<string>(meta.brainSources),
    brainCitations: asArray<BrainCitation>(meta.brainCitations),
    inputTokens: asNumber(meta.inputTokens),
    cachedTokens: asNumber(meta.cachedTokens),
    outputTokens: asNumber(meta.outputTokens),
    costUsd: asNumber(meta.costUsd),
    fellBack: asBoolean(meta.fellBack),
    statusMessage: asNullableString(meta.statusMessage),
    completionStatus: meta.completionStatus === "stopped" || meta.completionStatus === "completed"
      ? meta.completionStatus : undefined,
    toolCalls: asArray<ToolCallTrace>(meta.toolCalls),
    citations: asArray<SourceCitation>(meta.citations),
    citationItems: asArray<CitationDetailItem>(meta.citationItems),
    summaryMetrics: asArray<SummaryMetric>(meta.summaryMetrics),
    uncertaintyNotes: asArray<string>(meta.uncertaintyNotes),
    pendingApprovals: asArray<ApprovalRecord>(meta.pendingApprovals),
    approvalOutcomes: asArray<ApprovalDelivery>(meta.approvalOutcomes),
    goalResult:
      meta.goalResult && typeof meta.goalResult === "object"
        ? (meta.goalResult as GoalDispatchResult)
        : undefined,
    routingDecision:
      meta.routingDecision && typeof meta.routingDecision === "object"
        ? (meta.routingDecision as RoutingDecision)
        : undefined,
    editSourceChoices: asArray<string>(meta.editSourceChoices),
    needsProject: asBoolean(meta.needsProject),
    steps: asArray<ChatActivityStepEvent>(meta.steps),
    ttftMs: asNumber(meta.ttftMs),
    totalMs: asNumber(meta.totalMs),
  };
}

export interface ThreadGroup {
  label: "Today" | "Yesterday" | "Previous 7 days" | "Older";
  threads: ChatThreadSummary[];
}

function startOfLocalDay(ms: number): number {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

export function groupThreadsByRecency(
  threads: ChatThreadSummary[],
  nowMs = Date.now(),
): ThreadGroup[] {
  const todayStart = startOfLocalDay(nowMs);
  const yesterdayStart = todayStart - 86_400_000;
  const weekStart = todayStart - 6 * 86_400_000;

  const buckets: ThreadGroup[] = [
    { label: "Today", threads: [] },
    { label: "Yesterday", threads: [] },
    { label: "Previous 7 days", threads: [] },
    { label: "Older", threads: [] },
  ];

  for (const thread of threads) {
    const tsMs = thread.lastActivityAt * 1000;
    if (tsMs >= todayStart) {
      buckets[0].threads.push(thread);
    } else if (tsMs >= yesterdayStart) {
      buckets[1].threads.push(thread);
    } else if (tsMs >= weekStart) {
      buckets[2].threads.push(thread);
    } else {
      buckets[3].threads.push(thread);
    }
  }

  return buckets.filter((bucket) => bucket.threads.length > 0);
}

const shortDateFormatter = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
});

export function formatCompactRelativeTime(unixSeconds: number, nowMs = Date.now()): string {
  if (!unixSeconds || !Number.isFinite(unixSeconds)) return "";
  const elapsedSecs = Math.max(0, Math.floor((nowMs - unixSeconds * 1000) / 1000));
  if (elapsedSecs < 45) return "just now";
  const mins = Math.floor(elapsedSecs / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days}d ago`;
  return shortDateFormatter.format(new Date(unixSeconds * 1000));
}
