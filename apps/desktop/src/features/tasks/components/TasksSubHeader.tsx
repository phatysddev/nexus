import { Plus, X } from "lucide-react";
import { SearchInput, Select, UnderlineTabs } from "../../../components/ui";
import { type TasksModel } from "../hooks/useTasks";
import { VIEW_MODES, type TasksViewMode } from "../tasks";

function tabId(mode: TasksViewMode) {
  return `tasks-tab-${mode}`;
}

export function TasksSubHeader({ model }: { model: TasksModel }) {
  const {
    viewMode,
    setViewMode,
    projects,
    activeProjectFilter,
    setActiveProjectFilter,
    search,
    setSearch,
    filteredTasks,
    openCreateModal,
    dispatching,
    activeSprint,
    sprintProgress,
    hasActiveFilters,
    assigneeFilter,
    setAssigneeFilter,
    priorityFilter,
    setPriorityFilter,
    dueFilter,
    setDueFilter,
    showCompleted,
    setShowCompleted,
    resetFilters,
  } = model;

  const isBoard = viewMode === "board";
  const widthClass = isBoard ? "w-full px-6 sm:px-8" : "mx-auto w-full max-w-[1040px] px-6 sm:px-8";
  const sprintPct =
    sprintProgress.total > 0
      ? Math.round((sprintProgress.done / sprintProgress.total) * 100)
      : 0;
  const backlogCount = filteredTasks.filter((t) => !t.sprintId).length;

  return (
    <div className="shrink-0 bg-canvas">
      <div className="border-b border-border-subtle">
        <div className={`${widthClass} flex flex-wrap items-center justify-between gap-3 py-2.5`}>
          {/* Left: Borderless underline tabs */}
          <UnderlineTabs
            label="Tasks view mode"
            tabs={VIEW_MODES.map((tab) => ({
              ...tab,
              count: tab.id === "backlog" && backlogCount > 0
                ? backlogCount
                : tab.id === "sprint" && activeSprint ? sprintProgress.total : null,
            }))}
            value={viewMode}
            onChange={setViewMode}
            tabId={tabId}
          />

          {/* Right: Project selector + / search pill + Mint + New task */}
          <div className="flex min-w-0 items-center gap-2">
            <div className="w-[144px] shrink-0">
              <Select
                ariaLabel="Project selector"
                size="sm"
                value={activeProjectFilter}
                onChange={setActiveProjectFilter}
                options={[
                  { value: "all", label: "All projects" },
                  ...projects.map((p) => ({ value: p.id, label: p.name })),
                ]}
              />
            </div>

            <SearchInput label="Search tasks" value={search} onChange={setSearch}
              widthClassName="w-[180px] focus-within:w-[228px]" blurOnEscape />

            <button
              type="button"
              disabled={dispatching}
              title="New task (N)"
              onClick={() => openCreateModal()}
              className="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-mint px-3 text-[13px] font-medium text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Plus className="size-3.5" strokeWidth={1.75} />
              <span className="whitespace-nowrap">
                {dispatching ? "Creating…" : "New task"}
              </span>
            </button>
          </div>
        </div>
      </div>

      {/* Conditional quiet context strip (only when sprint active OR filters active) */}
      {(activeSprint || hasActiveFilters) && (
        <div className="border-b border-border-subtle bg-surface-recessed/50">
          <div className={`${widthClass} flex flex-wrap items-center justify-between gap-2 py-1.5 text-[11px]`}>
            <div className="flex flex-wrap items-center gap-2">
              {activeSprint && (
                <div className="flex items-center gap-2 text-secondary">
                  <span className="font-medium text-primary">{activeSprint.name}</span>
                  <span className="font-mono tabular-nums text-muted">
                    {sprintProgress.done}/{sprintProgress.total} done
                  </span>
                  <div className="h-[3px] w-20 overflow-hidden rounded-full bg-border-subtle">
                    <div
                      className="h-full rounded-full bg-mint transition-[width] duration-200"
                      style={{ width: `${sprintPct}%` }}
                    />
                  </div>
                </div>
              )}
            </div>

            {hasActiveFilters && (
              <div className="flex flex-wrap items-center gap-1.5">
                {assigneeFilter !== "all" && (
                  <FilterChip
                    label={`Assignee: ${assigneeFilter === "owner" ? "Owner" : `@${assigneeFilter}`}`}
                    onClear={() => setAssigneeFilter("all")}
                  />
                )}
                {priorityFilter !== "all" && (
                  <FilterChip
                    label={`Priority: ${priorityFilter}`}
                    onClear={() => setPriorityFilter("all")}
                  />
                )}
                {dueFilter !== "all" && (
                  <FilterChip
                    label={`Due: ${dueFilter === "scheduled" ? "Scheduled" : "Unscheduled"}`}
                    onClear={() => setDueFilter("all")}
                  />
                )}
                {!showCompleted && (
                  <FilterChip
                    label="Completed hidden"
                    onClear={() => setShowCompleted(true)}
                  />
                )}
                <button
                  type="button"
                  onClick={resetFilters}
                  className="px-1 text-[11px] font-medium text-muted hover:text-primary"
                >
                  Clear
                </button>
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

function FilterChip({ label, onClear }: { label: string; onClear: () => void }) {
  return (
    <button
      type="button"
      onClick={onClear}
      className="inline-flex items-center gap-1 rounded-full border border-border-subtle bg-surface px-2 py-0.5 text-[11px] text-secondary transition-colors hover:border-border-strong hover:text-primary"
    >
      <span>{label}</span>
      <X className="size-3 text-muted" strokeWidth={1.75} />
    </button>
  );
}
