import type { ReactNode } from "react";
import { Button, Select } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import type { AgentSummary } from "../../../types";
import { formatAgentDisplayName, type ChatRunActivity, type UiMessage } from "../chat";
import type { ChatModel } from "../hooks/useChat";
import { AgentOutputFrame } from "./AgentOutputFrame";
import type { AgentRunNotice } from "./AgentRunStatus";
import { InlineApprovals } from "./InlineApprovalCard";
import { CompanionBriefing } from "./CompanionBriefing";
import { GoalExecutionCard } from "./GoalExecutionCard";
import { ChatImageShowcase } from "./ChatImageShowcase";
import { ChatImageSkeleton } from "./ChatImageSkeleton";
import { ChatMarkdown } from "./ChatMarkdown";
import { normalizeMessageImages } from "./imageShowcaseUtils";
import { TimelineTime } from "./TimelineTime";

function completedNotice(message: UiMessage): AgentRunNotice | undefined {
  const decision = message.routingDecision;
  const status = message.statusMessage ? redactSecrets(message.statusMessage) : undefined;
  if (status && /emergency[_ -]stop|execution (failed|unavailable)/i.test(status)) return { label: status, tone: "danger" };
  if (status && /local.?only|budget|execution limit/i.test(status)) return { label: status, tone: "warning" };
  if (message.tier && message.requestedTier && message.tier !== message.requestedTier) {
    return { label: `Budget routing · ${redactSecrets(message.tier)} tier`, tone: "warning" };
  }
  if (message.fellBack) return { label: "Fallback model used", tone: "warning" };
  if (decision?.source === "general_fallback" && /unavailable|invalid|local.only|budget/i.test(decision.reason)) {
    return { label: redactSecrets(decision.reason), tone: "warning" };
  }
}

function failureNotice(failure: string): AgentRunNotice {
  if (/emergency[_ -]stop/i.test(failure)) return { label: "Emergency stop", detail: failure, tone: "danger" };
  if (/local.?only/i.test(failure)) return { label: "Local-only policy", detail: failure, tone: "warning" };
  if (/budget|execution limit/i.test(failure)) return { label: "Budget or execution limit", detail: failure, tone: "warning" };
  return { label: "Execution failed", detail: failure, tone: "danger" };
}

function runProgress(activity: ChatRunActivity, agentName?: string, kind?: AgentSummary["archetype"]) {
  if (activity.toolProgress?.phase === "generating_image") {
    return {
      label: agentName ? `${agentName} · Generating image` : "Generating image",
      detail: activity.toolProgress.model,
      startedAt: activity.startedAt,
    };
  }
  const phase = activity.routingDecision?.useRecentArtifact ? "Editing previous image…"
    : activity.kind === "variants" ? "Generating variants…"
    : kind === "generative" ? "Generating image…"
    : agentName ? "Working…"
    : activity.kind === "route" && !activity.routingDecision ? "Routing…" : "Thinking…";
  return { label: agentName ? `${agentName} · ${phase}` : phase, startedAt: activity.startedAt };
}

const imageReceipt = /^[ \t]*(?:(?:Generated|Edited) image via\b[^\n]*|Edited image\.?|Generated images?\.?|Generated \d+ (?:image )?variants via\b[^\n]*|Generated \d+ asset variant\(s\)\.)[ \t]*$/gim;

function visibleContent(message: UiMessage) {
  if (!normalizeMessageImages(message).length) return message.content;
  return message.content.replace(imageReceipt, "").trim();
}

const approvalPause = /^(?:Execution paused for Governed Autonomy review\.|[^\n]*paused at the Approval Gate\.?$)/i;

function EditSourceChoices({ model, message }: { model: ChatModel; message: UiMessage }) {
  const prompt = message.sourcePrompt;
  const choices = message.editSourceChoices;
  if (!prompt || !choices?.length || model.localOnlyActive) return null;
  if (choices.length === 1) {
    // Older saved turns may contain a picker for a single image.
    return (
      <Button variant="secondary" disabled={model.sending}
        onClick={() => void model.submitPrompt(prompt, { sourceArtifactId: choices[0] })}>
        {/[\u0e01-\u0e5b]/.test(prompt) ? "แก้ไขรูปนี้" : "Edit this image"}
      </Button>
    );
  }
  const images = new Map(model.messages.flatMap(normalizeMessageImages)
    .map((image) => [image.artifactId, image]));
  return (
    <div className="mt-2 flex flex-wrap gap-2">
      {choices.map((id) => {
        const image = images.get(id);
        if (!image) return null;
        return (
          <button key={id} type="button" disabled={model.sending} title={image.alt}
            onClick={() => void model.submitPrompt(prompt, { sourceArtifactId: id })}
            className="rounded-md border border-border-subtle bg-surface hover:border-border-strong focus-visible:outline-2 focus-visible:outline-mint">
            <img src={image.src} alt={image.alt} className="h-14 w-14 rounded-md object-contain" />
          </button>
        );
      })}
    </div>
  );
}

function AssistantBody({ model, message }: { model: ChatModel; message: UiMessage }) {
  const content = visibleContent(message);
  return (
    <>
      {content && message.editSourceChoices?.length !== 1 &&
        !((message.pendingApprovals?.length || message.approvalOutcomes?.length) && approvalPause.test(message.content.trim())) &&
        <ChatMarkdown content={content} />}
      <EditSourceChoices model={model} message={message} />
      {message.needsProject && model.projects.length > 0 && (
        <div className="mt-2.5 flex max-w-xs items-center gap-2 text-xs text-secondary">
          <span className="shrink-0">Project workspace</span>
          <Select
            ariaLabel="Project workspace"
            size="sm"
            value=""
            placeholder="Choose a project"
            disabled={model.sending}
            onChange={(projectId) =>
              void model.submitPrompt(message.sourcePrompt ?? "", { agent: message.agent, projectId })
            }
            options={model.projects.map((project) => ({ value: project.id, label: project.name }))}
          />
        </div>
      )}
      <GoalExecutionCard model={model} msg={message} />
      <InlineApprovals model={model} message={message} />
      <ChatImageShowcase model={model} msg={message} />
    </>
  );
}

export function MessageStream({
  model,
  runtimeOnline,
  emptyState,
}: {
  model: ChatModel;
  runtimeOnline: boolean;
  emptyState?: ReactNode;
}) {
  const { activity, agents, clearActivity, messageScrollRef, chatExpandSummaryByDefault, messages, sending, submitPrompt } = model;
  const turns = activity ? [...messages, activity] : messages;
  if (turns.length === 0 && !sending) {
    const expiredThread = !model.temporaryChat ? model.expiredPreviousThread : null;
    return (
      <div ref={messageScrollRef} className="relative flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-y-none px-6">
        {expiredThread && (
          <div className="mx-auto mt-3 flex max-w-xl flex-wrap items-center justify-center gap-x-1.5 gap-y-1 text-center text-[12px] text-muted">
            <span>Started a fresh session after {model.sessionIdleResetHours}h inactivity</span>
            <span aria-hidden="true">·</span>
            <button
              type="button"
              onClick={() => void model.handleSwitchThread(expiredThread.id)}
              className="rounded-sm font-medium text-secondary underline decoration-border-strong underline-offset-4 transition-colors hover:text-primary focus-visible:outline-2 focus-visible:outline-mint"
            >
              Resume previous
            </button>
          </div>
        )}
        {emptyState ?? <CompanionBriefing model={model} runtimeOnline={runtimeOnline} />}
      </div>
    );
  }

  return (
    <div ref={messageScrollRef} className="relative min-h-0 flex-1 overflow-y-auto overscroll-y-none px-6 py-6">
      <div className="mx-auto max-w-3xl space-y-6">
        {turns.map((turn, index) => {
          const message = "role" in turn ? turn : undefined;
          const currentActivity = "startedAt" in turn ? turn : undefined;
          const timestamp = message?.createdAt;
          const previousTime = messages[index - 1]?.createdAt;
          const showTime = message?.role === "user" && timestamp && (!previousTime || timestamp - previousTime >= 5 * 60 * 1000);
          const route = turn.routingDecision;
          const agentId = route?.selectedAgentId ?? message?.agent ?? (!route ? currentActivity?.requestedAgent : undefined);
          const agent = agents.find((entry) => entry.name === agentId);
          const name = agent?.displayName || route?.selectedAgentName || (agentId && formatAgentDisplayName(agentId));
          const agentName = name ? redactSecrets(name) : undefined;
          const autoRouted = route?.selectedAgentId && (route.source === "decision_model" || route.source === "local_vector");
          const prompt = message?.sourcePrompt;
          const failure = currentActivity?.failure;
          const agentKind = agent?.archetype ?? route?.selectedAgentKind ?? undefined;
          const toolImageGen = currentActivity?.toolProgress?.phase === "generating_image"
            ? currentActivity.toolProgress : undefined;
          const showImageSkeleton = Boolean(
            currentActivity && !failure && !currentActivity.streamingContent &&
            (currentActivity.kind === "variants" || agentKind === "generative" || toolImageGen),
          );
          const expectedCount = toolImageGen?.count ?? (route?.useRecentArtifact ? (route.variantCount ?? 1)
            : currentActivity?.kind === "variants"
            ? (agent?.variantDefaults?.count ?? agent?.imagesPerRun ?? 4)
            : agent?.outputType === "asset_variants"
              ? (agent?.variantDefaults?.count ?? agent?.imagesPerRun ?? 4)
              : (agent?.imagesPerRun ?? 1));
          const expectedAspectRatio = toolImageGen?.aspectRatio ?? (currentActivity?.kind === "variants"
            ? (agent?.variantDefaults?.aspect_ratio ?? agent?.aspectRatio)
            : (agent?.aspectRatio ?? agent?.variantDefaults?.aspect_ratio));

          return (
            <div key={turn.id}>
              {showTime ? <div className="mb-5"><TimelineTime timestamp={timestamp} /></div> : null}
              {message?.role === "user" ? (
                <div className="flex justify-end">
                  <div className="max-w-[82%] rounded-xl border border-border-strong bg-surface-elevated px-4 py-3 text-[13px] leading-relaxed text-primary">
                    {message.agent && <div className="mb-1 font-mono text-[11px] font-medium text-mint">@{message.agent}</div>}
                    <p className="whitespace-pre-wrap wrap-anywhere">{message.content}</p>
                  </div>
                </div>
              ) : (
                <AgentOutputFrame
                  message={message}
                  agents={agents}
                  agentName={agentName}
                  progress={currentActivity && !failure && !currentActivity.streamingContent
                    ? runProgress(currentActivity, agentName, agentKind) : undefined}
                  notice={failure ? failureNotice(failure) : message && completedNotice(message)}
                  onGeneral={!sending && prompt && autoRouted
                    ? () => void submitPrompt(prompt, { general: true }) : undefined}
                  noticeAction={failure
                    ? <Button variant="dismiss" onClick={clearActivity}>Dismiss</Button> : undefined}
                  onRegenerate={message?.imageDataUrl && !message.variants?.length && prompt
                    ? () => void submitPrompt(prompt) : undefined}
                  busy={sending}
                  chatExpandSummaryByDefault={chatExpandSummaryByDefault}
                  showSourceReferences={model.showSourceReferences !== false && agent?.includeSourceReferences !== false}
                  onOpenKnowledge={model.onOpenKnowledge}
                >
                  {message ? (
                    <AssistantBody model={model} message={message} />
                  ) : currentActivity?.streamingContent ? (
                    <ChatMarkdown content={currentActivity.streamingContent} />
                  ) : showImageSkeleton ? (
                    <ChatImageSkeleton count={expectedCount} aspectRatio={expectedAspectRatio} />
                  ) : undefined}
                </AgentOutputFrame>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
