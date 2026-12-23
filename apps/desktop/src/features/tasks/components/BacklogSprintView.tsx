import { ArrowRight, CheckCircle2, Layers, Milestone, Plus, Sparkles } from "lucide-react";
import { useState } from "react";
import { Button, Select, StatusPill } from "../../../components/ui";
import { type TasksModel } from "../hooks/useTasks";
import { priorityDotClass, STATUS_LABEL, statusTone } from "../tasks";

export function BacklogSprintView({ model }: { model: TasksModel }) {
  const {
    viewMode,
    filteredTasks,
    sprints,
    activeSprint,
    sprintProgress,
    activeProjectFilter,
    projects,
    setSelectedId,
    sprintFormOpen,
    setSprintFormOpen,
    handleAssignSprint,
    handleMoveStatus,
    handleAcceptTask,
    handleCreateSprint,
    handleCompleteSprint,
    openCreateModal,
  } = model;

  const [newSprintName, setNewSprintName] = useState("");
  const [newSprintGoal, setNewSprintGoal] = useState("");

  async function submitSprint() {
    const pid =
      activeProjectFilter !== "all" ? activeProjectFilter : projects[0]?.id ?? "personal";
    if (!newSprintName.trim()) return;
    await handleCreateSprint(pid, newSprintName.trim(), newSprintGoal.trim());
    setNewSprintName("");
    setNewSprintGoal("");
  }

  const sprintForm = sprintFormOpen && (
    <div className="mb-5 flex flex-wrap items-center gap-2 rounded-xl border border-border-subtle bg-surface p-3 highlight-top">
      <input
        autoFocus
        type="text"
        placeholder="Sprint name (e.g. Sprint 04)"
        value={newSprintName}
        onChange={(e) => setNewSprintName(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") void submitSprint();
          if (e.key === "Escape") setSprintFormOpen(false);
        }}
        className="min-w-[180px] flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs text-primary outline-none focus:border-mint/50"
      />
      <input
        type="text"
        placeholder="Goal (optional)"
        value={newSprintGoal}
        onChange={(e) => setNewSprintGoal(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") void submitSprint();
          if (e.key === "Escape") setSprintFormOpen(false);
        }}
        className="min-w-[200px] flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs text-primary outline-none focus:border-mint/50"
      />
      <Button variant="secondary" onClick={() => setSprintFormOpen(false)}>
        Cancel
      </Button>
      <Button variant="primarySmall" disabled={!newSprintName.trim()} onClick={() => void submitSprint()}>
        Start sprint
      </Button>
    </div>
  );

  if (viewMode === "backlog") {
    const backlogTasks = filteredTasks.filter((t) => !t.sprintId);
    return (
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[1040px] px-6 py-5 sm:px-8">
          <div className="mb-4 flex items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <Layers className="size-4 text-muted" strokeWidth={1.75} />
              <h2 className="text-sm font-medium text-primary">Backlog</h2>
              <span className="font-mono text-xs tabular-nums text-muted">
                {backlogTasks.length}
              </span>
            </div>
            <button
              type="button"
              onClick={() => setSprintFormOpen((prev) => !prev)}
              className="inline-flex h-7 items-center gap-1 rounded-lg border border-border-subtle bg-surface px-2.5 text-xs font-medium text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
            >
              <Plus className="size-3.5" strokeWidth={1.75} />
              <span>New sprint</span>
            </button>
          </div>

          {sprintForm}

          {backlogTasks.length === 0 ? (
            <div className="py-14 text-center text-[13px] text-muted">
              Every task is assigned to a sprint.
            </div>
          ) : (
            <div className="divide-y divide-[var(--border-subtle)] border-y border-border-subtle">
              {backlogTasks.map((task) => (
                <div
                  key={task.id}
                  className="group flex flex-wrap items-center justify-between gap-3 px-2 py-2.5 text-[13px] transition-colors hover:bg-surface-elevated/50"
                >
                  <button
                    type="button"
                    onClick={() => setSelectedId(task.id)}
                    className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                  >
                    <span
                      className={`size-2 shrink-0 rounded-full ${priorityDotClass(task.priority)}`}
                    />
                    <span className="truncate font-medium text-primary">{task.title}</span>
                  </button>

                  <div className="flex shrink-0 items-center gap-2">
                    <button
                      type="button"
                      onClick={() => void handleMoveStatus(task.id, "todo")}
                      className="hidden items-center gap-1 rounded-md px-2 py-1 text-[11px] text-secondary opacity-0 transition-opacity hover:bg-surface-elevated hover:text-primary group-hover:inline-flex"
                    >
                      <ArrowRight className="size-3" strokeWidth={1.75} />
                      To Do
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        openCreateModal({
                          runWithAgent: true,
                          title: task.title,
                          description: task.goalPrompt,
                          projectId: task.projectId ?? undefined,
                        })
                      }
                      className="hidden items-center gap-1 rounded-md px-2 py-1 text-[11px] text-mint opacity-0 transition-opacity hover:bg-mint-bg group-hover:inline-flex"
                    >
                      <Sparkles className="size-3" strokeWidth={1.75} />
                      Run with Agent
                    </button>
                    <div className="w-[144px]">
                      <Select
                        ariaLabel={`Assign ${task.title} to sprint`}
                        size="sm"
                        align="right"
                        value={task.sprintId ?? ""}
                        onChange={(val) => void handleAssignSprint(task.id, val || null)}
                        options={[
                          { value: "", label: "Add to Sprint" },
                          ...sprints.map((s) => ({ value: s.id, label: s.name })),
                        ]}
                      />
                    </div>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    );
  }

  const sprintTasks = activeSprint
    ? filteredTasks.filter((t) => t.sprintId === activeSprint.id)
    : [];
  const pct =
    sprintProgress.total > 0
      ? Math.round((sprintProgress.done / sprintProgress.total) * 100)
      : 0;

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-[1040px] px-6 py-5 sm:px-8">
        {sprintForm}

        {!activeSprint ? (
          <div className="mx-auto flex max-w-md flex-col items-center justify-center py-20 text-center">
            <div className="mb-4 flex h-11 w-11 items-center justify-center rounded-xl border border-border-subtle bg-surface text-muted highlight-top">
              <Milestone className="size-5" strokeWidth={1.75} />
            </div>
            <h2 className="text-base font-semibold tracking-tight text-primary">
              No active sprint
            </h2>
            <p className="mt-1.5 text-[13px] text-secondary">
              Start a focused sprint to group backlog tasks and track progress cleanly.
            </p>
            <button
              type="button"
              onClick={() => setSprintFormOpen(true)}
              className="mt-5 inline-flex h-8 items-center gap-1.5 rounded-lg bg-mint px-3.5 text-[13px] font-medium text-mint-text transition-opacity hover:opacity-90"
            >
              <Plus className="size-3.5" strokeWidth={2} />
              <span>Start sprint</span>
            </button>
          </div>
        ) : (
          <div className="space-y-4">
            <div className="flex flex-wrap items-end justify-between gap-4 border-b border-border-subtle pb-4">
              <div className="space-y-1">
                <div className="flex items-center gap-2">
                  <Milestone className="size-4 text-mint" strokeWidth={1.75} />
                  <h2 className="text-base font-semibold text-primary">{activeSprint.name}</h2>
                  <span className="font-mono text-xs tabular-nums text-muted">
                    {sprintProgress.done}/{sprintProgress.total} done
                  </span>
                </div>
                {activeSprint.goal && (
                  <p className="text-xs text-secondary">{activeSprint.goal}</p>
                )}
                <div className="h-[3px] w-48 overflow-hidden rounded-full bg-border-subtle">
                  <div
                    className="h-full rounded-full bg-mint transition-[width] duration-200"
                    style={{ width: `${pct}%` }}
                  />
                </div>
              </div>

              <div className="flex items-center gap-2">
                <Button variant="secondary" onClick={() => setSprintFormOpen((prev) => !prev)}>
                  <Plus className="size-3.5" strokeWidth={1.75} />
                  New sprint
                </Button>
                <Button variant="primarySmall" onClick={() => void handleCompleteSprint(activeSprint)}>
                  Complete sprint
                </Button>
              </div>
            </div>

            {sprintTasks.length === 0 ? (
              <div className="py-14 text-center text-[13px] text-muted">
                No tasks in this sprint yet. Move tasks from the Backlog tab.
              </div>
            ) : (
              <div className="divide-y divide-[var(--border-subtle)] border-b border-border-subtle">
                {sprintTasks.map((task) => (
                  <div
                    key={task.id}
                    className="flex flex-wrap items-center justify-between gap-3 px-2 py-2.5 text-[13px] hover:bg-surface-elevated/50"
                  >
                    <button
                      type="button"
                      onClick={() => setSelectedId(task.id)}
                      className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                    >
                      <span
                        className={`size-2 shrink-0 rounded-full ${priorityDotClass(task.priority)}`}
                      />
                      <span className="truncate font-medium text-primary">{task.title}</span>
                    </button>
                    <div className="flex items-center gap-2">
                      <StatusPill
                        tone={statusTone(task.status)}
                        label={
                          task.acceptanceStatus === "accepted"
                            ? "Accepted"
                            : STATUS_LABEL[task.status]
                        }
                      />
                      {task.status === "in_review" && (
                        <button
                          type="button"
                          onClick={() => void handleAcceptTask(task.id)}
                          className="inline-flex items-center gap-1 rounded-md bg-mint px-2 py-0.5 text-[11px] font-semibold text-mint-text hover:opacity-90"
                        >
                          <CheckCircle2 className="size-3" strokeWidth={1.75} />
                          Accept
                        </button>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
