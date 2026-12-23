import { SkeletonRows } from "../../components/ui";
import { BacklogSprintView } from "./components/BacklogSprintView";
import { TaskBoard } from "./components/TaskBoard";
import { TaskCreateModal } from "./components/TaskCreateModal";
import { TaskInspector } from "./components/TaskInspector";
import { TaskListView } from "./components/TaskListView";
import { TasksEmptyState } from "./components/TasksEmptyState";
import { TasksNavHeader } from "./components/TasksNavHeader";
import { TasksSubHeader } from "./components/TasksSubHeader";
import { useTasks } from "./hooks/useTasks";
import type { TasksViewProps } from "./tasks";

export function TasksView(props: TasksViewProps) {
  const model = useTasks(props);
  const { viewMode, loading, filteredTasks, hasActiveFilters, search, resetFilters, setSearch, openCreateModal } = model;

  const isBoardOrList = viewMode === "board" || viewMode === "list";
  const showEmpty = !loading && isBoardOrList && filteredTasks.length === 0;

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-canvas">
      <TasksNavHeader model={model} />
      <TasksSubHeader model={model} />

      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {loading && filteredTasks.length === 0 ? (
          <div className="mx-auto w-full max-w-[1040px] px-6 py-6 sm:px-8">
            <SkeletonRows rows={4} />
          </div>
        ) : viewMode === "backlog" || viewMode === "sprint" ? (
          <BacklogSprintView model={model} />
        ) : showEmpty ? (
          <div className="min-h-0 flex-1 overflow-y-auto">
            <TasksEmptyState
              hasFilters={hasActiveFilters || Boolean(search.trim())}
              onClearFilters={() => {
                resetFilters();
                setSearch("");
              }}
              onNewTask={() => openCreateModal()}
              onDispatchGoal={() => openCreateModal({ runWithAgent: true })}
            />
          </div>
        ) : viewMode === "board" ? (
          <TaskBoard model={model} />
        ) : (
          <TaskListView model={model} />
        )}
      </div>

      <TaskInspector model={model} />
      <TaskCreateModal model={model} />
    </div>
  );
}
