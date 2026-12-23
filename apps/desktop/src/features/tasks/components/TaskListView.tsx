import {
  Bot,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Circle,
  Clock,
  Plus,
  ShieldAlert,
} from "lucide-react";
import { useState } from "react";
import type { TaskStatus } from "../../../types";
import { type TasksModel } from "../hooks/useTasks";
import {
  BOARD_COLUMNS,
  formatDueMeta,
  nextCycleStatus,
  priorityDotClass,
} from "../tasks";

export function TaskListView({ model }: { model: TasksModel }) {
  const {
    filteredTasks,
    selectedId,
    setSelectedId,
    projects,
    activeProjectFilter,
    handleMoveStatus,
    handleQuickAdd,
    onOpenApprovals,
  } = model;

  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [quickGroup, setQuickGroup] = useState<TaskStatus | null>(null);
  const [quickTitle, setQuickTitle] = useState("");
  const projectNames = new Map(projects.map((p) => [p.id, p.name]));

  const groups = [
    ...BOARD_COLUMNS,
    { id: "failed" as TaskStatus, label: "Failed", dotClass: "bg-danger" },
    { id: "cancelled" as TaskStatus, label: "Cancelled", dotClass: "bg-muted" },
  ];

  async function submitQuickAdd(status: TaskStatus) {
    const trimmed = quickTitle.trim();
    if (!trimmed) {
      setQuickGroup(null);
      return;
    }
    setQuickTitle("");
    setQuickGroup(null);
    await handleQuickAdd(trimmed, status);
  }

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-[1040px] space-y-6 px-6 py-5 sm:px-8">
        {groups.map((group) => {
          const items = filteredTasks.filter((t) =>
            group.id === "blocked"
              ? t.status === "blocked" || t.status === "awaiting_approval"
              : t.status === group.id,
          );
          if (items.length === 0 && (group.id === "failed" || group.id === "cancelled")) {
            return null;
          }
          const isCollapsed = Boolean(collapsed[group.id]);
          const isActiveGroup = group.id === "todo" || group.id === "in_progress";
          const isAdding = quickGroup === group.id;

          return (
            <section key={group.id} aria-label={group.label}>
              <button
                type="button"
                onClick={() =>
                  setCollapsed((prev) => ({ ...prev, [group.id]: !prev[group.id] }))
                }
                className="mb-1 flex w-full items-center gap-2 py-1 text-left"
              >
                {isCollapsed ? (
                  <ChevronRight className="size-3.5 text-muted" strokeWidth={1.75} />
                ) : (
                  <ChevronDown className="size-3.5 text-muted" strokeWidth={1.75} />
                )}
                <span aria-hidden className={`size-2 rounded-full ${group.dotClass}`} />
                <h2 className="text-[13px] font-medium text-primary">{group.label}</h2>
                <span className="font-mono text-[11px] tabular-nums text-muted">
                  {items.length}
                </span>
              </button>

              {!isCollapsed && (
                <div className="divide-y divide-[var(--border-subtle)] border-y border-border-subtle">
                  {items.map((task) => {
                    const selected = selectedId === task.id;
                    const due = formatDueMeta(task.dueDate);
                    const agent = task.assigneeId ?? task.assignedAgentId;
                    const projName =
                      activeProjectFilter === "all" && task.projectId
                        ? projectNames.get(task.projectId) ?? null
                        : null;
                    const hasApproval =
                      task.approvalId !== null &&
                      (task.status === "blocked" || task.status === "awaiting_approval");

                    return (
                      <div
                        key={task.id}
                        role="button"
                        tabIndex={0}
                        onClick={() => setSelectedId(task.id)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            setSelectedId(task.id);
                          }
                        }}
                        className={`flex cursor-pointer items-center gap-3 px-2 py-2.5 text-[13px] transition-colors ${
                          selected ? "bg-surface-elevated" : "hover:bg-surface-elevated/50"
                        }`}
                      >
                        <button
                          type="button"
                          aria-label={`Advance status for ${task.title}`}
                          title="Click to cycle status"
                          onClick={(e) => {
                            e.stopPropagation();
                            void handleMoveStatus(task.id, nextCycleStatus(task.status));
                          }}
                          className="shrink-0 text-muted transition-colors hover:text-mint"
                        >
                          {task.status === "done" ? (
                            <CheckCircle2 className="size-4 text-mint" strokeWidth={1.75} />
                          ) : (
                            <Circle className="size-4" strokeWidth={1.75} />
                          )}
                        </button>

                        <span className="min-w-0 flex-1 truncate font-medium text-primary">
                          {task.title}
                        </span>

                        {hasApproval && (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              onOpenApprovals(task.approvalId ?? undefined);
                            }}
                            className="inline-flex shrink-0 items-center gap-1 rounded-full bg-amber-bg px-2 py-0.5 text-[10px] font-medium text-amber hover:opacity-80"
                          >
                            <ShieldAlert className="size-3" strokeWidth={1.75} />
                            Approval
                          </button>
                        )}

                        {projName && (
                          <span className="hidden max-w-[120px] shrink-0 truncate font-mono text-[11px] text-muted sm:inline">
                            {projName}
                          </span>
                        )}

                        <span
                          title={`Priority: ${task.priority}`}
                          className={`size-2 shrink-0 rounded-full ${priorityDotClass(task.priority)}`}
                        />

                        <span className="hidden w-[96px] shrink-0 items-center justify-end gap-1 truncate font-mono text-[11px] text-secondary md:inline-flex">
                          {agent ? (
                            <>
                              <Bot className="size-3 shrink-0 text-muted" strokeWidth={1.75} />
                              <span className="truncate">@{agent}</span>
                            </>
                          ) : (
                            <span className="text-muted">Owner</span>
                          )}
                        </span>

                        <span
                          className={`inline-flex w-[64px] shrink-0 items-center justify-end gap-1 font-mono text-[11px] tabular-nums ${
                            due?.tone === "danger"
                              ? "text-danger"
                              : due?.tone === "amber"
                                ? "text-amber"
                                : "text-muted"
                          }`}
                        >
                          {due ? (
                            <>
                              <Clock className="size-3 shrink-0" strokeWidth={1.75} />
                              {due.label}
                            </>
                          ) : (
                            "—"
                          )}
                        </span>
                      </div>
                    );
                  })}

                  {(isActiveGroup || items.length > 0) &&
                    (isAdding ? (
                      <div className="flex items-center gap-2 px-2 py-2">
                        <Plus className="size-3.5 shrink-0 text-mint" strokeWidth={1.75} />
                        <input
                          autoFocus
                          type="text"
                          value={quickTitle}
                          placeholder={`Add task to ${group.label}…`}
                          onChange={(e) => setQuickTitle(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") {
                              e.preventDefault();
                              void submitQuickAdd(group.id);
                            } else if (e.key === "Escape") {
                              e.preventDefault();
                              e.stopPropagation();
                              setQuickGroup(null);
                              setQuickTitle("");
                            }
                          }}
                          onBlur={() => void submitQuickAdd(group.id)}
                          className="min-w-0 flex-1 bg-transparent text-[13px] text-primary outline-none placeholder:text-muted"
                        />
                      </div>
                    ) : (
                      isActiveGroup && (
                        <button
                          type="button"
                          onClick={() => {
                            setQuickGroup(group.id);
                            setQuickTitle("");
                          }}
                          className="flex w-full items-center gap-2 px-2 py-2 text-left text-xs text-muted transition-colors hover:bg-surface-elevated/40 hover:text-primary"
                        >
                          <Plus className="size-3.5" strokeWidth={1.75} />
                          <span>Add task</span>
                        </button>
                      )
                    ))}
                </div>
              )}
            </section>
          );
        })}
      </div>
    </div>
  );
}
