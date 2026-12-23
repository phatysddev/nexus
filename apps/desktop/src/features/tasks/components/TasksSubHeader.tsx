import { Plus, Search, X } from "lucide-react";
import type { KeyboardEvent } from "react";
import { Keycap, Select } from "../../../components/ui";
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
    searchInputRef,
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

  function navigateTabs(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    const last = VIEW_MODES.length - 1;
    const next = {
      ArrowRight: (index + 1) % VIEW_MODES.length,
      ArrowLeft: (index + last) % VIEW_MODES.length,
      Home: 0,
      End: last,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    setViewMode(VIEW_MODES[next].id);
    document.getElementById(tabId(VIEW_MODES[next].id))?.focus();
  }

  return (
    <div className="shrink-0 bg-canvas">
      <div className="border-b border-border-subtle">
        <div className={`${widthClass} flex flex-wrap items-center justify-between gap-3 py-2.5`}>
          {/* Left: Borderless underline tabs */}
          <div
            role="tablist"
            aria-label="Tasks view mode"
            className="flex min-h-8 shrink-0 items-stretch gap-4 sm:gap-6"
          >
            {VIEW_MODES.map((tab, index) => {
              const active = viewMode === tab.id;
              const count =
                tab.id === "backlog" && backlogCount > 0
                  ? backlogCount
                  : tab.id === "sprint" && activeSprint
                    ? sprintProgress.total
                    : null;
              return (
                <button
                  key={tab.id}
                  id={tabId(tab.id)}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  tabIndex={active ? 0 : -1}
                  onKeyDown={(e) => navigateTabs(e, index)}
                  onClick={() => setViewMode(tab.id)}
                  className={`relative inline-flex items-center gap-1.5 whitespace-nowrap rounded-sm text-[13px] font-medium transition-colors ${
                    active
                      ? "text-primary after:absolute after:inset-x-0 after:-bottom-[calc(0.625rem+1px)] after:h-0.5 after:bg-mint"
                      : "text-muted hover:text-primary"
                  }`}
                >
                  <span>{tab.label}</span>
                  {count !== null && (
                    <span className="font-mono text-[11px] tabular-nums text-muted">
                      {count}
                    </span>
                  )}
                </button>
              );
            })}
          </div>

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

            <div
              className="flex h-8 w-[180px] min-w-0 items-center gap-1.5 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 transition-[width] duration-150 focus-within:w-[228px] focus-within:border-mint/50"
              onKeyDown={(e) => {
                if (e.key !== "Escape") return;
                e.preventDefault();
                e.stopPropagation();
                setSearch("");
                searchInputRef.current?.blur();
              }}
            >
              <Search className="size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
              <input
                ref={searchInputRef}
                aria-label="Search tasks"
                aria-keyshortcuts="/"
                placeholder="Search tasks…"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                className="min-w-0 flex-1 bg-transparent text-xs text-primary outline-none placeholder:text-muted"
              />
              {search ? (
                <button
                  type="button"
                  aria-label="Clear search"
                  onClick={() => {
                    setSearch("");
                    searchInputRef.current?.focus();
                  }}
                  className="grid size-5 shrink-0 place-items-center rounded-md text-muted hover:text-primary"
                >
                  <X className="size-3.5" strokeWidth={1.75} />
                </button>
              ) : (
                <Keycap className="shrink-0">/</Keycap>
              )}
            </div>

            <button
              type="button"
              disabled={dispatching}
              title="New task (N)"
              onClick={() => openCreateModal()}
              className="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-mint px-3 text-[13px] font-medium text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Plus className="size-3.5" strokeWidth={2} />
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
