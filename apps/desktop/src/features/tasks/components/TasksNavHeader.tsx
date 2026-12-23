import { Menu, Milestone, PanelLeft, RefreshCw, RotateCcw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { NotificationBell } from "../../../components/notifications/NotificationBell";
import { Select, StatusPill, Switch } from "../../../components/ui";
import { type TasksModel } from "../hooks/useTasks";

const actionRow =
  "flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50";

export function TasksNavHeader({ model }: { model: TasksModel }) {
  const [open, setOpen] = useState(false);
  const container = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      if (!(event.target instanceof Element) || event.target.closest("[data-nexus-portal]")) return;
      if (!container.current?.contains(event.target)) setOpen(false);
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      trigger.current?.focus();
    }
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  function run(callback: () => void) {
    setOpen(false);
    trigger.current?.focus();
    callback();
  }

  return (
    <header className="relative z-20 flex h-[48px] shrink-0 items-center justify-between bg-canvas px-4">
      <button
        type="button"
        aria-label="Toggle sidebar"
        aria-controls="app-sidebar"
        aria-expanded={model.sidebarOpen}
        onClick={model.onToggleSidebar}
        className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
      >
        <PanelLeft className="h-4 w-4" strokeWidth={1.75} />
      </button>

      <div className="flex items-center gap-1">
        <NotificationBell />
        <div ref={container} className="relative shrink-0">
          <button
            ref={trigger}
            type="button"
            aria-label={
              model.hasActiveFilters
                ? `Tasks options (${model.activeFilterCount} active filters)`
                : "Tasks options"
            }
            aria-haspopup="dialog"
            aria-controls="tasks-options"
            aria-expanded={open}
            onClick={() => setOpen((prev) => !prev)}
            className={`relative flex h-8 w-8 items-center justify-center rounded-lg transition-colors ${
              open
                ? "bg-surface-elevated text-primary"
                : "text-secondary hover:bg-surface-elevated hover:text-primary"
            }`}
          >
            <Menu className="size-4" strokeWidth={1.75} />
            {model.hasActiveFilters && (
              <span
                aria-hidden="true"
                className="absolute right-1.5 top-1.5 size-1.5 rounded-full bg-mint"
              />
            )}
          </button>

          {open && (
            <div
              id="tasks-options"
              role="dialog"
              aria-label="Tasks options"
              className="popover-surface absolute right-0 top-full mt-2 max-h-[calc(100vh-64px)] w-[296px] max-w-[calc(100vw-32px)] overflow-y-auto rounded-2xl border border-border-subtle"
            >
              {/* Filters */}
              <div className="space-y-3 border-b border-border-subtle p-3.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                    Filters
                  </span>
                  {model.hasActiveFilters && (
                    <button
                      type="button"
                      onClick={model.resetFilters}
                      className="inline-flex items-center gap-1 rounded-sm text-[11px] font-medium text-mint hover:opacity-80"
                    >
                      <RotateCcw className="size-3" strokeWidth={1.75} />
                      Reset filters
                    </button>
                  )}
                </div>

                <div className="space-y-1">
                  <label htmlFor="tasks-assignee-filter" className="block text-[11px] font-medium text-secondary">
                    Assignee
                  </label>
                  <Select
                    id="tasks-assignee-filter"
                    ariaLabel="Filter by assignee"
                    size="sm"
                    value={model.assigneeFilter}
                    onChange={model.setAssigneeFilter}
                    options={[
                      { value: "all", label: "All assignees" },
                      { value: "owner", label: "Owner" },
                      ...model.assigneeOptions.map((ag) => ({
                        value: ag,
                        label: `@${ag}`,
                        mono: true,
                      })),
                    ]}
                  />
                </div>

                <div className="space-y-1">
                  <label htmlFor="tasks-priority-filter" className="block text-[11px] font-medium text-secondary">
                    Priority
                  </label>
                  <Select
                    id="tasks-priority-filter"
                    ariaLabel="Filter by priority"
                    size="sm"
                    value={model.priorityFilter}
                    onChange={model.setPriorityFilter}
                    options={[
                      { value: "all", label: "All priorities" },
                      { value: "high", label: "High", dot: "danger" },
                      { value: "medium", label: "Medium", dot: "amber" },
                      { value: "normal", label: "Normal", dot: "muted" },
                    ]}
                  />
                </div>

                <div className="space-y-1">
                  <label htmlFor="tasks-due-filter" className="block text-[11px] font-medium text-secondary">
                    Due date
                  </label>
                  <Select
                    id="tasks-due-filter"
                    ariaLabel="Filter by due date"
                    size="sm"
                    value={model.dueFilter}
                    onChange={model.setDueFilter}
                    options={[
                      { value: "all", label: "Any date" },
                      { value: "scheduled", label: "Has due date" },
                      { value: "unscheduled", label: "No due date" },
                    ]}
                  />
                </div>
              </div>

              {/* View & Actions */}
              <div className="space-y-1 p-2.5">
                <div className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-2">
                  <span className="text-xs font-medium text-primary">Show completed</span>
                  <Switch
                    checked={model.showCompleted}
                    label="Show completed tasks"
                    hideLabel
                    onChange={model.setShowCompleted}
                  />
                </div>
                <button
                  type="button"
                  className={actionRow}
                  onClick={() =>
                    run(() => {
                      model.setViewMode("sprint");
                      model.setSprintFormOpen(true);
                    })
                  }
                >
                  <Milestone className="size-4 text-secondary" strokeWidth={1.75} />
                  <span>Manage sprints</span>
                </button>
                <button
                  type="button"
                  className={actionRow}
                  onClick={() => run(() => void model.refreshTasks())}
                >
                  <RefreshCw className="size-4 text-secondary" strokeWidth={1.75} />
                  <span>Refresh tasks</span>
                </button>
              </div>

              {/* Recessed Footer */}
              <div className="space-y-2 border-t border-border-subtle bg-surface-recessed px-3.5 py-3">
                <div className="flex items-center justify-between gap-2 text-[11px]">
                  <span className="flex items-center gap-2 font-medium text-primary">
                    <span
                      aria-hidden="true"
                      className={`size-2 shrink-0 rounded-full ${
                        model.runtimeOnline ? "bg-mint" : "bg-danger"
                      }`}
                    />
                    Local Runtime · {model.runtimeOnline ? "Running" : "Offline"}
                  </span>
                  <StatusPill
                    tone={model.localOnlyActive ? "mint" : "neutral"}
                    label={model.localOnlyActive ? "Local-only" : "Cloud + Local"}
                  />
                </div>
                <button
                  type="button"
                  onClick={() => run(() => model.onOpenSettings("preferences"))}
                  className="rounded-sm text-[11px] font-medium text-secondary underline-offset-2 hover:text-primary hover:underline"
                >
                  Preferences
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </header>
  );
}
