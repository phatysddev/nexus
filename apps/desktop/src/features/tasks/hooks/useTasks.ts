import { useCallback, useEffect, useState } from "react";
import type {
  SprintRecord,
  TaskLogEvent,
  TaskPriority,
  TaskRecord,
  TaskRunRecord,
  TaskStatus,
} from "../../../types";
import {
  acceptTask,
  cancelTaskRun,
  createTask,
  getTaskLogs,
  isTauriRuntime,
  listSprints,
  listTasks,
  listWorktrees,
  moveTaskStatus,
  openRunLog,
  planAndDispatchGoal,
  revealArtifact,
  saveSprint,
  subscribe,
  updateTask,
} from "../api";
import {
  defaultGoalSuggestion,
  type TasksViewMode,
  type TasksViewProps,
} from "../tasks";
import { useTasksFilters } from "./useTasksFilters";

export function useTasks({
  projects,
  onOpenApprovals,
  onRefreshApprovals,
}: TasksViewProps) {
  const inTauri = isTauriRuntime();
  const [tasks, setTasks] = useState<TaskRecord[]>([]);
  const [sprints, setSprints] = useState<SprintRecord[]>([]);
  const [branches, setBranches] = useState<Record<string, string>>({});
  const filters = useTasksFilters(tasks, sprints);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [runs, setRuns] = useState<TaskRunRecord[]>([]);
  const [liveLogs, setLiveLogs] = useState<TaskLogEvent[]>([]);
  const [viewMode, setViewMode] = useState<TasksViewMode>("board");
  const [loading, setLoading] = useState(inTauri);
  const [modalOpen, setModalOpen] = useState(false);
  const [dispatching, setDispatching] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [goalPrompt, setGoalPrompt] = useState(() =>
    defaultGoalSuggestion(projects[0]),
  );
  const [projectId, setProjectId] = useState(projects[0]?.id ?? "");
  const [priority, setPriority] = useState<TaskPriority>("high");
  const [synthetic, setSynthetic] = useState(false);

  useEffect(() => {
    if (!inTauri) return;
    let live = true;
    void listWorktrees()
      .then((rows) => {
        if (live) {
          setBranches(
            Object.fromEntries(
              rows
                .filter((row) =>
                  ["active", "awaiting_approval"].includes(row.status),
                )
                .map((row) => [
                  row.runId.replace(/-run-1$/, ""),
                  row.branchName,
                ]),
            ),
          );
        }
      })
      .catch((e) => {
        if (live) setError(String(e));
      });
    return () => {
      live = false;
    };
  }, [tasks, inTauri]);

  const refreshTasks = useCallback(async () => {
    if (!inTauri) {
      setLoading(false);
      return;
    }
    try {
      const [taskList, sprintList] = await Promise.all([
        listTasks(),
        listSprints(
          filters.activeProjectFilter === "all"
            ? null
            : filters.activeProjectFilter,
        ),
      ]);
      setTasks(taskList);
      setSprints(sprintList);
      setSelectedId((prev) => prev ?? taskList[0]?.id ?? null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri, filters.activeProjectFilter]);

  const loadRuns = useCallback(
    async (taskId: string) => {
      if (!inTauri) return;
      try {
        setRuns(await getTaskLogs(taskId));
      } catch {
        // Ignore transient fetch errors.
      }
    },
    [inTauri],
  );

  useEffect(() => {
    void refreshTasks();
  }, [refreshTasks]);

  useEffect(() => {
    if (!inTauri) return;
    const offTask = subscribe("task:updated", (updated) => {
      setTasks((prev) =>
        prev.some((t) => t.id === updated.id)
          ? prev.map((t) => (t.id === updated.id ? updated : t))
          : [updated, ...prev],
      );
    });
    const offLog = subscribe("task:log", (ev) => {
      setLiveLogs((prev) => [...prev.slice(-199), ev]);
    });
    return () => {
      offTask();
      offLog();
    };
  }, [inTauri]);

  const activeTask =
    filters.filteredTasks.find((t) => t.id === selectedId) ??
    filters.filteredTasks[0] ??
    null;

  useEffect(() => {
    if (!activeTask?.id) {
      setRuns([]);
      return;
    }
    void loadRuns(activeTask.id);
  }, [activeTask?.id, activeTask?.updatedAt, loadRuns]);

  async function runAction(fn: () => Promise<void>) {
    if (!inTauri) return;
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleDispatchGoal() {
    if (!inTauri || !goalPrompt.trim()) return;
    setDispatching(true);
    setLiveLogs([]);
    setModalOpen(false);
    await runAction(async () => {
      const result = await planAndDispatchGoal({
        goalPrompt: goalPrompt.trim(),
        projectId: projectId.trim() || null,
        priority,
        synthetic,
      });
      setSelectedId(result.task.id);
      setRuns(result.runs);
      await refreshTasks();
      await onRefreshApprovals();
    });
    setDispatching(false);
  }

  async function handleCreateTodo() {
    if (!inTauri || !goalPrompt.trim()) return;
    setDispatching(true);
    await runAction(async () => {
      const created = await createTask({
        title: goalPrompt.trim().slice(0, 72),
        goalPrompt: goalPrompt.trim(),
        projectId: projectId.trim() || null,
        priority,
        sprintId: filters.activeSprint?.id ?? null,
      });
      setSelectedId(created.id);
      setModalOpen(false);
      await refreshTasks();
    });
    setDispatching(false);
  }

  const handleMoveStatus = (id: string, status: TaskStatus) =>
    runAction(async () => {
      await moveTaskStatus(id, status);
      await refreshTasks();
    });
  const handleAcceptTask = (id: string) =>
    runAction(async () => {
      await acceptTask(id);
      await refreshTasks();
    });
  const handleAssignSprint = (id: string, sprintId: string | null) =>
    runAction(async () => {
      await updateTask(id, { sprintId });
      await refreshTasks();
    });
  const handleCreateSprint = (pid: string, name: string, goal: string) =>
    runAction(async () => {
      await saveSprint({ projectId: pid, name, goal, status: "active" });
      await refreshTasks();
    });
  const handleCancelRun = async (taskId: string) => {
    setCancelling(true);
    await runAction(async () => {
      await cancelTaskRun(taskId);
      await refreshTasks();
      await loadRuns(taskId);
    });
    setCancelling(false);
  };
  const handleRevealArtifact = (path: string) =>
    runAction(() => revealArtifact(path));
  const handleOpenRunLog = (runId: string) =>
    runAction(async () => {
      await openRunLog(runId);
    });

  const activeLiveLogs = activeTask
    ? liveLogs.filter((l) => l.taskId === activeTask.id)
    : [];

  return {
    ...filters,
    branches, projects, tasks, sprints,
    activeTask, runs, activeLiveLogs,
    viewMode, setViewMode, loading, modalOpen, setModalOpen,
    dispatching, cancelling, error, setSelectedId,
    goalPrompt, setGoalPrompt, projectId, setProjectId,
    priority, setPriority, synthetic, setSynthetic,
    refreshTasks, handleDispatchGoal, handleCreateTodo,
    handleMoveStatus, handleAcceptTask, handleAssignSprint, handleCreateSprint,
    handleCancelRun, handleRevealArtifact, handleOpenRunLog, onOpenApprovals,
  };
}

export type TasksModel = ReturnType<typeof useTasks>;
