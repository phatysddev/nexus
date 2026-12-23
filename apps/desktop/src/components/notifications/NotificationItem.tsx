import { useEffect, useState } from "react";
import { Check, ChevronRight, ShieldCheck, X } from "lucide-react";
import { Select, StatusPill } from "../ui";
import { formatRelativeTime } from "../../lib/format";
import { redactSecrets } from "../../lib/redact";
import { parsePayload } from "../../features/approvals/approvals";
import { CodeChangesPreview, parseCodeChanges } from "../../features/approvals/components/CodeChanges";
import { CodingApprovalPreview, isCodingApproval } from "../../features/approvals/components/CodingApprovalPreview";
import { DataPreviewTable } from "../../features/approvals/components/DataPreviewTable";
import { ImageTransferPreviewBody } from "../../features/approvals/components/ImageTransferPreview";
import { canAllowScoped, historyStatusMeta, sourceBadgeLabel } from "./notificationMeta";
import type { ApprovalDecision, ApprovalRecord, WorktreeStrategy } from "../../types";

interface NotificationItemProps {
  item: ApprovalRecord;
  mode: "pending" | "history";
  focused: boolean;
  resolving: boolean;
  onDecision: (id: number, decision: ApprovalDecision, strategy?: WorktreeStrategy) => Promise<void>;
  onOpenScoped: (item: ApprovalRecord) => void;
}

export function NotificationItem({
  item,
  mode,
  focused,
  resolving,
  onDecision,
  onOpenScoped,
}: NotificationItemProps) {
  const [expanded, setExpanded] = useState(focused);
  const [strategy, setStrategy] = useState<WorktreeStrategy>("keep_branch");

  useEffect(() => {
    if (focused) setExpanded(true);
  }, [focused]);

  const isWorktree = item.serverId === "worktree" && item.toolName === "git_diff";
  const isImageTransfer =
    item.serverId === "cloud_image_transfer" && item.toolName === "transfer_reference_images";
  const isCoding = isCodingApproval(item);
  const worktreeDiff = isWorktree ? parseCodeChanges(item) : null;
  const blockedDelete = Boolean(worktreeDiff?.files.some((f) => f.status === "deleted"));
  const allowScoped = canAllowScoped(item);

  const timestamp = mode === "history" ? (item.resolvedAt ?? item.createdAt) : item.createdAt;
  const statusMeta = historyStatusMeta(item.status);
  const badge = sourceBadgeLabel(item);

  return (
    <article
      className={`space-y-2 px-4 py-3 text-xs transition-colors ${
        focused ? "bg-surface-elevated" : "hover:bg-surface-elevated/50"
      }`}
    >
      {/* Top line: Source micro-badge + @agentId + relative timestamp */}
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="shrink-0 rounded-md border border-border-subtle bg-canvas px-1.5 py-0.5 text-[10px] font-medium text-secondary">
            {badge}
          </span>
          <span className="truncate font-mono text-[11px] text-mint">
            @{redactSecrets(item.agentId)}
          </span>
        </div>
        <time
          className="shrink-0 font-mono text-[10px] tabular-nums text-muted"
          title={new Date(timestamp * 1000).toLocaleString()}
        >
          {formatRelativeTime(timestamp)}
        </time>
      </div>

      {/* Action line: action label + risk indicator + destination */}
      <div className="space-y-0.5">
        <div className="flex items-start justify-between gap-2">
          <p className="min-w-0 font-medium leading-snug text-primary">
            {redactSecrets(item.actionLabel)}
          </p>
          {mode === "pending" ? (
            <span
              className={`inline-flex shrink-0 items-center gap-1 text-[10px] font-medium ${
                item.riskLevel === "high" ? "text-amber" : "text-muted"
              }`}
            >
              <span
                aria-hidden
                className={`h-1.5 w-1.5 rounded-full ${
                  item.riskLevel === "high" ? "bg-amber" : "bg-muted"
                }`}
              />
              {item.riskLevel === "high" ? "High" : "Medium"}
            </span>
          ) : (
            <StatusPill tone={statusMeta.tone} label={statusMeta.label} dot={false} />
          )}
        </div>
        <div className="flex items-center justify-between gap-2">
          <p className="truncate font-mono text-[11px] text-muted">
            {redactSecrets(item.destination)}
          </p>
          <button
            type="button"
            aria-expanded={expanded}
            onClick={() => setExpanded((prev) => !prev)}
            className="inline-flex shrink-0 items-center gap-0.5 rounded-sm text-[11px] text-muted hover:text-primary focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)]"
          >
            <span>Details</span>
            <ChevronRight
              size={12}
              strokeWidth={1.75}
              aria-hidden
              className={`transition-transform motion-reduce:transition-none ${
                expanded ? "rotate-90" : ""
              }`}
            />
          </button>
        </div>
      </div>

      {/* Expandable redacted payload preview */}
      {expanded && (
        <div className="space-y-2 rounded-lg border border-border-subtle bg-surface-recessed p-2.5">
          {isWorktree ? (
            worktreeDiff ? (
              <div className="max-h-52 overflow-auto">
                <CodeChangesPreview diff={worktreeDiff} />
              </div>
            ) : (
              <p className="text-[11px] text-danger">
                Code preview unavailable. Inspect this worktree in Projects.
              </p>
            )
          ) : isImageTransfer ? (
            <ImageTransferPreviewBody item={item} />
          ) : isCoding ? (
            <CodingApprovalPreview item={item} />
          ) : (
            <DataPreviewTable parsedPayload={parsePayload(item.payloadJson)} />
          )}
          <div className="flex items-center justify-between gap-2 border-t border-border-subtle pt-1.5 font-mono text-[10px] text-muted">
            <span>{redactSecrets(item.runId)}</span>
            <span className="truncate">
              {redactSecrets(item.serverId)}:{redactSecrets(item.toolName)}
            </span>
          </div>
        </div>
      )}

      {/* History failure detail */}
      {mode === "history" && item.executionError && (
        <p className="break-words rounded-md bg-danger-bg px-2 py-1 font-mono text-[10px] text-danger">
          {redactSecrets(item.executionError)}
        </p>
      )}

      {/* Pending actions */}
      {mode === "pending" && item.status === "pending" && (
        <div className="space-y-2 pt-0.5">
          {blockedDelete && (
            <p className="text-[11px] text-danger">Project file deletion is denied.</p>
          )}
          <div className="flex flex-wrap items-center gap-1.5">
            {isWorktree && (
              <div className="min-w-[140px] flex-1">
                <Select
                  ariaLabel="Worktree apply strategy"
                  size="sm"
                  value={strategy}
                  disabled={resolving}
                  onChange={(value) =>
                    setStrategy(value === "apply_patch" ? "apply_patch" : "keep_branch")
                  }
                  options={[
                    { value: "keep_branch", label: "Keep branch", dot: "mint" },
                    { value: "apply_patch", label: "Apply patch", dot: "amber" },
                  ]}
                />
              </div>
            )}
            <button
              type="button"
              disabled={resolving || blockedDelete}
              onClick={() =>
                void onDecision(item.id, "approve_once", isWorktree ? strategy : undefined)
              }
              className="inline-flex h-7 items-center justify-center gap-1 rounded-md bg-mint px-2.5 text-[11px] font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Check className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{resolving ? "Running…" : "Approve"}</span>
            </button>
            {allowScoped && (
              <button
                type="button"
                disabled={resolving}
                onClick={() => onOpenScoped(item)}
                className="inline-flex h-7 items-center justify-center gap-1 rounded-md border border-border-subtle bg-canvas px-2 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
              >
                <ShieldCheck className="h-3 w-3" strokeWidth={1.75} />
                <span>Scoped</span>
              </button>
            )}
            <button
              type="button"
              disabled={resolving}
              onClick={() => void onDecision(item.id, "deny")}
              className="inline-flex h-7 items-center justify-center gap-1 rounded-md px-2 text-[11px] font-medium text-muted transition-colors hover:bg-danger-bg hover:text-danger disabled:opacity-50"
            >
              <X className="h-3 w-3" strokeWidth={1.75} />
              <span>Deny</span>
            </button>
          </div>
        </div>
      )}
    </article>
  );
}
