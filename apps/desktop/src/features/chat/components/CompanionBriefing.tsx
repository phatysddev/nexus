import { redactSecrets } from "../../../lib/redact";
import { useBriefing } from "../hooks/useBriefing";
import type { ChatModel } from "../hooks/useChat";
import { TimelineTime } from "./TimelineTime";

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
  const linkClass = "underline decoration-border-strong underline-offset-4 hover:text-primary";

  return (
    <section aria-label="Workspace briefing" className="pb-8 pt-6">
      <div className="flex flex-col items-center text-center">
        <div aria-hidden="true" className="flex h-11 w-11 items-center justify-center rounded-full border-2 border-mint bg-mint-bg">
          <span className="h-3 w-3 rounded-full bg-mint" />
        </div>
        <h1 className="mt-3 text-sm font-medium text-primary">{trulyEmpty && runtimeOnline ? "NEXUS is ready" : "NEXUS"}</h1>
        <p className="mt-1 text-xs text-muted">{status || (runtimeOnline ? "Local runtime ready" : "Local runtime offline")}</p>
      </div>
      {trulyEmpty && (
        <div className="mt-8 flex flex-col items-center gap-3 text-xs text-secondary">
          {["Summarize recent workspace activity", "Check pending tasks", "Inspect system status"].map((prompt) => (
            <button key={prompt} type="button" onClick={() => setDraft(prompt)} className={linkClass}>{prompt}</button>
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
