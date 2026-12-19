import { Columns3, Layers, List, Milestone, Plus } from "lucide-react";
import { Button } from "../../../components/ui";
import { type TasksModel } from "../hooks/useTasks";
import type { TasksViewMode } from "../tasks";

const VIEW_TABS: Array<{ id: TasksViewMode; label: string; icon: typeof Columns3 }> = [
  { id: "board", label: "Board", icon: Columns3 },
  { id: "list", label: "List", icon: List },
  { id: "backlog", label: "Backlog", icon: Layers },
  { id: "sprint", label: "Sprint", icon: Milestone },
];

export function TasksHeader({ model }: { model: TasksModel }) {
  const {
    projects,
    activeProjectFilter,
    setActiveProjectFilter,
    viewMode,
    setViewMode,
    assigneeFilter,
    setAssigneeFilter,
    priorityFilter,
    setPriorityFilter,
    dueFilter,
    setDueFilter,
    assigneeOptions,
    activeSprint,
    sprintProgress,
    dispatching,
    setModalOpen,
  } = model;

  const pct =
    sprintProgress.total > 0
      ? Math.round((sprintProgress.done / sprintProgress.total) * 100)
      : 0;

  return (
    <div className="border-b border-border-subtle px-6 py-4 space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-2xl font-semibold tracking-tight text-primary">Tasks</h1>
          <select
            aria-label="Project selector"
            value={activeProjectFilter}
            onChange={(e) => setActiveProjectFilter(e.target.value)}
            className="rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs font-medium text-primary focus:border-border-strong focus:outline-none"
          >
            <option value="all">All Projects</option>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </div>

        <Button variant="primary" disabled={dispatching} onClick={() => setModalOpen(true)}>
          <Plus className="h-4 w-4" strokeWidth={1.75} />
          <span>{dispatching ? "Dispatching…" : "New task"}</span>
        </Button>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex rounded-lg border border-border-subtle bg-surface p-0.5">
          {VIEW_TABS.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => setViewMode(id)}
              className={`inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-xs transition-colors ${
                viewMode === id
                  ? "bg-surface-elevated text-primary"
                  : "text-muted hover:text-primary"
              }`}
            >
              <Icon className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{label}</span>
            </button>
          ))}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <select
            aria-label="Filter by assignee"
            value={assigneeFilter}
            onChange={(e) => setAssigneeFilter(e.target.value)}
            className="rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] text-secondary focus:border-border-strong focus:outline-none"
          >
            <option value="all">Assignee: All</option>
            <option value="owner">Owner</option>
            {assigneeOptions.map((ag) => (
              <option key={ag} value={ag}>
                @{ag}
              </option>
            ))}
          </select>

          <select
            aria-label="Filter by priority"
            value={priorityFilter}
            onChange={(e) => setPriorityFilter(e.target.value)}
            className="rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] text-secondary focus:border-border-strong focus:outline-none"
          >
            <option value="all">Priority: All</option>
            <option value="high">High</option>
            <option value="medium">Medium</option>
            <option value="normal">Normal</option>
          </select>

          <select
            aria-label="Filter by due date"
            value={dueFilter}
            onChange={(e) => setDueFilter(e.target.value)}
            className="rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] text-secondary focus:border-border-strong focus:outline-none"
          >
            <option value="all">Due date: All</option>
            <option value="scheduled">Has due date</option>
            <option value="unscheduled">No due date</option>
          </select>

          <div className="flex items-center gap-2 rounded-lg border border-border-subtle bg-surface px-3 py-1">
            <span className="text-[11px] font-medium text-primary">
              {activeSprint ? activeSprint.name : "No active sprint"}
            </span>
            <span className="font-mono text-[11px] text-secondary">
              {sprintProgress.done}/{sprintProgress.total} done
            </span>
            <div className="h-1.5 w-20 overflow-hidden rounded-full bg-canvas">
              <div
                className="h-full rounded-full bg-mint transition-all"
                style={{ width: `${pct}%` }}
              />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
