import {
  CheckCircle2,
  ExternalLink,
  FileText,
  MessageSquare,
  MoreHorizontal,
  OctagonX,
  ShieldAlert,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Button, Select } from "../../../components/ui";
import type { TaskPriority, TaskStatus } from "../../../types";
import { type TasksModel } from "../hooks/useTasks";
import { BOARD_COLUMNS, shortenHomePath } from "../tasks";
import { TaskInspectorRuns } from "./TaskInspectorRuns";

export function TaskInspector({ model }: { model: TasksModel }) {
  const {
    activeTask,
    projects,
    sprints,
    runs,
    activeLiveLogs,
    cancelling,
    error,
    setSelectedId,
    handleMoveStatus,
    handleUpdateTask,
    handleAcceptTask,
    handleCancelRun,
    handleRevealArtifact,
    handleOpenRunLog,
    onOpenApprovals,
    onOpenChat,
  } = model;

  const [titleDraft, setTitleDraft] = useState("");
  const [descDraft, setDescDraft] = useState("");
  const [menuOpen, setMenuOpen] = useState(false);
  const [confirmCancel, setConfirmCancel] = useState(false);

  useEffect(() => {
    setTitleDraft(activeTask?.title ?? "");
    setDescDraft(activeTask?.goalPrompt ?? "");
    setMenuOpen(false);
    setConfirmCancel(false);
  }, [activeTask?.id, activeTask?.title, activeTask?.goalPrompt]);

  if (!activeTask) return null;

  const project = projects.find((p) => p.id === activeTask.projectId) ?? null;
  const sprint = sprints.find((s) => s.id === activeTask.sprintId) ?? null;
  const agent = activeTask.assigneeId ?? activeTask.assignedAgentId;

  function saveTitle() {
    const trimmed = titleDraft.trim();
    if (trimmed && trimmed !== activeTask?.title && activeTask) {
      void handleUpdateTask(activeTask.id, { title: trimmed });
    } else if (activeTask) {
      setTitleDraft(activeTask.title);
    }
  }

  function saveDesc() {
    const trimmed = descDraft.trim();
    if (trimmed && trimmed !== activeTask?.goalPrompt && activeTask) {
      void handleUpdateTask(activeTask.id, { goalPrompt: trimmed });
    }
  }

  return (
    <div
      className="fixed inset-0 z-30 flex justify-end bg-scrim"
      onClick={() => setSelectedId(null)}
    >
      <aside
        aria-label="Task inspector"
        onClick={(e) => e.stopPropagation()}
        className="flex h-full w-[420px] max-w-[92vw] flex-col border-l border-border-subtle bg-[var(--surface-glass)] shadow-[var(--shadow-popover)] backdrop-blur-xl"
      >
        {/* Sticky Header */}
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

          <div className="relative flex shrink-0 items-center gap-1">
            <button
              type="button"
              aria-label="Task actions"
              onClick={() => setMenuOpen((prev) => !prev)}
              className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary hover:bg-surface-elevated hover:text-primary"
            >
              <MoreHorizontal className="size-4" strokeWidth={1.75} />
            </button>
            <button
              type="button"
              aria-label="Close task inspector"
              onClick={() => setSelectedId(null)}
              className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary hover:bg-surface-elevated hover:text-primary"
            >
              <X className="size-4" strokeWidth={1.75} />
            </button>

            {menuOpen && (
              <div className="popover-surface absolute right-0 top-full z-10 mt-1 w-48 rounded-xl border border-border-subtle p-1 text-xs">
                <button
                  type="button"
                  onClick={() => {
                    setMenuOpen(false);
                    onOpenChat(activeTask.goalPrompt);
                  }}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-primary hover:bg-surface-elevated"
                >
                  <MessageSquare className="size-3.5 text-mint" strokeWidth={1.75} />
                  Continue in Chat
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setMenuOpen(false);
                    setConfirmCancel(true);
                  }}
                  className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-danger hover:bg-danger-bg"
                >
                  <Trash2 className="size-3.5" strokeWidth={1.75} />
                  Cancel task
                </button>
              </div>
            )}
          </div>
        </header>

        {/* Scrollable Body */}
        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4 text-xs">
          {error && (
            <div role="alert" className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-danger">
              {error}
            </div>
          )}

          {confirmCancel && (
            <div className="flex items-center justify-between gap-2 rounded-xl border border-danger/30 bg-danger-bg px-3 py-2">
              <span className="text-danger">Mark this task as cancelled?</span>
              <div className="flex items-center gap-1.5">
                <Button variant="secondary" onClick={() => setConfirmCancel(false)}>Keep</Button>
                <button
                  type="button"
                  onClick={() => {
                    setConfirmCancel(false);
                    void handleMoveStatus(activeTask.id, "cancelled");
                  }}
                  className="rounded-lg bg-danger px-2.5 py-1.5 text-[11px] font-medium text-primary hover:opacity-90"
                >
                  Confirm
                </button>
              </div>
            </div>
          )}

          {/* Inline-editable Title & Description */}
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
              onBlur={saveDesc}
              onKeyDown={(e) => {
                if ((e.metaKey || e.ctrlKey) && e.key === "Enter") e.currentTarget.blur();
              }}
              placeholder="Add description or goal context…"
              className="w-full resize-none rounded-md bg-transparent text-[13px] leading-relaxed text-secondary outline-none placeholder:text-muted focus:bg-surface-recessed focus:p-2"
            />
          </div>

          {/* Pending Approvals bar */}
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

          {/* 2-column hairline metadata */}
          <dl className="divide-y divide-[var(--border-subtle)] border-y border-border-subtle">
            <MetaRow label="Project" value={project?.name ?? "None"} />
            <MetaRow label="Assignee" value={agent ? `@${agent}` : "Owner"} mono={Boolean(agent)} />
            <MetaRow label="Due date" value={activeTask.dueDate ?? "—"} mono />
            <MetaRow label="Sprint" value={sprint?.name ?? "Backlog"} />
            {project?.rootPath && (
              <MetaRow label="Workspace" value={shortenHomePath(project.rootPath)} mono truncate />
            )}
          </dl>

          {/* Artifacts (conditional) */}
          {activeTask.outputArtifactPath && (
            <section className="space-y-2">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                Artifact
              </div>
              <button
                type="button"
                onClick={() => void handleRevealArtifact(activeTask.outputArtifactPath!)}
                className="flex w-full items-center justify-between gap-2 rounded-xl border border-border-subtle bg-surface px-3 py-2 text-left hover:bg-surface-elevated"
              >
                <span className="flex min-w-0 items-center gap-2">
                  <FileText className="size-4 shrink-0 text-mint" strokeWidth={1.75} />
                  <span className="truncate font-mono text-[11px] text-primary">
                    {shortenHomePath(activeTask.outputArtifactPath)}
                  </span>
                </span>
                <ExternalLink className="size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
              </button>
            </section>
          )}

          {/* Execution & live redacted logs (conditional) */}
          <TaskInspectorRuns
            runs={runs}
            liveLogs={activeLiveLogs}
            cancelling={cancelling}
            onOpenRunLog={(runId) => void handleOpenRunLog(runId)}
          />
        </div>

        {/* Conditional sticky footer actions */}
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
      </aside>
    </div>
  );
}

function MetaRow({ label, value, mono, truncate }: { label: string; value: string; mono?: boolean; truncate?: boolean }) {
  return (
    <div className="flex items-center justify-between gap-4 py-2">
      <dt className="shrink-0 text-muted">{label}</dt>
      <dd className={`min-w-0 text-right text-primary ${mono ? "font-mono text-[11px] tabular-nums" : ""} ${truncate ? "truncate" : ""}`} title={truncate ? value : undefined}>
        {value}
      </dd>
    </div>
  );
}
