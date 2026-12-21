import { Columns3, Layers, List, Milestone, Plus } from "lucide-react";
import { Button, SegmentedControl, Select } from "../../../components/ui";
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
          <Select
            ariaLabel="Project selector"
            size="sm"
            className="w-44"
            value={activeProjectFilter}
            onChange={setActiveProjectFilter}
            options={[
              { value: "all", label: "All Projects" },
              ...projects.map((p) => ({ value: p.id, label: p.name })),
            ]}
          />
        </div>

        <Button variant="primary" disabled={dispatching} onClick={() => setModalOpen(true)}>
          <Plus className="h-4 w-4" strokeWidth={1.75} />
          <span>{dispatching ? "Dispatching…" : "New task"}</span>
        </Button>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <SegmentedControl<TasksViewMode>
          ariaLabel="Task view mode"
          value={viewMode}
          onChange={setViewMode}
          options={VIEW_TABS.map(({ id, label, icon: Icon }) => ({
            value: id,
            label,
            icon: <Icon className="h-3.5 w-3.5" strokeWidth={1.75} />,
          }))}
        />

        <div className="flex flex-wrap items-center gap-2">
          <Select
            ariaLabel="Filter by assignee"
            size="sm"
            className="w-36"
            value={assigneeFilter}
            onChange={setAssigneeFilter}
            options={[
              { value: "all", label: "Assignee: All" },
              { value: "owner", label: "Owner" },
              ...assigneeOptions.map((ag) => ({ value: ag, label: `@${ag}`, mono: true })),
            ]}
          />

          <Select
            ariaLabel="Filter by priority"
            size="sm"
            className="w-32"
            value={priorityFilter}
            onChange={setPriorityFilter}
            options={[
              { value: "all", label: "Priority: All" },
              { value: "high", label: "High", dot: "danger" },
              { value: "medium", label: "Medium", dot: "amber" },
              { value: "normal", label: "Normal", dot: "muted" },
            ]}
          />

          <Select
            ariaLabel="Filter by due date"
            size="sm"
            className="w-36"
            value={dueFilter}
            onChange={setDueFilter}
            options={[
              { value: "all", label: "Due date: All" },
              { value: "scheduled", label: "Has due date" },
              { value: "unscheduled", label: "No due date" },
            ]}
          />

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
