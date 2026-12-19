import { CheckCircle2, CheckSquare, Clock, Sparkles } from "lucide-react";
import { EmptyState, SkeletonRows, StatusPill } from "../../../components/ui";
import { type TasksModel } from "../hooks/useTasks";
import { BOARD_COLUMNS, priorityTone, STATUS_LABEL, statusTone } from "../tasks";
import type { TaskRecord, TaskStatus } from "../../../types";
import { BacklogSprintView } from "./BacklogSprintView";
import { TasksHeader } from "./TasksHeader";

function TaskCardBadge({ task }: { task: TaskRecord }) {
  if (task.status === "blocked" || task.status === "awaiting_approval") {
    return <StatusPill tone="amber" label="Waiting for approval" />;
  }
  if (task.status === "in_progress") {
    return <StatusPill tone="mint" label="Running" />;
  }
  if (task.status === "in_review") {
    return <StatusPill tone="mint" label="Agent work completed" dot={false} />;
  }
  if (task.acceptanceStatus === "accepted") {
    return <StatusPill tone="mint" label="Accepted" dot={false} />;
  }
  return null;
}

export function TaskBoard({ model }: { model: TasksModel }) {
  const {
    filteredTasks,
    activeTask,
    viewMode,
    loading,
    setModalOpen,
    setSelectedId,
    handleMoveStatus,
    handleAcceptTask,
  } = model;

  const extraTasks = filteredTasks.filter(
    (t) => t.status === "failed" || t.status === "cancelled",
  );

  return (
    <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
      <TasksHeader model={model} />

      <div className="flex-1 overflow-auto p-5">
        {loading && filteredTasks.length === 0 ? (
          <SkeletonRows rows={4} />
        ) : viewMode === "backlog" || viewMode === "sprint" ? (
          <BacklogSprintView model={model} />
        ) : filteredTasks.length === 0 ? (
          <EmptyState
            icon={CheckSquare}
            title="No tasks yet"
            description="Create a goal or task to coordinate agents across the Kanban board and sprints."
            action={{ label: "New goal", onClick: () => setModalOpen(true) }}
          />
        ) : viewMode === "board" ? (
          <div className="space-y-4">
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-5">
              {BOARD_COLUMNS.map((col) => {
                const items = filteredTasks.filter((t) =>
                  col.id === "blocked"
                    ? t.status === "blocked" || t.status === "awaiting_approval"
                    : t.status === col.id,
                );
                return (
                  <div
                    key={col.id}
                    className="flex min-h-[280px] flex-col rounded-xl border border-border-subtle bg-surface p-3"
                  >
                    <div className="flex items-center justify-between border-b border-border-subtle pb-2">
                      <span className="flex items-center gap-1.5 text-xs font-medium text-primary">
                        <CheckSquare className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
                        {col.label}
                      </span>
                      <span className="font-mono text-[11px] text-muted">{items.length}</span>
                    </div>

                    <div className="mt-2.5 space-y-2">
                      {items.length === 0 ? (
                        <div className="py-8 text-center text-xs text-muted">Empty</div>
                      ) : (
                        items.map((task) => {
                          const selected = activeTask?.id === task.id;
                          return (
                            <div
                              key={task.id}
                              onClick={() => setSelectedId(task.id)}
                              className={`relative cursor-pointer rounded-lg border p-3 transition-colors ${
                                selected
                                  ? "border-mint/50 bg-surface-elevated"
                                  : "border-border-subtle bg-canvas hover:border-border-strong"
                              }`}
                            >
                              {selected && (
                                <span className="absolute inset-y-2 left-0 w-0.5 rounded-r bg-mint" />
                              )}
                              <div className="flex items-start justify-between gap-2">
                                <span className="text-xs font-medium leading-snug text-primary">
                                  {task.title}
                                </span>
                                <StatusPill
                                  tone={priorityTone(task.priority)}
                                  label={task.priority}
                                  dot={false}
                                />
                              </div>

                              <div className="mt-2 flex flex-wrap items-center gap-1">
                                <TaskCardBadge task={task} />
                                {model.branches[task.id] && (
                                  <StatusPill tone="mint" label={model.branches[task.id]} dot={false} />
                                )}
                              </div>

                              <div className="mt-2 flex flex-wrap items-center justify-between gap-1 text-[10px] text-muted">
                                <span className="font-mono text-mint">
                                  {task.assigneeId
                                    ? `@${task.assigneeId}`
                                    : task.assignedAgentId
                                      ? `@${task.assignedAgentId}`
                                      : "Owner"}
                                </span>
                                {task.dueDate && (
                                  <span className="inline-flex items-center gap-1 font-mono">
                                    <Clock className="h-3 w-3" strokeWidth={1.75} />
                                    {task.dueDate}
                                  </span>
                                )}
                              </div>

                              <div
                                className="mt-2 flex items-center justify-between gap-1 border-t border-border-subtle pt-2"
                                onClick={(e) => e.stopPropagation()}
                              >
                                <select
                                  aria-label={`Move ${task.title}`}
                                  value={
                                    task.status === "awaiting_approval"
                                      ? "blocked"
                                      : task.status
                                  }
                                  onChange={(e) =>
                                    void handleMoveStatus(task.id, e.target.value as TaskStatus)
                                  }
                                  className="rounded border border-border-subtle bg-surface px-1.5 py-0.5 text-[10px] text-secondary focus:outline-none"
                                >
                                  {BOARD_COLUMNS.map((c) => (
                                    <option key={c.id} value={c.id}>
                                      {c.label}
                                    </option>
                                  ))}
                                </select>
                                {task.status === "in_review" && (
                                  <button
                                    type="button"
                                    onClick={() => void handleAcceptTask(task.id)}
                                    className="inline-flex items-center gap-1 rounded bg-mint px-2 py-0.5 text-[10px] font-semibold text-mint-text hover:opacity-90"
                                  >
                                    <CheckCircle2 className="h-3 w-3" strokeWidth={1.75} />
                                    <span>Accept</span>
                                  </button>
                                )}
                              </div>
                            </div>
                          );
                        })
                      )}
                    </div>
                  </div>
                );
              })}
            </div>

            {extraTasks.length > 0 && (
              <div className="rounded-xl border border-border-subtle bg-surface p-3.5">
                <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">
                  Failed &amp; Cancelled ({extraTasks.length})
                </div>
                <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                  {extraTasks.map((task) => (
                    <button
                      key={task.id}
                      type="button"
                      onClick={() => setSelectedId(task.id)}
                      className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-left text-xs hover:border-border-strong"
                    >
                      <span className="truncate font-medium text-primary">{task.title}</span>
                      <StatusPill
                        tone={statusTone(task.status)}
                        label={STATUS_LABEL[task.status]}
                      />
                    </button>
                  ))}
                </div>
              </div>
            )}
          </div>
        ) : filteredTasks.length === 0 ? (
          <div className="rounded-xl border border-border-subtle bg-surface p-6 text-center">
            <Sparkles className="mx-auto h-6 w-6 text-muted" strokeWidth={1.75} />
            <p className="mt-3 text-sm font-medium text-primary">No tasks matched</p>
            <p className="mt-1 text-xs text-secondary">
              Adjust filters or create a task to track parallel runs.
            </p>
          </div>
        ) : (
          <div className="space-y-2">
            {filteredTasks.map((task) => {
              const selected = activeTask?.id === task.id;
              return (
                <button
                  key={task.id}
                  type="button"
                  onClick={() => setSelectedId(task.id)}
                  className={`flex w-full items-center justify-between gap-4 rounded-xl border px-4 py-3 text-left transition-colors ${
                    selected
                      ? "border-mint/50 bg-surface-elevated"
                      : "border-border-subtle bg-surface hover:border-border-strong"
                  }`}
                >
                  <div className="min-w-0 flex-1">
                    <div className="text-sm font-medium text-primary">{task.title}</div>
                    <div className="mt-0.5 truncate text-xs text-secondary">
                      {task.goalPrompt}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <TaskCardBadge task={task} />
                    <StatusPill tone={priorityTone(task.priority)} label={task.priority} dot={false} />
                    <StatusPill tone={statusTone(task.status)} label={STATUS_LABEL[task.status]} />
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
