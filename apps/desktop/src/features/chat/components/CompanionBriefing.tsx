import {
  Activity,
  CheckSquare,
  CornerDownLeft,
  Cpu,
} from "lucide-react";
import { redactSecrets } from "../../../lib/redact";
import { useBriefing } from "../hooks/useBriefing";
import type { ChatModel } from "../hooks/useChat";
import { TimelineTime } from "./TimelineTime";

const STARTER_PROMPTS = [
  {
    label: "Summarize recent workspace activity",
    icon: Activity,
  },
  {
    label: "Check pending tasks",
    icon: CheckSquare,
  },
  {
    label: "Inspect system status",
    icon: Cpu,
  },
] as const;

function DetailText({ text }: { text: string }) {
  return <>{redactSecrets(text).split(/(\s+)/).map((part, index) =>
    /^(\/|~\/|[A-Za-z]:[\\/])/.test(part) || /-run-\d+$/.test(part)
      ? <span key={index} className="font-mono text-xs">{part}</span>
      : part,
  )}</>;
}

export function CompanionBriefing({ model, runtimeOnline }: { model: ChatModel; runtimeOnline: boolean }) {
  const { summary: overview, tasks, approvals } = useBriefing(model.temporaryChat);
  const summary = model.temporaryChat ? null : overview;
  const { onOpenApprovals, onOpenTasks, setDraft, threads } = model;
  const pending = (approvals ?? summary?.pendingApprovalItems ?? []).map((approval) => ({
    kind: "approval" as const,
    id: `approval-${approval.id}`,
    timestamp: approval.createdAt * 1000,
    title: approval.actionLabel,
    detail: approval.runId,
  }));
  const taskItems = (tasks ?? [])
    .filter((task) => ["blocked", "in_review", "awaiting_approval"].includes(task.status))
    .map((task) => ({
      kind: "task" as const,
      id: `task-${task.id}`,
      timestamp: task.updatedAt * 1000,
      title: task.title,
      detail: task.status === "in_review" ? "Ready for review" : task.status === "awaiting_approval" ? "Awaiting approval" : "Blocked",
    }));
  const activityItems = (summary?.recentActivity ?? []).map((activity) => ({
    kind: "activity" as const,
    id: `activity-${activity.id}`,
    timestamp: activity.ts * 1000,
    title: activity.title,
    detail: activity.detail,
  }));
  const byNewest = <T extends { timestamp: number }>(a: T, b: T) => b.timestamp - a.timestamp;
  const selectedPending = pending.sort(byNewest).slice(0, 6);
  const recent = [...taskItems, ...activityItems].sort(byNewest).slice(0, 6 - selectedPending.length).reverse();
  selectedPending.reverse();
  const hasItems = selectedPending.length > 0 || recent.length > 0;
  const trulyEmpty = summary !== null && approvals !== null && tasks !== null && approvals.length === 0 &&
    summary.recentActivity.length === 0 && tasks.length === 0 && threads.length === 0;
  const status = [
    pending.length ? `${pending.length} approval${pending.length === 1 ? "" : "s"} waiting` : null,
    taskItems.length ? `${taskItems.length} task${taskItems.length === 1 ? "" : "s"} need attention` : null,
  ].filter(Boolean).join(" · ");
  const statusDot = !runtimeOnline
    ? "bg-danger"
    : pending.length > 0 || taskItems.length > 0
      ? "bg-amber"
      : "bg-mint";
  const linkClass = "underline decoration-border-strong underline-offset-4 transition-colors hover:text-primary";

  return (
    <section aria-label="Workspace briefing" className="pb-8 pt-8">
      <div className="flex flex-col items-center text-center">
        {/* Layered Obsidian-Mint NEXUS Orb */}
        <div aria-hidden="true" className="relative flex h-14 w-14 items-center justify-center">
          <span
            className="nexus-orb-glow absolute inset-0 rounded-full"
            style={{
              background: "radial-gradient(circle, var(--accent-mint-glow) 0%, transparent 72%)",
            }}
          />
          <span className="relative flex h-12 w-12 items-center justify-center rounded-full border border-mint/25 bg-surface-recessed/70 highlight-top">
            <span className="flex h-8 w-8 items-center justify-center rounded-full border border-mint/45 bg-mint-bg">
              <span className="h-3 w-3 rounded-full bg-mint shadow-[0_0_12px_var(--accent-mint-glow)]" />
            </span>
          </span>
        </div>

        <h1 className="mt-4 text-base font-semibold tracking-tight text-primary">
          {trulyEmpty && runtimeOnline ? "NEXUS is ready" : "NEXUS"}
        </h1>

        <p className="mt-2 inline-flex items-center gap-1.5 rounded-full border border-border-subtle bg-surface-recessed px-3 py-1 text-[11px] text-secondary">
          <span className={`h-1.5 w-1.5 rounded-full ${statusDot}`} />
          <span>{status || (runtimeOnline ? "Local runtime ready" : "Local runtime offline")}</span>
        </p>
      </div>

      {trulyEmpty && (
        <div className="mx-auto mt-8 w-full max-w-[420px] space-y-1.5">
          {STARTER_PROMPTS.map(({ label, icon: Icon }) => (
            <button
              key={label}
              type="button"
              onClick={() => setDraft(label)}
              className="group flex w-full items-center justify-between gap-3 rounded-xl border border-transparent px-3.5 py-2.5 text-left transition-all duration-150 ease-tactile hover:border-border-subtle hover:bg-surface hover:highlight-top"
            >
              <span className="flex min-w-0 items-center gap-2.5">
                <Icon
                  className="h-4 w-4 shrink-0 text-muted transition-colors group-hover:text-mint"
                  strokeWidth={1.75}
                />
                <span className="truncate text-[13px] text-secondary transition-colors group-hover:text-primary">
                  {label}
                </span>
              </span>
              <CornerDownLeft
                className="h-3.5 w-3.5 shrink-0 text-muted opacity-0 transition-opacity duration-150 group-hover:opacity-100"
                strokeWidth={1.75}
              />
            </button>
          ))}
        </div>
      )}

      {hasItems && (
        <div className="mt-10 space-y-7 text-[13px] leading-relaxed text-secondary">
          {recent.map((item) => (
            <div key={item.id} className="space-y-3">
              <TimelineTime timestamp={item.timestamp} />
              <p className="break-words">
                <span className="text-primary">{redactSecrets(item.title)}</span>
                {item.detail && <> · <DetailText text={item.detail} /></>}
                {" "}
                {item.kind === "task" && onOpenTasks ? (
                  <button type="button" onClick={onOpenTasks} className={linkClass}>Open tasks</button>
                ) : item.kind === "activity" ? (
                  <button type="button" onClick={() => setDraft(`Tell me about this activity: ${redactSecrets(item.title)}`)} className={linkClass}>Ask about this</button>
                ) : null}
              </p>
            </div>
          ))}
          {selectedPending.length > 0 && (
            <>
              <div className="flex items-center gap-3 text-[11px] text-muted">
                <span className="h-px flex-1 bg-border-subtle" />New<span className="h-px flex-1 bg-border-subtle" />
              </div>
              {selectedPending.map((item) => (
                <div key={item.id} className="space-y-3">
                  <TimelineTime timestamp={item.timestamp} />
                  <p className="break-words">
                    <span className="text-primary">{redactSecrets(item.title)}</span> is awaiting approval
                    {item.detail && <> · <span className="font-mono text-xs">{redactSecrets(item.detail)}</span></>}.
                    {onOpenApprovals && <> <button type="button" onClick={onOpenApprovals} className={linkClass}>Review approvals</button></>}
                  </p>
                </div>
              ))}
            </>
          )}
        </div>
      )}
    </section>
  );
}
