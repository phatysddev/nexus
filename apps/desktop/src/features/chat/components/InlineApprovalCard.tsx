import { useRef, useState } from "react";
import { ArrowUpRight, Check, LoaderCircle, ShieldAlert, SlidersHorizontal, X } from "lucide-react";
import { Select } from "../../../components/ui";
import type { ApprovalDecision, ApprovalDelivery, ApprovalRecord, ScopedApprovalConfigInput, WorktreeStrategy } from "../../../types";
import { redactSecrets } from "../../../lib/redact";
import { ScopedApprovalModal } from "../../approvals/components/ScopedApprovalModal";
import { resolveApproval } from "../api";
import type { UiMessage } from "../chat";
import type { ChatModel } from "../hooks/useChat";
import { ChatImageSkeleton } from "./ChatImageSkeleton";
import { InlineApprovalPreview, isImageTransfer } from "./InlineApprovalPreview";

const buttonClass = "inline-flex min-h-7 items-center gap-1.5 rounded-md px-2 py-1 text-[11px] font-medium focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)] disabled:opacity-50";
const excludedFromScope = /delete_project_files|delete project files|filesystem:delete|delete_file|send_email|delete_email|git_push|git:push|git push/i;

function ApprovalReceipt({ receipt }: { receipt: ApprovalDelivery }) {
  const approved = receipt.status === "approved_once" || receipt.status === "approved_scoped";
  const failed = receipt.status === "failed" || receipt.status === "emergency_stopped";
  const status = receipt.status === "approved_scoped" ? "Approved (Scoped)" :
    approved ? "Approved once" : receipt.status === "denied" ? "Denied" :
      receipt.status === "emergency_stopped" ? "Emergency stopped" : "Execution failed";
  const Icon = approved ? Check : X;
  return (
    <div className={`my-2.5 border-l-2 pl-2.5 text-[11px] text-[var(--text-muted)] ${approved ? "border-[var(--accent-mint)]" : failed ? "border-[var(--status-danger)]" : "border-[var(--text-muted)]"}`}
      role={failed ? "alert" : "status"}>
      <div className="flex flex-wrap items-center gap-x-1.5 text-[var(--text-secondary)]">
        <Icon size={12} strokeWidth={1.75} aria-hidden />
        <span className="font-medium">{status}</span><span>· {redactSecrets(receipt.actionLabel)}</span>
        {approved && <span className="break-all">· {redactSecrets(receipt.destination)}</span>}
      </div>
      {failed && receipt.error && <p className="mt-1 break-words text-[var(--status-danger)]">{redactSecrets(receipt.error)}</p>}
      {approved && receipt.artifacts.length === 0 && receipt.summaryText && <p className="mt-1">{redactSecrets(receipt.summaryText)}</p>}
      {approved && receipt.structuredOutput != null && (
        <details className="mt-1">
          <summary className="cursor-pointer hover:text-[var(--text-primary)]">Execution result</summary>
          <pre className="mt-1 max-h-48 overflow-auto whitespace-pre-wrap break-all font-mono">{redactSecrets(JSON.stringify(receipt.structuredOutput, null, 2))}</pre>
        </details>
      )}
    </div>
  );
}

function InlineApprovalCard({ approval, model, message }: { approval: ApprovalRecord; model: ChatModel; message: UiMessage }) {
  const [scoped, setScoped] = useState(false);
  const [executing, setExecuting] = useState<ApprovalDecision>();
  const busy = executing !== undefined;
  const [error, setError] = useState<string>();
  const [strategy, setStrategy] = useState<WorktreeStrategy>("apply_patch");
  const inFlight = useRef(false);
  const image = isImageTransfer(approval);
  const worktree = approval.serverId === "worktree";
  const allowScoped = !worktree && !excludedFromScope.test(`${approval.serverId} ${approval.toolName} ${approval.actionLabel}`);
  const disabled = busy || approval.status === "executing";

  async function decide(decision: ApprovalDecision, choice?: WorktreeStrategy, config?: ScopedApprovalConfigInput | null) {
    if (inFlight.current) return;
    inFlight.current = true;
    setExecuting(decision);
    setScoped(false);
    setError(undefined);
    try {
      const result = await resolveApproval(approval.id, decision, choice, config);
      if (result.delivery) model.applyApproval(result.delivery);
    } catch (failure) {
      setError(redactSecrets(String(failure)));
    } finally {
      inFlight.current = false;
      setExecuting(undefined);
    }
  }

  return (
    <>
      <section aria-label={redactSecrets(approval.actionLabel)}
        className="my-2.5 rounded-xl border border-[var(--border-subtle)] border-l-2 border-l-[var(--status-amber)] bg-[var(--surface-recessed)] px-3.5 py-3">
        <div className="flex flex-wrap items-start justify-between gap-2 text-xs">
          <div className="flex min-w-0 flex-wrap items-center gap-1.5">
            <ShieldAlert size={14} strokeWidth={1.75} className="shrink-0 text-[var(--status-amber)]" aria-hidden />
            <span className="font-medium text-[var(--text-primary)]">{redactSecrets(approval.actionLabel)}</span>
            <span className="text-[11px] text-[var(--text-muted)]">{disabled ? "Executing…" : "Awaiting approval"}</span>
          </div>
          <span className={`text-[11px] ${approval.riskLevel === "high" ? "text-[var(--status-danger)]" : "text-[var(--status-amber)]"}`}>
            {approval.riskLevel === "high" ? "High Risk" : "Medium Risk"}
          </span>
        </div>
        <InlineApprovalPreview approval={approval} pixelated={/pixel.art/i.test(message.sourcePrompt ?? "")} />
        <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2.5">
          <div className="flex flex-wrap items-center gap-1.5">
            {worktree && <Select ariaLabel="Worktree strategy" size="sm" value={strategy} disabled={disabled}
              onChange={(value) => setStrategy(value === "keep_branch" ? "keep_branch" : "apply_patch")}
              options={[{ value: "apply_patch", label: "Apply patch" }, { value: "keep_branch", label: "Keep branch" }]} />}
            <button type="button" disabled={disabled} className={`${buttonClass} bg-[var(--status-amber)] text-[var(--status-amber-text)] hover:opacity-90`}
              onClick={() => void decide("approve_once", worktree ? strategy : undefined)}>
              {disabled ? <LoaderCircle size={13} strokeWidth={1.75} className="animate-spin motion-reduce:animate-none" aria-hidden /> : <Check size={13} strokeWidth={1.75} aria-hidden />}
              {disabled ? "Executing…" : "Approve once"}
            </button>
            {allowScoped && <button type="button" disabled={disabled}
              className={`${buttonClass} border border-[var(--border-strong)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]`}
              onClick={() => setScoped(true)}>
              <SlidersHorizontal size={13} strokeWidth={1.75} aria-hidden /> Scoped approval
            </button>}
            <button type="button" disabled={disabled}
              className={`${buttonClass} text-[var(--text-muted)] hover:text-[var(--status-danger)]`}
              onClick={() => void decide("deny")}>Deny</button>
          </div>
          {model.onOpenApprovals && <button type="button" disabled={disabled}
            className={`${buttonClass} text-[var(--text-muted)] hover:text-[var(--text-primary)]`}
            onClick={model.onOpenApprovals}>
            Open in Approvals <ArrowUpRight size={12} strokeWidth={1.75} aria-hidden />
          </button>}
        </div>
        {error && <p role="alert" className="mt-2 border-l-2 border-[var(--status-danger)] pl-2 text-[11px] text-[var(--status-danger)]">{error}</p>}
      </section>
      {disabled && image && executing !== "deny" && (
        <div role="status" className="my-2.5 text-[11px] text-[var(--text-muted)]">
          <span className="text-[var(--accent-mint)]" aria-hidden>● </span>
          {redactSecrets(approval.agentId)} · {message.routingDecision?.useRecentArtifact ? "Editing image…" : "Generating image…"}
          <ChatImageSkeleton count={1} />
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
      {message.approvalOutcomes?.map((receipt) => <ApprovalReceipt key={receipt.approvalId} receipt={receipt} />)}
    </>
  );
}
