import { Play, X } from "lucide-react";
import { Button, Modal } from "../../../components/ui";
import type { TaskPriority } from "../../../types";
import { type TasksModel } from "../hooks/useTasks";

export function GoalModal({ model }: { model: TasksModel }) {
  const {
    modalOpen,
    setModalOpen,
    projects,
    goalPrompt,
    setGoalPrompt,
    projectId,
    setProjectId,
    priority,
    setPriority,
    synthetic,
    setSynthetic,
    dispatching,
    handleDispatchGoal,
    handleCreateTodo,
  } = model;

  if (!modalOpen) return null;

  return (
    <Modal variant="settings">
      <div className="w-full max-w-lg rounded-xl border border-border-strong bg-surface p-5 shadow-2xl">
        <div className="flex items-center justify-between border-b border-border-subtle pb-3">
          <div>
            <h2 className="text-sm font-semibold text-primary">
              Dispatch Goal or Create Task
            </h2>
            <p className="text-xs text-secondary">
              For edits, start with /fix, leave synthetic fixtures off, and choose a project and agent with Isolated Worktree access.
            </p>
          </div>
          <button
            type="button"
            onClick={() => setModalOpen(false)}
            className="rounded-lg p-1 text-muted hover:bg-surface-elevated hover:text-primary"
          >
            <X className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>

        <div className="mt-4 space-y-4 text-xs">
          <div>
            <label className="block font-medium text-secondary">Goal Prompt</label>
            <textarea
              rows={3}
              value={goalPrompt}
              onChange={(e) => setGoalPrompt(e.target.value)}
              className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
            />
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block font-medium text-secondary">Project</label>
              <select
                value={projectId}
                onChange={(e) => setProjectId(e.target.value)}
                className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs text-primary focus:border-border-strong focus:outline-none"
              >
                <option value="">Auto-detect from goal</option>
                {projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="block font-medium text-secondary">Priority</label>
              <select
                value={priority}
                onChange={(e) => setPriority(e.target.value as TaskPriority)}
                className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs text-primary focus:border-border-strong focus:outline-none"
              >
                <option value="high">High</option>
                <option value="medium">Medium</option>
                <option value="normal">Normal</option>
              </select>
            </div>
          </div>

          <label className="flex items-center gap-2 text-secondary">
            <input
              type="checkbox"
              checked={synthetic}
              onChange={(e) => setSynthetic(e.target.checked)}
              className="rounded border-border-strong bg-canvas"
            />
            <span>Run with synthetic External Agent fixtures (deterministic)</span>
          </label>
        </div>

        <div className="mt-5 flex justify-end gap-2 border-t border-border-subtle pt-4">
          <Button variant="secondary" onClick={() => setModalOpen(false)}>
            Cancel
          </Button>
          <Button
            variant="draft"
            disabled={dispatching || !goalPrompt.trim()}
            onClick={() => void handleCreateTodo()}
          >
            Save as To Do
          </Button>
          <Button
            variant="primarySmall"
            disabled={dispatching || !goalPrompt.trim()}
            onClick={() => void handleDispatchGoal()}
          >
            <span className="inline-flex items-center gap-1.5">
              <Play className="h-3.5 w-3.5" strokeWidth={1.75} />
              Plan &amp; Dispatch
            </span>
          </Button>
        </div>
      </div>
    </Modal>
  );
}
