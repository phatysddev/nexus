import { CheckSquare, Plus, Sparkles } from "lucide-react";

export function TasksEmptyState({
  hasFilters,
  onClearFilters,
  onNewTask,
  onDispatchGoal,
}: {
  hasFilters: boolean;
  onClearFilters: () => void;
  onNewTask: () => void;
  onDispatchGoal: () => void;
}) {
  return (
    <div className="mx-auto flex max-w-md flex-col items-center justify-center px-6 py-20 text-center">
      <div className="mb-4 flex h-11 w-11 items-center justify-center rounded-xl border border-border-subtle bg-surface text-muted highlight-top">
        <CheckSquare className="size-5" strokeWidth={1.75} />
      </div>
      <h2 className="text-base font-semibold tracking-tight text-primary">
        {hasFilters ? "No matching tasks" : "No tasks yet"}
      </h2>
      <p className="mt-1.5 text-[13px] leading-relaxed text-secondary">
        {hasFilters
          ? "Adjust your search or active filters to see tasks."
          : "Create a task or dispatch a goal to coordinate agents across your workspace."}
      </p>
      <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5">
        {hasFilters ? (
          <button
            type="button"
            onClick={onClearFilters}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3.5 text-[13px] font-medium text-primary transition-colors hover:bg-surface-elevated"
          >
            Reset filters
          </button>
        ) : (
          <>
            <button
              type="button"
              onClick={onNewTask}
              className="inline-flex h-8 items-center gap-1.5 rounded-lg bg-mint px-3.5 text-[13px] font-medium text-mint-text transition-opacity hover:opacity-90"
            >
              <Plus className="size-3.5" strokeWidth={2} />
              <span>New task</span>
            </button>
            <button
              type="button"
              onClick={onDispatchGoal}
              className="inline-flex h-8 items-center gap-1.5 rounded-lg px-3 text-[13px] font-medium text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
            >
              <Sparkles className="size-3.5 text-mint" strokeWidth={1.75} />
              <span>Dispatch goal with agent</span>
            </button>
          </>
        )}
      </div>
    </div>
  );
}
