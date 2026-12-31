import { useMemo, useRef, useState } from "react";
import { Check, ChevronRight, LoaderCircle, X } from "lucide-react";
import { Select } from "../../../components/ui";
import type {
  ApprovalDecision,
  ApprovalDelivery,
  ApprovalRecord,
  ScopedApprovalConfigInput,
  WorktreeStrategy,
} from "../../../types";
import { redactSecrets } from "../../../lib/redact";
import { ScopedApprovalModal } from "../../approvals/components/ScopedApprovalModal";
import { resolveApproval } from "../api";
import type { UiMessage } from "../chat";
import type { ChatModel } from "../hooks/useChat";
import { useApprovalResumeStream, type ResumeActivityStep } from "../hooks/useApprovalResumeStream";
import { ChatActivityTimeline } from "./ChatActivityTimeline";
import { ChatImageSkeleton } from "./ChatImageSkeleton";
import { ChatMarkdown } from "./ChatMarkdown";
import { isCodingApproval } from "../../approvals/components/CodingApprovalPreview";
import {
  approvalAsk,
  getImageTransferPurpose,
  getImageTransferVariantCount,
  InlineApprovalPreview,
  isImageTransfer,
} from "./InlineApprovalPreview";

const buttonClass = "inline-flex h-7 items-center gap-1.5 rounded-md px-2 text-[12px] focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)] disabled:opacity-50";
const excludedFromScope = /delete_project_files|delete project files|filesystem:delete|delete_file|send_email|delete_email|git_push|git:push|git push/i;

function ApprovalReceipt({ receipt, content }: { receipt: ApprovalDelivery; content: string }) {
  const path = (receipt.structuredOutput as { path?: unknown } | null)?.path;
  const showSummary = !content.includes(receipt.summaryText) &&
    !(typeof path === "string" && path && content.includes(path));
  const approved = receipt.status === "approved_once" || receipt.status === "approved_scoped";
  const failed = receipt.status === "failed" || receipt.status === "emergency_stopped";
  const status = receipt.status === "approved_scoped" ? "Approved (Scoped)" :
    approved ? "Approved once" : receipt.status === "denied" ? "Denied" :
      receipt.status === "emergency_stopped" ? "Emergency stopped" : "Execution failed";
  const Icon = approved ? Check : X;
  const subject = approved ? receipt.destination : receipt.actionLabel;
  return (
    <div className="my-1.5 border-l border-[var(--border-subtle)] pl-3 text-[12px] text-[var(--text-muted)]"
      role={failed ? "alert" : "status"}>
      <div className="flex min-w-0 items-center gap-1.5">
        <Icon strokeWidth={1.75} aria-hidden
          className={`inline h-3.5 w-3.5 shrink-0 ${approved ? "text-[var(--accent-mint)]" : "text-[var(--status-danger)]"}`} />
        <span className={`truncate ${approved ? "text-mint" : "text-danger"}`}>{status} · <span className="font-mono text-[11.5px]">{redactSecrets(subject)}</span></span>
      </div>
      {failed && receipt.error && <p className="mt-0.5 break-words text-[11.5px] text-[var(--status-danger)]">{redactSecrets(receipt.error)}</p>}
      {showSummary && approved && receipt.artifacts.length === 0 && receipt.executionCostUsd == null && receipt.summaryText && <p className="mt-0.5 text-[11.5px]">{redactSecrets(receipt.summaryText)}</p>}
      {approved && receipt.structuredOutput != null && (
        <details className="mt-0.5 text-[11.5px]">
          <summary className="cursor-pointer hover:text-[var(--text-primary)]">Execution result</summary>
          <pre className="mt-1 max-h-48 overflow-auto whitespace-pre-wrap break-all font-mono">{redactSecrets(JSON.stringify(receipt.structuredOutput, null, 2))}</pre>
        </details>
      )}
    </div>
  );
}

function InlineApprovalCard({ approval, model, message }: { approval: ApprovalRecord; model: ChatModel; message: UiMessage }) {
  const [scoped, setScoped] = useState(false);
  const [open, setOpen] = useState(() => isCodingApproval(approval));
  const [executing, setExecuting] = useState<ApprovalDecision>();
  const busy = executing !== undefined;
  const [error, setError] = useState<string>();
  const [strategy, setStrategy] = useState<WorktreeStrategy>("apply_patch");
  const inFlight = useRef(false);
  const startedAtRef = useRef<number>(0);
  const transferPurpose = getImageTransferPurpose(approval);
  const isVisionAnalysis = transferPurpose === "vision_analysis";
  const isBuiltinImageAction =
    approval.serverId === "builtin" &&
    (approval.toolName === "image_generate" || approval.toolName === "image_edit");
  const isImageProducingAction = transferPurpose === "image_edit" || isBuiltinImageAction;
  const worktree = approval.serverId === "worktree";
  const allowScoped = !worktree && approval.serverId !== "builtin" && !excludedFromScope.test(`${approval.serverId} ${approval.toolName} ${approval.actionLabel}`);
  const disabled = busy || approval.status === "executing";
  const {
    steps: liveSteps,
    streamingContent,
    reset: resetStream,
  } = useApprovalResumeStream(
    approval.id,
    model.conversationId,
    isImageTransfer(approval) || isBuiltinImageAction,
  );

  async function decide(decision: ApprovalDecision, choice?: WorktreeStrategy, config?: ScopedApprovalConfigInput | null) {
    if (inFlight.current) return;
    inFlight.current = true;
    startedAtRef.current = performance.now();
    resetStream();
    setExecuting(decision);
    setScoped(false);
    setError(undefined);
    try {
      const result = await resolveApproval(approval.id, decision, choice, config);
      if (result.delivery) model.applyApproval(result.delivery);
    } catch (failure) {
      resetStream();
      setError(redactSecrets(String(failure)));
    } finally {
      inFlight.current = false;
      setExecuting(undefined);
    }
  }

  const ask = approvalAsk(approval);
  const target = <span className="font-mono text-[12px] text-[var(--text-primary)]">{ask.target}</span>;
  const latestStep = liveSteps[liveSteps.length - 1];
  const showImageSkeleton =
    disabled &&
    executing !== "deny" &&
    !isVisionAnalysis &&
    (latestStep?.kind === "generating_image"
      ? latestStep.status === "running"
      : isImageProducingAction);
  const visionTimelineSteps = useMemo<ResumeActivityStep[]>(() => {
    if (liveSteps.length > 0) return liveSteps;
    const reqId = `approval-${approval.id}`;
    return [
      {
        requestId: reqId,
        threadId: model.conversationId,
        stepId: `${reqId}-1`,
        index: 1,
        kind: "tool_call",
        status: "done",
        label: "Cloud Image Transfer approved",
      },
      {
        requestId: reqId,
        threadId: model.conversationId,
        stepId: `${reqId}-2`,
        index: 2,
        kind: "thinking",
        status: "running",
        label: "Analyzing image",
        detail: redactSecrets(approval.destination),
        startedAt: startedAtRef.current || undefined,
      },
    ];
  }, [approval.destination, approval.id, disabled, liveSteps, model.conversationId]);

  return (
    <>
      <section aria-label={redactSecrets(approval.actionLabel)} aria-busy={disabled}
        className="my-2 space-y-2 border-l-2 border-[var(--status-amber)] pl-3">
        <div className="flex items-baseline justify-between gap-3 text-[13px]">
          <p className="min-w-0 break-words text-[var(--text-secondary)]">
            {ask.verb} {target}
            {ask.count && <span className="text-[var(--text-muted)]"> · {ask.count}</span>}
            {approval.riskLevel === "high" && <span className="text-[11.5px] text-[var(--status-danger)]"> · High risk</span>}
          </p>
          <button type="button" aria-expanded={open} onClick={() => setOpen((value) => !value)}
            className="inline-flex shrink-0 items-center gap-1 rounded-sm text-[11.5px] text-[var(--text-muted)] hover:text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)]">
            Details
            <ChevronRight strokeWidth={1.75} aria-hidden style={{ width: 11, height: 11 }}
              className={`transition-transform motion-reduce:transition-none ${open ? "rotate-90" : ""}`} />
          </button>
        </div>
        {open && (
          <div className="space-y-2 pb-1 pt-0.5 text-[11.5px] text-[var(--text-muted)]">
            <InlineApprovalPreview approval={approval} pixelated={/pixel.art/i.test(message.sourcePrompt ?? "")} />
          </div>
        )}
        {disabled ? (
          <div role="status" className="flex items-center gap-1.5 text-[12px] text-[var(--text-muted)]">
            <span aria-hidden className="agent-routing-pulse inline-block h-1.5 w-1.5 rounded-full bg-[var(--accent-mint)]" />
            Running · <span className="font-mono text-[11.5px]">{ask.target}</span>…
          </div>
        ) : (
          <div className="flex flex-wrap items-center gap-2">
            {worktree && <Select ariaLabel="Worktree strategy" size="sm" value={strategy} disabled={disabled}
              onChange={(value) => setStrategy(value === "keep_branch" ? "keep_branch" : "apply_patch")}
              options={[{ value: "apply_patch", label: "Apply patch" }, { value: "keep_branch", label: "Keep branch" }]} />}
            <button type="button" disabled={disabled}
              className={`${buttonClass} px-2.5 font-medium bg-[var(--text-primary)] text-[var(--bg-canvas)] transition-opacity hover:opacity-90`}
              onClick={() => void decide("approve_once", worktree ? strategy : undefined)}>
              {busy ? <><LoaderCircle size={12} strokeWidth={1.75} className="animate-spin motion-reduce:animate-none" aria-hidden /> Running...</> : isCodingApproval(approval) ? "Approve once" : "Approve"}
            </button>
            {allowScoped && <button type="button" disabled={disabled}
              className={`${buttonClass} text-[var(--text-secondary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]`}
              onClick={() => setScoped(true)}>Scoped</button>}
            <button type="button" disabled={disabled}
              className={`${buttonClass} text-[var(--text-muted)] hover:text-[var(--status-danger)]`}
              onClick={() => void decide("deny")}>Deny</button>
          </div>
        )}
        {error && <p role="alert" className="text-[11.5px] text-[var(--status-danger)]">{error}</p>}
      </section>
      {disabled && executing !== "deny" && isVisionAnalysis && (
        <div className="my-2 space-y-2">
          <ChatActivityTimeline steps={visionTimelineSteps} live hasArtifact={false} pending={false} />
          {streamingContent && (
            <div className={latestStep?.kind === "responding" && latestStep.status === "running" ? "chat-writing" : ""}>
              <ChatMarkdown content={streamingContent} />
            </div>
          )}
        </div>
      )}
      {showImageSkeleton && (
        <div
          className="my-2 space-y-2"
          aria-label={transferPurpose === "image_edit" ? "Editing image" : "Generating image"}
        >
          {liveSteps.length > 0 && (
            <ChatActivityTimeline steps={liveSteps} live hasArtifact={false} pending={false} />
          )}
          <ChatImageSkeleton count={getImageTransferVariantCount(approval)} />
        </div>
      )}
      {scoped && <ScopedApprovalModal model={{ activeItem: approval, resolving: busy, handleDecision: decide }} onClose={() => setScoped(false)} />}
    </>
  );
}

export function InlineApprovals({ model, message }: { model: ChatModel; message: UiMessage }) {
  return (
    <>
      {message.pendingApprovals?.map((approval) => <InlineApprovalCard key={approval.id} approval={approval} model={model} message={message} />)}
      {message.approvalOutcomes?.map((receipt) => <ApprovalReceipt key={receipt.approvalId} receipt={receipt} content={message.content} />)}
    </>
  );
}
