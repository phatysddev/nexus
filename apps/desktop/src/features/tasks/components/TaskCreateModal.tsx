import { Play, X } from "lucide-react";
import { useEffect } from "react";
import { Button, Checkbox, Modal, Select, Switch } from "../../../components/ui";
import type { TaskPriority, TaskStatus } from "../../../types";
import { type TasksModel } from "../hooks/useTasks";
import { BOARD_COLUMNS } from "../tasks";

export function TaskCreateModal({ model }: { model: TasksModel }) {
  const {
    modalOpen,
    setModalOpen,
    projects,
    sprints,
    createTitle,
    setCreateTitle,
    createDescription,
    setCreateDescription,
    createStatus,
    setCreateStatus,
    createDueDate,
    setCreateDueDate,
    createSprintId,
    setCreateSprintId,
    runWithAgent,
    setRunWithAgent,
    projectId,
    setProjectId,
    priority,
    setPriority,
    synthetic,
    setSynthetic,
    dispatching,
    handleCreateFromModal,
  } = model;

  useEffect(() => {
    if (!modalOpen) return;
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        setModalOpen(false);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [modalOpen, setModalOpen]);

  if (!modalOpen) return null;

  const canSubmit = Boolean(createTitle.trim() || createDescription.trim()) && !dispatching;

  return (
    <Modal variant="settings" onClick={() => setModalOpen(false)}>
      <div
        role="dialog"
        aria-modal="true"
        aria-label={runWithAgent ? "Dispatch goal with agent" : "New task"}
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-lg rounded-2xl border border-border-strong bg-surface p-5 shadow-[var(--shadow-popover)]"
      >
        <div className="flex items-center justify-between border-b border-border-subtle pb-3">
          <div>
            <h2 className="text-sm font-semibold text-primary">
              {runWithAgent ? "Dispatch goal with agent" : "New task"}
            </h2>
            <p className="mt-0.5 text-xs text-secondary">
              {runWithAgent
                ? "Plan and dispatch to workspace agents with governed approval gates."
                : "Capture a task directly on your board, list, or active sprint."}
            </p>
          </div>
          <button
            type="button"
            aria-label="Close"
            onClick={() => setModalOpen(false)}
            className="flex h-7 w-7 items-center justify-center rounded-lg text-muted hover:bg-surface-elevated hover:text-primary"
          >
            <X className="size-4" strokeWidth={1.75} />
          </button>
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            void handleCreateFromModal();
          }}
          className="mt-4 space-y-3.5 text-xs"
        >
          <div>
            <label htmlFor="task-create-title" className="block font-medium text-secondary">
              Title
            </label>
            <input
              id="task-create-title"
              autoFocus
              type="text"
              placeholder={runWithAgent ? "Short title (optional)" : "What needs to get done?"}
              value={createTitle}
              onChange={(e) => setCreateTitle(e.target.value)}
              className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary outline-none placeholder:text-muted focus:border-mint/50"
            />
          </div>

          <div>
            <label htmlFor="task-create-desc" className="block font-medium text-secondary">
              {runWithAgent ? "Goal prompt" : "Description"}
            </label>
            <textarea
              id="task-create-desc"
              rows={3}
              placeholder={
                runWithAgent
                  ? "Describe the goal for agents (start with /fix for isolated worktree edits)…"
                  : "Optional details, acceptance notes, or context…"
              }
              value={createDescription}
              onChange={(e) => setCreateDescription(e.target.value)}
              className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary outline-none placeholder:text-muted focus:border-mint/50"
            />
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-1">
              <label className="block font-medium text-secondary">Project</label>
              <Select
                ariaLabel="Project"
                size="sm"
                value={projectId}
                onChange={setProjectId}
                options={[
                  { value: "", label: runWithAgent ? "Auto-detect" : "No project" },
                  ...projects.map((p) => ({ value: p.id, label: p.name })),
                ]}
              />
            </div>

            <div className="space-y-1">
              <label className="block font-medium text-secondary">Priority</label>
              <Select
                ariaLabel="Priority"
                size="sm"
                value={priority}
                onChange={(val) => setPriority(val as TaskPriority)}
                options={[
                  { value: "high", label: "High", dot: "danger" },
                  { value: "medium", label: "Medium", dot: "amber" },
                  { value: "normal", label: "Normal", dot: "muted" },
                ]}
              />
            </div>
          </div>

          {!runWithAgent && (
            <div className="grid grid-cols-3 gap-3">
              <div className="space-y-1">
                <label className="block font-medium text-secondary">Status</label>
                <Select
                  ariaLabel="Initial status"
                  size="sm"
                  value={createStatus}
                  onChange={(val) => setCreateStatus(val as TaskStatus)}
                  options={BOARD_COLUMNS.map((c) => ({ value: c.id, label: c.label }))}
                />
              </div>

              <div className="space-y-1">
                <label htmlFor="task-create-due" className="block font-medium text-secondary">
                  Due date
                </label>
                <input
                  id="task-create-due"
                  type="date"
                  value={createDueDate}
                  onChange={(e) => setCreateDueDate(e.target.value)}
                  className="h-8 w-full rounded-lg border border-border-subtle bg-canvas px-2 font-mono text-[11px] text-primary outline-none focus:border-mint/50"
                />
              </div>

              <div className="space-y-1">
                <label className="block font-medium text-secondary">Sprint</label>
                <Select
                  ariaLabel="Sprint"
                  size="sm"
                  value={createSprintId}
                  onChange={setCreateSprintId}
                  options={[
                    { value: "", label: "Backlog" },
                    ...sprints.map((s) => ({ value: s.id, label: s.name })),
                  ]}
                />
              </div>
            </div>
          )}

          {/* Unified Agent / Goal toggle */}
          <div className="space-y-2.5 rounded-xl border border-border-subtle bg-surface-recessed p-3">
            <div className="flex items-center justify-between gap-3">
              <div>
                <div className="text-xs font-medium text-primary">Run with Agent / Goal</div>
                <div className="text-[11px] text-muted">
                  Orchestrate external or workspace agents immediately
                </div>
              </div>
              <Switch
                checked={runWithAgent}
                label="Run with Agent or Goal"
                hideLabel
                onChange={setRunWithAgent}
              />
            </div>

            {runWithAgent && (
              <div className="border-t border-border-subtle pt-2.5">
                <Checkbox
                  checked={synthetic}
                  onChange={setSynthetic}
                  label="Use synthetic agent fixtures (deterministic test run)"
                />
              </div>
            )}
          </div>

          <div className="flex items-center justify-end gap-2 border-t border-border-subtle pt-3.5">
            <Button variant="secondary" onClick={() => setModalOpen(false)}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!canSubmit}>
              {runWithAgent ? (
                <span className="inline-flex items-center gap-1.5">
                  <Play className="size-3.5" strokeWidth={1.75} />
                  {dispatching ? "Dispatching…" : "Plan & Dispatch"}
                </span>
              ) : dispatching ? (
                "Creating…"
              ) : (
                "Create task"
              )}
            </Button>
          </div>
        </form>
      </div>
    </Modal>
  );
}
