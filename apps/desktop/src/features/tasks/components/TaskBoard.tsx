import { CheckSquare, Columns3, List, Plus, Sparkles } from "lucide-react";
import { Button, StatusPill } from "../../../components/ui";
import { type TasksModel } from "../hooks/useTasks";
import { BOARD_COLUMNS, priorityTone, STATUS_LABEL, statusTone } from "../tasks";

export function TaskBoard({ model }: { model: TasksModel }) {
  const {
    tasks,
    activeTask,
    viewMode,
    setViewMode,
    setSelectedId,
    setModalOpen,
    dispatching,
  } = model;

  const extraTasks = tasks.filter(
    (t) => t.status === "failed" || t.status === "cancelled",
  );

  return (
    <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
      <div className="border-b border-border-subtle px-6 py-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Tasks
            </h1>
            <p className="mt-0.5 text-[13px] text-secondary">
              Goal decomposition, parallel external agent runs, and approval gates.
            </p>
          </div>

          <div className="flex items-center gap-2">
            <div className="inline-flex rounded-lg border border-border-subtle bg-surface p-0.5">
              <button
                type="button"
                onClick={() => setViewMode("board")}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-xs ${
                  viewMode === "board"
                    ? "bg-surface-elevated text-primary"
                    : "text-muted hover:text-primary"
                }`}
              >
                <Columns3 className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Board</span>
              </button>
              <button
                type="button"
                onClick={() => setViewMode("list")}
                className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-xs ${
                  viewMode === "list"
                    ? "bg-surface-elevated text-primary"
                    : "text-muted hover:text-primary"
                }`}
              >
                <List className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>List</span>
              </button>
            </div>

            <Button
              variant="primary"
              disabled={dispatching}
              onClick={() => setModalOpen(true)}
            >
              <Plus className="h-4 w-4" strokeWidth={2} />
              <span>{dispatching ? "Dispatching…" : "New Goal / Task"}</span>
            </Button>
          </div>
        </div>
      </div>

      <div className="flex-1 overflow-auto p-5">
        {viewMode === "board" ? (
          <div className="space-y-4">
            <div className="grid grid-cols-1 gap-3 xl:grid-cols-4">
              {BOARD_COLUMNS.map((col) => {
                const items = tasks.filter((t) => t.status === col.id);
                return (
                  <div
                    key={col.id}
                    className="flex min-h-[260px] flex-col rounded-xl border border-border-subtle bg-surface p-3"
                  >
                    <div className="flex items-center justify-between border-b border-border-subtle pb-2">
                      <span className="flex items-center gap-1.5 text-xs font-medium text-primary">
                        <CheckSquare className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
                        {col.label}
                      </span>
                      <span className="font-mono text-[11px] text-muted">
                        {items.length}
                      </span>
                    </div>

                    <div className="mt-2.5 space-y-2">
                      {items.length === 0 ? (
                        <div className="py-8 text-center text-xs text-muted">
                          Empty
                        </div>
                      ) : (
                        items.map((task) => {
                          const selected = activeTask?.id === task.id;
                          return (
                            <button
                              key={task.id}
                              type="button"
                              onClick={() => setSelectedId(task.id)}
                              className={`relative w-full rounded-lg border p-3 text-left transition-colors ${
                                selected
                                  ? "border-mint/50 bg-surface-elevated"
                                  : "border-border-subtle bg-canvas hover:border-border-strong"
                              }`}
                            >
                              {selected && (
                                <span className="absolute inset-y-2 left-0 w-0.5 rounded-r bg-mint" />
                              )}
                              <div className="flex items-start justify-between gap-2">
                                <span className="text-xs font-medium text-primary">
                                  {task.title} {model.branches[task.id] && <StatusPill tone="mint" label={model.branches[task.id]} />}
                                </span>
                                <StatusPill
                                  tone={priorityTone(task.priority)}
                                  label={task.priority}
                                  dot={false}
                                />
                              </div>
                              {task.summary && (
                                <p className="mt-1 line-clamp-2 text-[11px] text-secondary">
                                  {task.summary}
                                </p>
                              )}
                              {task.participatingAgents.length > 0 && (
                                <div className="mt-2 flex flex-wrap gap-1">
                                  {task.participatingAgents.map((ag) => (
                                    <span
                                      key={ag}
                                      className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 font-mono text-[10px] text-mint"
                                    >
                                      @{ag}
                                    </span>
                                  ))}
                                </div>
                              )}
                            </button>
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
                      <span className="truncate font-medium text-primary">
                        {task.title} {model.branches[task.id] && <StatusPill tone="mint" label={model.branches[task.id]} />}
                      </span>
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
        ) : tasks.length === 0 ? (
          <div className="rounded-xl border border-border-subtle bg-surface p-6 text-center">
            <Sparkles className="mx-auto h-6 w-6 text-muted" strokeWidth={1.75} />
            <p className="mt-3 text-sm font-medium text-primary">
              No tasks dispatched yet
            </p>
            <p className="mt-1 text-xs text-secondary">
              Launch a Security Audit goal or create a task to track parallel runs.
            </p>
          </div>
        ) : (
          <div className="space-y-2">
            {tasks.map((task) => {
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
                    <div className="text-sm font-medium text-primary">
                      {task.title} {model.branches[task.id] && <StatusPill tone="mint" label={model.branches[task.id]} />}
                    </div>
                    <div className="mt-0.5 truncate text-xs text-secondary">
                      {task.goalPrompt}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <StatusPill
                      tone={priorityTone(task.priority)}
                      label={task.priority}
                      dot={false}
                    />
                    <StatusPill
                      tone={statusTone(task.status)}
                      label={STATUS_LABEL[task.status]}
                    />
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
