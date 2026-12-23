import { Activity, CheckSquare, ChevronRight, Cpu } from "lucide-react";
import { NexusLogo, StatusPill } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import { useBriefing } from "../hooks/useBriefing";
import type { ChatModel } from "../hooks/useChat";

const STARTER_PROMPTS = [
  { label: "Summarize recent workspace activity", icon: Activity },
  { label: "Check pending tasks", icon: CheckSquare },
  { label: "Inspect system status", icon: Cpu },
] as const;

type BriefingItem = {
  kind: "approval" | "task" | "activity";
  id: string;
  timestamp: number;
  title: string;
  detail?: string | null;
};

const timeFormat = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

function BriefingRow({ item, model }: { item: BriefingItem; model: ChatModel }) {
  const title = redactSecrets(item.title);
  const date = new Date(item.timestamp);
  const action = item.kind === "approval"
    ? { label: "Review notification", run: model.onOpenApprovals ? () => model.onOpenApprovals?.(Number(item.id.replace("approval-", ""))) : undefined }
    : item.kind === "task" ? { label: "Open tasks", run: model.onOpenTasks }
      : { label: "Ask about this", run: () => model.setDraft(`Tell me about this activity: ${title}`) };

  return (
    <li className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 px-3 py-2.5 text-[12px]">
      <div className="min-w-0 flex-[1_1_10rem]">
        <p className="font-medium wrap-anywhere text-primary">{title}</p>
        {item.detail && (
          <p className={`mt-0.5 wrap-anywhere text-muted ${item.kind === "approval" ? "font-mono tabular-nums" : ""}`}>
            {redactSecrets(item.detail)}
          </p>
        )}
      </div>
      <div className="flex flex-wrap items-baseline gap-x-3">
        {Number.isFinite(date.getTime()) && item.timestamp > 0 && (
          <time dateTime={date.toISOString()} title={date.toLocaleString()} className="font-mono text-[11px] text-muted tabular-nums">
            {timeFormat.format(date)}
          </time>
        )}
        {action.run && (
          <button
            type="button"
            onClick={action.run}
            className="rounded-sm text-secondary underline decoration-border-strong underline-offset-4 hover:text-primary focus-visible:outline-2 focus-visible:outline-mint"
          >
            {action.label}
          </button>
        )}
      </div>
    </li>
  );
}

export function CompanionBriefing({ model, runtimeOnline }: { model: ChatModel; runtimeOnline: boolean }) {
  const { summary: overview, tasks, approvals } = useBriefing(model.temporaryChat);
  const summary = model.temporaryChat ? null : overview;
  const pending: BriefingItem[] = (approvals ?? summary?.pendingApprovalItems ?? []).map((approval) => ({
    kind: "approval",
    id: `approval-${approval.id}`,
    timestamp: approval.createdAt * 1000,
    title: approval.actionLabel,
    detail: approval.runId,
  }));
  const taskItems: BriefingItem[] = (tasks ?? [])
    .filter((task) => ["blocked", "in_review", "awaiting_approval"].includes(task.status))
    .map((task) => ({
      kind: "task",
      id: `task-${task.id}`,
      timestamp: task.updatedAt * 1000,
      title: task.title,
      detail: task.status === "in_review" ? "Ready for review" : task.status === "awaiting_approval" ? "Awaiting approval" : "Blocked",
    }));
  const activityItems: BriefingItem[] = (summary?.recentActivity ?? []).map((activity) => ({
    kind: "activity",
    id: `activity-${activity.id}`,
    timestamp: activity.ts * 1000,
    title: activity.title,
    detail: activity.detail,
  }));
  const newestFirst = (a: BriefingItem, b: BriefingItem) => b.timestamp - a.timestamp;
  const selectedPending = pending.sort(newestFirst).slice(0, 6);
  const recent = [...taskItems, ...activityItems].sort(newestFirst).slice(0, 6 - selectedPending.length);
  const attention = [
    pending.length > 0 ? `${pending.length} ${pending.length === 1 ? "approval" : "approvals"} waiting` : null,
    taskItems.length > 0 ? `${taskItems.length} ${taskItems.length === 1 ? "task needs" : "tasks need"} attention` : null,
  ].filter(Boolean).join(" · ");

  return (
    <section aria-labelledby="chat-welcome" className="mx-auto my-auto w-full max-w-xl py-6">
      <div className="flex flex-col items-center text-center">
        <NexusLogo size={40} variant="badge" />
        <h1 id="chat-welcome" className="mt-3 text-lg font-semibold tracking-tight text-primary">Start a conversation</h1>
        {!runtimeOnline && <StatusPill tone="danger" dot label="Local runtime offline" className="mt-2" />}
      </div>

      {!model.temporaryChat && (
        <ul className="mt-4 flex flex-wrap justify-center gap-2">
          {STARTER_PROMPTS.map(({ label, icon: Icon }) => (
            <li key={label}>
              <button
                type="button"
                onClick={() => model.setDraft(label)}
                className="inline-flex items-center gap-1.5 rounded-full border border-border-subtle bg-surface px-2.5 py-1.5 text-left text-[11px] text-secondary transition-colors hover:border-border-strong hover:text-primary focus-visible:outline-2 focus-visible:outline-mint"
              >
                <Icon aria-hidden="true" size={13} strokeWidth={1.75} className="shrink-0 text-muted" />
                {label}
              </button>
            </li>
          ))}
        </ul>
      )}

      {(selectedPending.length > 0 || recent.length > 0) && (
        <details className="group/briefing mx-auto mt-5 max-w-lg">
          <summary className="mx-auto flex w-fit cursor-pointer list-none flex-wrap items-center justify-center gap-x-1.5 gap-y-1 rounded-sm px-2 py-1 text-[12px] text-muted transition-colors hover:text-secondary focus-visible:outline-2 focus-visible:outline-mint [&::-webkit-details-marker]:hidden">
            <ChevronRight aria-hidden="true" size={13} strokeWidth={1.75} className="shrink-0 transition-transform group-open/briefing:rotate-90" />
            <span>Workspace activity</span>
            {attention && <span className="text-amber">· {attention}</span>}
          </summary>
          <ul className="mt-2 hidden divide-y divide-border-subtle rounded-xl border border-border-subtle bg-surface-recessed group-open/briefing:block">
            {[...selectedPending, ...recent].map((item) => <BriefingRow key={item.id} item={item} model={model} />)}
          </ul>
        </details>
      )}
    </section>
  );
}
