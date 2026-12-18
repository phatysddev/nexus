import { useCallback, useEffect, useState } from "react";
import type {
  TaskLogEvent,
  TaskPriority,
  TaskRecord,
  TaskRunRecord,
} from "../../../types";
import {
  cancelTaskRun,
  createTask,
  getTaskLogs,
  isTauriRuntime,
  listWorktrees,
  listTasks,
  openRunLog,
  planAndDispatchGoal,
  revealArtifact,
  subscribe,
} from "../api";
import { STORY2_GOAL_SAMPLE, type TasksViewProps } from "../tasks";

export function useTasks({
  projects,
  onOpenApprovals,
  onRefreshApprovals,
}: TasksViewProps) {
  const inTauri = isTauriRuntime();
  const [tasks, setTasks] = useState<TaskRecord[]>([]);
  const [branches, setBranches] = useState<Record<string, string>>({});
  useEffect(() => {
    if (!inTauri) return;
    let live = true;
    void listWorktrees().then(rows => {
      if (live) setBranches(Object.fromEntries(rows
        .filter(row => ["active", "awaiting_approval"].includes(row.status))
        .map(row => [row.runId.replace(/-run-1$/, ""), row.branchName])));
    }).catch(e => { if (live) setError(String(e)); });
    return () => { live = false; };
  }, [tasks, inTauri]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [runs, setRuns] = useState<TaskRunRecord[]>([]);
  const [liveLogs, setLiveLogs] = useState<TaskLogEvent[]>([]);
  const [viewMode, setViewMode] = useState<"board" | "list">("board");
  const [loading, setLoading] = useState(inTauri);
  const [modalOpen, setModalOpen] = useState(false);
  const [dispatching, setDispatching] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [goalPrompt, setGoalPrompt] = useState(STORY2_GOAL_SAMPLE);
  const [projectId, setProjectId] = useState(projects[0]?.id ?? "");
  const [priority, setPriority] = useState<TaskPriority>("high");
  const [synthetic, setSynthetic] = useState(true);

  const activeTask =
    tasks.find((t) => t.id === selectedId) ?? tasks[0] ?? null;

  const refreshTasks = useCallback(async () => {
    if (!inTauri) {
      setLoading(false);
      return;
    }
    try {
      const list = await listTasks();
      setTasks(list);
      setSelectedId((prev) => prev ?? list[0]?.id ?? null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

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
    if (!activeTask?.id) {
      setRuns([]);
      return;
    }
    void loadRuns(activeTask.id);
  }, [activeTask?.id, activeTask?.updatedAt, loadRuns]);

  useEffect(() => {
    if (!inTauri) return;
    const offTask = subscribe("task:updated", (updated) => {
      setTasks((prev) => {
        const exists = prev.some((t) => t.id === updated.id);
        return exists
          ? prev.map((t) => (t.id === updated.id ? updated : t))
          : [updated, ...prev];
      });
    });
    const offLog = subscribe("task:log", (ev) => {
      setLiveLogs((prev) => [...prev.slice(-199), ev]);
    });
    return () => {
      offTask();
      offLog();
    };
  }, [inTauri]);

  async function handleDispatchGoal() {
    if (!inTauri || !goalPrompt.trim()) return;
    setDispatching(true);
    setError(null);
    setLiveLogs([]);
    setModalOpen(false);
    try {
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
    } catch (e) {
      setError(String(e));
    } finally {
      setDispatching(false);
    }
  }

  async function handleCreateTodo() {
    if (!inTauri || !goalPrompt.trim()) return;
    setDispatching(true);
    setError(null);
    try {
      const created = await createTask({
        title: goalPrompt.trim().slice(0, 72),
        goalPrompt: goalPrompt.trim(),
        projectId: projectId.trim() || null,
        priority,
      });
      setSelectedId(created.id);
      setModalOpen(false);
      await refreshTasks();
    } catch (e) {
      setError(String(e));
    } finally {
      setDispatching(false);
    }
  }

  async function handleCancelRun(taskId: string) {
    if (!inTauri) return;
    setCancelling(true);
    setError(null);
    try {
      await cancelTaskRun(taskId);
      await refreshTasks();
      await loadRuns(taskId);
    } catch (e) {
      setError(String(e));
    } finally {
      setCancelling(false);
    }
  }

  async function handleRevealArtifact(path: string) {
    if (!inTauri) return;
    try {
      await revealArtifact(path);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleOpenRunLog(runId: string) {
    if (!inTauri) return;
    try {
      await openRunLog(runId);
    } catch (e) {
      setError(String(e));
    }
  }

  const activeLiveLogs = activeTask
    ? liveLogs.filter((l) => l.taskId === activeTask.id)
    : [];

  return {
    branches,
    projects,
    tasks,
    activeTask,
    runs,
    activeLiveLogs,
    viewMode,
    setViewMode,
    loading,
    modalOpen,
    setModalOpen,
    dispatching,
    cancelling,
    error,
    setSelectedId,
    goalPrompt,
    setGoalPrompt,
    projectId,
    setProjectId,
    priority,
    setPriority,
    synthetic,
    setSynthetic,
    refreshTasks,
    handleDispatchGoal,
    handleCreateTodo,
    handleCancelRun,
    handleRevealArtifact,
    handleOpenRunLog,
    onOpenApprovals,
  };
}

export type TasksModel = ReturnType<typeof useTasks>;
