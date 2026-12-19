import { useState } from "react";
import { CheckCircle2, Layers, Milestone, Plus } from "lucide-react";
import { Button, Card, StatusPill } from "../../../components/ui";
import { type TasksModel } from "../hooks/useTasks";
import { priorityTone, STATUS_LABEL, statusTone } from "../tasks";

export function BacklogSprintView({ model }: { model: TasksModel }) {
  const {
    viewMode,
    filteredTasks,
    sprints,
    activeSprint,
    activeProjectFilter,
    projects,
    setSelectedId,
    handleAssignSprint,
    handleAcceptTask,
    handleCreateSprint,
  } = model;

  const [newSprintName, setNewSprintName] = useState("");
  const [newSprintGoal, setNewSprintGoal] = useState("");

  async function submitSprint() {
    const pid =
      activeProjectFilter !== "all"
        ? activeProjectFilter
        : projects[0]?.id ?? "personal";
    if (!newSprintName.trim()) return;
    await handleCreateSprint(pid, newSprintName.trim(), newSprintGoal.trim());
    setNewSprintName("");
    setNewSprintGoal("");
  }

  if (viewMode === "backlog") {
    const backlogTasks = filteredTasks.filter((t) => !t.sprintId);
    return (
      <div className="space-y-4">
        <Card variant="form">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Layers className="h-4 w-4 text-mint" strokeWidth={1.75} />
              <h2 className="text-sm font-medium text-primary">
                Backlog ({backlogTasks.length})
              </h2>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <input
                type="text"
                placeholder="New sprint name (e.g. Sprint 04)"
                value={newSprintName}
                onChange={(e) => setNewSprintName(e.target.value)}
                className="rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
              />
              <input
                type="text"
                placeholder="Goal (optional)"
                value={newSprintGoal}
                onChange={(e) => setNewSprintGoal(e.target.value)}
                className="rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
              />
              <Button variant="primarySmall" onClick={() => void submitSprint()}>
                <Plus className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Create sprint</span>
              </Button>
            </div>
          </div>
        </Card>

        {backlogTasks.length === 0 ? (
          <div className="rounded-xl border border-border-subtle bg-surface p-6 text-center text-xs text-muted">
            Every task is assigned to a sprint.
          </div>
        ) : (
          <div className="space-y-2">
            {backlogTasks.map((task) => (
              <div
                key={task.id}
                className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border-subtle bg-surface px-4 py-3 text-xs hover:border-border-strong"
              >
                <button
                  type="button"
                  onClick={() => setSelectedId(task.id)}
                  className="min-w-0 flex-1 text-left"
                >
                  <div className="font-medium text-primary">{task.title}</div>
                  <div className="mt-0.5 truncate text-[11px] text-secondary">
                    {task.goalPrompt}
                  </div>
                </button>
                <div className="flex items-center gap-2">
                  <StatusPill tone={priorityTone(task.priority)} label={task.priority} dot={false} />
                  <select
                    aria-label={`Assign ${task.title} to sprint`}
                    value={task.sprintId ?? ""}
                    onChange={(e) =>
                      void handleAssignSprint(task.id, e.target.value || null)
                    }
                    className="rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] text-primary"
                  >
                    <option value="">Backlog</option>
                    {sprints.map((s) => (
                      <option key={s.id} value={s.id}>
                        Move to {s.name}
                      </option>
                    ))}
                  </select>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    );
  }

  // Sprint tab
  const sprintTasks = activeSprint
    ? filteredTasks.filter((t) => t.sprintId === activeSprint.id)
    : [];

  return (
    <div className="space-y-4">
      <Card variant="form">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Milestone className="h-4 w-4 text-mint" strokeWidth={1.75} />
            <div>
              <h2 className="text-sm font-medium text-primary">
                {activeSprint ? activeSprint.name : "No active sprint"}
              </h2>
              <p className="text-xs text-secondary">
                {activeSprint?.goal || "Create a sprint from the Backlog tab to track scoped work."}
              </p>
            </div>
          </div>
          {activeSprint && (
            <StatusPill tone="mint" label={activeSprint.status} />
          )}
        </div>
      </Card>

      {sprintTasks.length === 0 ? (
        <div className="rounded-xl border border-border-subtle bg-surface p-6 text-center text-xs text-muted">
          No tasks in this sprint yet. Move tasks from the Backlog tab.
        </div>
      ) : (
        <div className="space-y-2">
          {sprintTasks.map((task) => (
            <div
              key={task.id}
              className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border-subtle bg-surface px-4 py-3 text-xs hover:border-border-strong"
            >
              <button
                type="button"
                onClick={() => setSelectedId(task.id)}
                className="min-w-0 flex-1 text-left"
              >
                <div className="font-medium text-primary">{task.title}</div>
                <div className="mt-0.5 text-[11px] text-secondary">
                  {task.assigneeId ? `@${task.assigneeId}` : "Owner"}
                  {task.dueDate ? ` · Due ${task.dueDate}` : ""}
                </div>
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
                    className="inline-flex items-center gap-1 rounded-lg bg-mint px-2.5 py-1 text-[11px] font-semibold text-mint-text hover:opacity-90"
                  >
                    <CheckCircle2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                    <span>Accept</span>
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
