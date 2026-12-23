import { ChevronDown, ChevronRight, Plus } from "lucide-react";
import { useState, type DragEvent } from "react";
import { StatusPill } from "../../../components/ui";
import type { TaskStatus } from "../../../types";
import { type TasksModel } from "../hooks/useTasks";
import { BOARD_COLUMNS, STATUS_LABEL, statusTone } from "../tasks";
import { TaskCard } from "./TaskCard";

export function TaskBoard({ model }: { model: TasksModel }) {
  const {
    filteredTasks,
    selectedId,
    setSelectedId,
    projects,
    activeProjectFilter,
    handleMoveStatus,
    handleQuickAdd,
    handleAcceptTask,
    onOpenApprovals,
  } = model;

  const [dragTaskId, setDragTaskId] = useState<string | null>(null);
  const [dropCol, setDropCol] = useState<TaskStatus | null>(null);
  const [quickCol, setQuickCol] = useState<TaskStatus | null>(null);
  const [quickTitle, setQuickTitle] = useState("");
  const [extraOpen, setExtraOpen] = useState(false);

  const projectNames = new Map(projects.map((p) => [p.id, p.name]));
  const extraTasks = filteredTasks.filter(
    (t) => t.status === "failed" || t.status === "cancelled",
  );

  function startQuickAdd(colId: TaskStatus) {
    setQuickCol(colId);
    setQuickTitle("");
  }

  async function submitQuickAdd(colId: TaskStatus) {
    const trimmed = quickTitle.trim();
    if (!trimmed) {
      setQuickCol(null);
      return;
    }
    setQuickTitle("");
    setQuickCol(null);
    await handleQuickAdd(trimmed, colId);
  }

  function handleDragStart(e: DragEvent<HTMLDivElement>, taskId: string) {
    setDragTaskId(taskId);
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("text/plain", taskId);
  }

  function handleDragOver(e: DragEvent<HTMLElement>, colId: TaskStatus) {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    if (dropCol !== colId) setDropCol(colId);
  }

  function handleDrop(e: DragEvent<HTMLElement>, colId: TaskStatus) {
    e.preventDefault();
    const id = e.dataTransfer.getData("text/plain") || dragTaskId;
    setDropCol(null);
    setDragTaskId(null);
    if (!id) return;
    const task = filteredTasks.find((t) => t.id === id);
    const currentCol = task?.status === "awaiting_approval" ? "blocked" : task?.status;
    if (currentCol === colId) return;
    void handleMoveStatus(id, colId);
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-auto">
      <div className="flex min-h-0 flex-1 gap-4 px-6 py-5 sm:px-8">
        {BOARD_COLUMNS.map((col) => {
          const items = filteredTasks.filter((t) =>
            col.id === "blocked"
              ? t.status === "blocked" || t.status === "awaiting_approval"
              : t.status === col.id,
          );
          const isOver = dropCol === col.id;
          const isAdding = quickCol === col.id;

          return (
            <section
              key={col.id}
              aria-label={col.label}
              onDragOver={(e) => handleDragOver(e, col.id)}
              onDragLeave={(e) => {
                if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                  setDropCol((prev) => (prev === col.id ? null : prev));
                }
              }}
              onDrop={(e) => handleDrop(e, col.id)}
              className={`group/col flex min-w-[240px] flex-1 flex-col rounded-xl p-1.5 transition-colors ${
                isOver ? "bg-mint-bg/40 ring-1 ring-mint/40" : ""
              }`}
            >
              {/* Borderless column header */}
              <div className="mb-2.5 flex items-center justify-between gap-2 px-1.5">
                <div className="flex min-w-0 items-center gap-2">
                  <span aria-hidden className={`size-2 shrink-0 rounded-full ${col.dotClass}`} />
                  <h2 className="truncate text-[13px] font-medium text-primary">
                    {col.label}
                  </h2>
                  <span className="font-mono text-[11px] tabular-nums text-muted">
                    {items.length}
                  </span>
                </div>
                <button
                  type="button"
                  aria-label={`Add task to ${col.label}`}
                  onClick={() => startQuickAdd(col.id)}
                  className="flex h-6 w-6 items-center justify-center rounded-md text-muted opacity-0 transition-opacity hover:bg-surface-elevated hover:text-primary focus-visible:opacity-100 group-hover/col:opacity-100"
                >
                  <Plus className="size-3.5" strokeWidth={1.75} />
                </button>
              </div>

              {/* Cards */}
              <div className="flex flex-1 flex-col gap-2">
                {items.map((task) => (
                  <TaskCard
                    key={task.id}
                    task={task}
                    selected={selectedId === task.id}
                    projectName={
                      activeProjectFilter === "all" && task.projectId
                        ? projectNames.get(task.projectId) ?? null
                        : null
                    }
                    onSelect={setSelectedId}
                    onOpenApprovals={onOpenApprovals}
                    onAccept={(id) => void handleAcceptTask(id)}
                    onDragStart={handleDragStart}
                  />
                ))}

                {/* Inline Quick-Add */}
                {isAdding ? (
                  <div className="rounded-xl border border-mint/50 bg-surface p-2.5 highlight-top">
                    <input
                      autoFocus
                      type="text"
                      value={quickTitle}
                      placeholder={`Task in ${col.label}…`}
                      onChange={(e) => setQuickTitle(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          void submitQuickAdd(col.id);
                        } else if (e.key === "Escape") {
                          e.preventDefault();
                          e.stopPropagation();
                          setQuickCol(null);
                          setQuickTitle("");
                        }
                      }}
                      onBlur={() => void submitQuickAdd(col.id)}
                      className="w-full bg-transparent text-[13px] text-primary outline-none placeholder:text-muted"
                    />
                    <p className="mt-1.5 font-mono text-[10px] text-muted">
                      Enter to add · Esc to cancel
                    </p>
                  </div>
                ) : (
                  <button
                    type="button"
                    onClick={() => startQuickAdd(col.id)}
                    className="flex h-8 items-center gap-1.5 rounded-lg px-2 text-xs text-muted transition-colors hover:bg-surface-elevated hover:text-primary"
                  >
                    <Plus className="size-3.5" strokeWidth={1.75} />
                    <span>Add task</span>
                  </button>
                )}
              </div>
            </section>
          );
        })}
      </div>

      {/* Collapsible Failed & Cancelled footer section */}
      {extraTasks.length > 0 && (
        <div className="border-t border-border-subtle px-6 py-3 sm:px-8">
          <button
            type="button"
            onClick={() => setExtraOpen((prev) => !prev)}
            className="flex items-center gap-1.5 text-xs font-medium text-muted hover:text-primary"
          >
            {extraOpen ? (
              <ChevronDown className="size-3.5" strokeWidth={1.75} />
            ) : (
              <ChevronRight className="size-3.5" strokeWidth={1.75} />
            )}
            <span>Failed &amp; Cancelled</span>
            <span className="font-mono text-[11px] tabular-nums">{extraTasks.length}</span>
          </button>
          {extraOpen && (
            <div className="mt-2 divide-y divide-[var(--border-subtle)] border-t border-border-subtle">
              {extraTasks.map((task) => (
                <button
                  key={task.id}
                  type="button"
                  onClick={() => setSelectedId(task.id)}
                  className="flex w-full items-center justify-between gap-3 py-2 text-left text-xs hover:bg-surface-elevated/50"
                >
                  <span className="truncate font-medium text-primary">{task.title}</span>
                  <StatusPill tone={statusTone(task.status)} label={STATUS_LABEL[task.status]} />
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
