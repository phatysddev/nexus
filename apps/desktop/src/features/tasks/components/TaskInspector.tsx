import { SlideOverDrawer } from "../../../components/ui/SlideOverDrawer";
import {
  CheckCircle2,
  ExternalLink,
  OctagonX,
  ShieldAlert,
} from "lucide-react";
import { useRef, useState } from "react";
import { Button, Select } from "../../../components/ui";
import type { TaskPriority, TaskRecord, TaskStatus } from "../../../types";
import { type TasksModel } from "../hooks/useTasks";
import { BOARD_COLUMNS } from "../tasks";
import { TaskInspectorActions } from "./TaskInspectorActions";
import { TaskInspectorDetails } from "./TaskInspectorDetails";
import { TaskInspectorRuns } from "./TaskInspectorRuns";

export function TaskInspector({ model }: { model: TasksModel }) {
  const task = model.activeTask;
  return task && <TaskInspectorContent key={task.id} model={model} activeTask={task} />;
}

function TaskInspectorContent({ model, activeTask }: { model: TasksModel; activeTask: TaskRecord }) {
  const {
    projects,
    sprints,
    runs,
    activeLiveLogs,
    cancelling,
    error,
    setSelectedId,
    handleMoveStatus,
    handleUpdateTask,
    handleDeleteTask,
    handleAcceptTask,
    handleCancelRun,
    handleRevealArtifact,
    handleOpenRunLog,
    onOpenApprovals,
    onOpenChat,
  } = model;

  const [titleDraft, setTitleDraft] = useState(activeTask.title);
  const [descDraft, setDescDraft] = useState(activeTask.goalPrompt);
  const [confirmation, setConfirmation] = useState<"cancel" | "delete" | null>(null);
  const [deleting, setDeleting] = useState(false);
  const pendingDesc = useRef<{ value: string; result: Promise<boolean> } | null>(null);
  const savedDesc = useRef(activeTask.goalPrompt);

  function saveTitle() {
    const trimmed = titleDraft.trim();
    if (trimmed && trimmed !== activeTask.title) {
      void handleUpdateTask(activeTask.id, { title: trimmed });
    } else {
      setTitleDraft(activeTask.title);
    }
  }

  function saveDesc(): Promise<boolean> {
    const value = descDraft.trim();
    const pending = pendingDesc.current;
    if (pending?.value === value) return pending.result;
    if (!pending && savedDesc.current === value) return Promise.resolve(true);

    const result = (pending?.result ?? Promise.resolve(true)).then(async () => {
      if (savedDesc.current === value) return true;
      const saved = await handleUpdateTask(activeTask.id, { goalPrompt: value });
      if (saved) savedDesc.current = value;
      return saved;
    }).finally(() => {
      if (pendingDesc.current?.result === result) pendingDesc.current = null;
    });
    pendingDesc.current = { value, result };
    return result;
  }

  async function dismissInspector() {
    if (deleting) return;
    if (confirmation) {
      setConfirmation(null);
      return;
    }
    // Escape can unmount the dialog before WebKit dispatches the textarea blur.
    if (await saveDesc()) {
      setSelectedId((selectedId) => selectedId === activeTask.id ? null : selectedId);
    }
  }

  async function confirmDelete() {
    if (deleting) return;
    setDeleting(true);
    if (!(await handleDeleteTask(activeTask.id))) setDeleting(false);
  }

  return (
    <SlideOverDrawer label="Task inspector" panelId="task-inspector" width={420} onRequestClose={() => void dismissInspector()}>
      <header className="flex shrink-0 items-center justify-between gap-2 border-b border-border-subtle px-4 py-3">
        <div className="flex min-w-0 items-center gap-2">
          <div className="w-[132px]">
            <Select
              ariaLabel="Task status"
              size="sm"
              value={activeTask.status === "awaiting_approval" ? "blocked" : activeTask.status}
              onChange={(val) => void handleMoveStatus(activeTask.id, val as TaskStatus)}
              options={[
                ...BOARD_COLUMNS.map((c) => ({ value: c.id, label: c.label })),
                ...(activeTask.status === "failed" || activeTask.status === "cancelled"
                  ? [{ value: activeTask.status, label: activeTask.status === "failed" ? "Failed" : "Cancelled" }]
                  : []),
              ]}
            />
          </div>
          <div className="w-[104px]">
            <Select
              ariaLabel="Task priority"
              size="sm"
              value={activeTask.priority}
              onChange={(val) =>
                void handleUpdateTask(activeTask.id, { priority: val as TaskPriority })
              }
              options={[
                { value: "high", label: "High", dot: "danger" },
                { value: "medium", label: "Medium", dot: "amber" },
                { value: "normal", label: "Normal", dot: "muted" },
              ]}
            />
          </div>
        </div>

        <TaskInspectorActions
          disabled={deleting}
          onClose={() => void dismissInspector()}
          onContinue={() => onOpenChat(activeTask.goalPrompt)}
          onCancelTask={() => setConfirmation("cancel")}
          onDeleteTask={() => setConfirmation("delete")}
        />
      </header>
      <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4 text-xs">
        {error && (
          <div role="alert" className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-danger">
            {error}
          </div>
        )}

        {confirmation && (
          <div className="space-y-2 rounded-xl border border-danger/30 bg-danger-bg px-3 py-2">
            <p role="status" className="break-words text-danger">
              {confirmation === "delete"
                ? `Permanently delete “${activeTask.title}” and its run history?`
                : "Mark this task as cancelled?"}
            </p>
            <div className="flex justify-end gap-2">
              <Button autoFocus variant="secondary" disabled={deleting} onClick={() => setConfirmation(null)}>Keep task</Button>
              <button
                type="button"
                disabled={deleting}
                onClick={() => {
                  if (confirmation === "delete") {
                    void confirmDelete();
                  } else {
                    setConfirmation(null);
                    void handleMoveStatus(activeTask.id, "cancelled");
                  }
                }}
                className="rounded-lg bg-danger px-2.5 py-1.5 text-xs font-medium text-danger-text disabled:opacity-50"
              >
                {confirmation === "delete" ? (deleting ? "Deleting…" : "Delete task") : "Confirm cancellation"}
              </button>
            </div>
          </div>
        )}
        <div className="space-y-2">
          <input
            aria-label="Task title"
            value={titleDraft}
            onChange={(e) => setTitleDraft(e.target.value)}
            onBlur={saveTitle}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
            }}
            className="w-full rounded-md bg-transparent text-base font-semibold tracking-tight text-primary outline-none focus:bg-surface-recessed focus:px-2 focus:py-1"
          />
          <textarea
            aria-label="Task description"
            rows={3}
            value={descDraft}
            onChange={(e) => setDescDraft(e.target.value)}
            onBlur={() => { if (!deleting) void saveDesc(); }}
            onKeyDown={(e) => {
              if ((e.metaKey || e.ctrlKey) && e.key === "Enter") e.currentTarget.blur();
            }}
            placeholder="Add description or goal context…"
            className="w-full resize-none rounded-md bg-transparent text-[13px] leading-relaxed text-secondary outline-none placeholder:text-muted focus:bg-surface-recessed focus:p-2"
          />
        </div>
        {activeTask.approvalId !== null && (
          <button
            type="button"
            onClick={() => onOpenApprovals(activeTask.approvalId ?? undefined)}
            className="flex w-full items-center justify-between gap-2 rounded-xl border border-amber/30 bg-amber-bg px-3 py-2.5 text-left text-xs font-medium text-amber transition-opacity hover:opacity-90"
          >
            <span className="inline-flex items-center gap-2">
              <ShieldAlert className="size-4 shrink-0" strokeWidth={1.75} />
              Pending Approval #{activeTask.approvalId}
            </span>
            <ExternalLink className="size-3.5 shrink-0" strokeWidth={1.75} />
          </button>
        )}

        <TaskInspectorDetails task={activeTask} projects={projects} sprints={sprints}
          onRevealArtifact={handleRevealArtifact} />
        <TaskInspectorRuns
          runs={runs}
          liveLogs={activeLiveLogs}
          cancelling={cancelling}
          onOpenRunLog={(runId) => void handleOpenRunLog(runId)}
        />
      </div>
      {(activeTask.status === "in_review" || activeTask.status === "in_progress") && (
        <footer className="flex shrink-0 items-center gap-2 border-t border-border-subtle px-4 py-3">
          {activeTask.status === "in_review" && (
            <button
              type="button"
              onClick={() => void handleAcceptTask(activeTask.id)}
              className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-mint px-3 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90"
            >
              <CheckCircle2 className="size-3.5" strokeWidth={1.75} />
              Accept
            </button>
          )}
          {activeTask.status === "in_progress" && (
            <button
              type="button"
              disabled={cancelling}
              onClick={() => void handleCancelRun(activeTask.id)}
              className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-danger-bg px-3 py-2 text-xs font-semibold text-danger hover:opacity-90 disabled:opacity-50"
            >
              <OctagonX className="size-3.5" strokeWidth={1.75} />
              {cancelling ? "Stopping…" : "Stop run"}
            </button>
          )}
        </footer>
      )}
    </SlideOverDrawer>
  );
}
