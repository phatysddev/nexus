import { Bot, CheckCircle2, Clock, ShieldAlert } from "lucide-react";
import type { DragEvent } from "react";
import type { TaskRecord } from "../../../types";
import { formatDueMeta, priorityDotClass } from "../tasks";

interface TaskCardProps {
  task: TaskRecord;
  selected: boolean;
  projectName?: string | null;
  onSelect: (id: string) => void;
  onOpenApprovals: (approvalId?: number) => void;
  onAccept: (id: string) => void;
  onDragStart: (e: DragEvent<HTMLDivElement>, taskId: string) => void;
}

export function TaskCard({
  task,
  selected,
  projectName,
  onSelect,
  onOpenApprovals,
  onAccept,
  onDragStart,
}: TaskCardProps) {
  const due = formatDueMeta(task.dueDate);
  const agent = task.assigneeId ?? task.assignedAgentId;
  const isRunning = task.status === "in_progress";
  const isBlocked = task.status === "blocked" || task.status === "awaiting_approval";
  const hasApproval = task.approvalId !== null && (isBlocked || task.status === "in_review");

  return (
    <div
      role="button"
      tabIndex={0}
      draggable
      onDragStart={(e) => onDragStart(e, task.id)}
      onClick={() => onSelect(task.id)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelect(task.id);
        }
      }}
      className={`group relative cursor-pointer rounded-xl border p-3 text-left transition-colors highlight-top focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)] ${
        selected
          ? "border-mint/60 bg-surface-elevated before:absolute before:inset-y-2.5 before:left-0 before:w-0.5 before:rounded-r before:bg-mint"
          : "border-border-subtle bg-surface hover:border-border-strong hover:bg-surface-elevated"
      }`}
    >
      {/* Top: Title + subtle priority dot */}
      <div className="flex items-start justify-between gap-2.5">
        <h3 className="line-clamp-2 min-w-0 text-[13px] font-medium leading-snug text-primary">
          {task.title}
        </h3>
        <span
          title={`Priority: ${task.priority}`}
          aria-label={`Priority: ${task.priority}`}
          className={`mt-1.5 size-2 shrink-0 rounded-full ${priorityDotClass(task.priority)}`}
        />
      </div>

      {/* Bottom quiet metadata row */}
      <div className="mt-2.5 flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5 text-[11px] text-muted">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          {due && (
            <span
              className={`inline-flex items-center gap-1 font-mono tabular-nums ${
                due.tone === "danger"
                  ? "text-danger"
                  : due.tone === "amber"
                    ? "text-amber"
                    : "text-muted"
              }`}
            >
              <Clock className="size-3" strokeWidth={1.75} />
              {due.label}
            </span>
          )}
          {projectName && (
            <span className="max-w-[110px] truncate font-mono text-[10px] text-muted">
              {projectName}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          {isRunning && (
            <span className="inline-flex items-center gap-1 font-medium text-mint">
              <span aria-hidden className="size-1.5 rounded-full bg-mint" />
              Running
            </span>
          )}
          {hasApproval && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onOpenApprovals(task.approvalId ?? undefined);
              }}
              className="inline-flex items-center gap-1 rounded-full bg-amber-bg px-1.5 py-0.5 text-[10px] font-medium text-amber transition-opacity hover:opacity-80"
            >
              <ShieldAlert className="size-3" strokeWidth={1.75} />
              Approval
            </button>
          )}
          {!isRunning && !hasApproval && agent && (
            <span className="inline-flex max-w-[96px] items-center gap-1 truncate font-mono text-[10px] text-secondary">
              <Bot className="size-3 shrink-0 text-muted" strokeWidth={1.75} />
              <span className="truncate">@{agent}</span>
            </span>
          )}
          {task.status === "in_review" && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onAccept(task.id);
              }}
              className="inline-flex items-center gap-1 rounded-md bg-mint px-1.5 py-0.5 text-[10px] font-semibold text-mint-text hover:opacity-90"
            >
              <CheckCircle2 className="size-3" strokeWidth={1.75} />
              Accept
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
