import { useCallback, useEffect, useRef, useState } from "react";
import type {
  SprintRecord,
  TaskLogEvent,
  TaskPriority,
  TaskRecord,
  TaskRunRecord,
  TaskStatus,
  UpdateTaskInput,
} from "../../../types";
import {
  acceptTask,
  cancelTaskRun,
  createTask,
  deleteTask,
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
import { type TasksViewMode, type TasksViewProps } from "../tasks";
import { useTasksFilters } from "./useTasksFilters";

export interface OpenCreateOptions {
  status?: TaskStatus;
  runWithAgent?: boolean;
  title?: string;
  description?: string;
  projectId?: string;
  sprintId?: string | null;
}

export function useTasks(props: TasksViewProps) {
  const { projects, onRefreshApprovals } = props;
  const inTauri = isTauriRuntime();
  const [tasks, setTasks] = useState<TaskRecord[]>([]);
  const deletedTaskIds = useRef(new Set<string>());
  const [sprints, setSprints] = useState<SprintRecord[]>([]);
  const [branches, setBranches] = useState<Record<string, string>>({});
  const filters = useTasksFilters(tasks, sprints);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [runs, setRuns] = useState<TaskRunRecord[]>([]);
  const [liveLogs, setLiveLogs] = useState<TaskLogEvent[]>([]);
  const [viewMode, setViewMode] = useState<TasksViewMode>("board");
  const [loading, setLoading] = useState(inTauri);
  const [modalOpen, setModalOpen] = useState(false);
  const [sprintFormOpen, setSprintFormOpen] = useState(false);
  const [dispatching, setDispatching] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [createTitle, setCreateTitle] = useState("");
  const [createDescription, setCreateDescription] = useState("");
  const [createStatus, setCreateStatus] = useState<TaskStatus>("todo");
  const [createDueDate, setCreateDueDate] = useState("");
  const [createSprintId, setCreateSprintId] = useState("");
  const [runWithAgent, setRunWithAgent] = useState(false);
  const [projectId, setProjectId] = useState(projects[0]?.id ?? "");
  const [priority, setPriority] = useState<TaskPriority>("medium");
  const [synthetic, setSynthetic] = useState(false);

  const openCreateModal = useCallback(
    (opts?: OpenCreateOptions) => {
      setCreateTitle(opts?.title ?? "");
      setCreateDescription(opts?.description ?? "");
      setCreateStatus(opts?.status ?? "todo");
      setCreateDueDate("");
      setCreateSprintId(
        opts?.sprintId === undefined
          ? filters.activeSprint?.id ?? ""
          : opts.sprintId ?? "",
      );
      setRunWithAgent(Boolean(opts?.runWithAgent));
      setProjectId(
        opts?.projectId ??
          (filters.activeProjectFilter !== "all"
            ? filters.activeProjectFilter
            : projects[0]?.id ?? ""),
      );
      setPriority("medium");
      setSynthetic(false);
      setModalOpen(true);
    },
    [filters.activeProjectFilter, filters.activeSprint?.id, projects],
  );

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || e.isComposing) return;
      if (modalOpen || !(e.target instanceof Element)) return;
      if (e.target.closest("input, textarea, select, [contenteditable], [role='dialog'], [data-nexus-portal]")) return;
      if (e.target.closest("dialog") && !e.target.closest("#task-inspector")) return;
      if (e.key === "n" || e.key === "N") {
        e.preventDefault();
        openCreateModal();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [modalOpen, openCreateModal]);

  useEffect(() => {
    if (!inTauri) return;
    let live = true;
    void listWorktrees()
      .then((rows) => {
        if (!live) return;
        setBranches(
          Object.fromEntries(
            rows
              .filter((r) => ["active", "awaiting_approval"].includes(r.status))
              .map((r) => [r.runId.replace(/-run-1$/, ""), r.branchName]),
          ),
        );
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
          filters.activeProjectFilter === "all" ? null : filters.activeProjectFilter,
        ),
      ]);
      setTasks(taskList.filter((task) => !deletedTaskIds.current.has(task.id)));
      setSprints(sprintList);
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

  const removeTask = useCallback((id: string) => {
    deletedTaskIds.current.add(id);
    setTasks((previous) => previous.filter((task) => task.id !== id));
    setSelectedId((previous) => previous === id ? null : previous);
    setLiveLogs((previous) => previous.filter((log) => log.taskId !== id));
  }, []);

  useEffect(() => {
    if (!inTauri) return;
    const offTask = subscribe("task:updated", (updated) => {
      if (deletedTaskIds.current.has(updated.id)) return;
      setTasks((prev) =>
        prev.some((t) => t.id === updated.id)
          ? prev.map((t) => (t.id === updated.id ? updated : t))
          : [updated, ...prev],
      );
    });
    const offDeleted = subscribe("task:deleted", removeTask);
    const offLog = subscribe("task:log", (ev) => {
      setLiveLogs((prev) => [...prev.slice(-199), ev]);
    });
    return () => {
      offTask();
      offDeleted();
      offLog();
    };
  }, [inTauri, removeTask]);

  const activeTask = tasks.find((t) => t.id === selectedId) ?? null;

  useEffect(() => {
    if (!activeTask?.id) {
      setRuns([]);
      return;
    }
    void loadRuns(activeTask.id);
  }, [activeTask?.id, activeTask?.updatedAt, loadRuns]);

  async function runAction(fn: () => Promise<void>) {
    if (!inTauri) return false;
    setError(null);
    try {
      await fn();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    }
  }

  async function handleQuickAdd(title: string, status: TaskStatus = "todo", sprintId?: string | null) {
    const trimmed = title.trim();
    if (!inTauri || !trimmed) return;
    await runAction(async () => {
      const created = await createTask({
        title: trimmed,
        goalPrompt: trimmed,
        projectId: filters.activeProjectFilter !== "all" ? filters.activeProjectFilter : null,
        priority: "normal",
        sprintId: sprintId === undefined ? filters.activeSprint?.id ?? null : sprintId,
      });
      if (status !== "todo") await moveTaskStatus(created.id, status);
      await refreshTasks();
    });
  }

  async function handleCreateFromModal() {
    const title = createTitle.trim();
    const prompt = (createDescription.trim() || title);
    if (!inTauri || !prompt) return;
    setDispatching(true);
    await runAction(async () => {
      if (runWithAgent) {
        setLiveLogs([]);
        setModalOpen(false);
        const result = await planAndDispatchGoal({
          goalPrompt: prompt,
          projectId: projectId.trim() || null,
          priority,
          synthetic,
        });
        setSelectedId(result.task.id);
        setRuns(result.runs);
        await refreshTasks();
        await onRefreshApprovals();
      } else {
        const created = await createTask({
          title: title || prompt.slice(0, 72),
          goalPrompt: prompt,
          projectId: projectId.trim() || null,
          priority,
          sprintId: createSprintId || null,
          dueDate: createDueDate || null,
        });
        if (createStatus !== "todo") await moveTaskStatus(created.id, createStatus);
        setModalOpen(false);
        await refreshTasks();
      }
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
  const handleUpdateTask = (id: string, input: UpdateTaskInput) =>
    runAction(async () => {
      await updateTask(id, input);
      await refreshTasks();
    });
  const handleDeleteTask = (id: string) =>
    runAction(async () => {
      await deleteTask(id);
      removeTask(id);
    });
  const handleAssignSprint = (id: string, sprintId: string | null) =>
    handleUpdateTask(id, { sprintId });
  const handleCreateSprint = (pid: string, name: string, goal: string) =>
    runAction(async () => {
      await saveSprint({ projectId: pid, name, goal, status: "active" });
      setSprintFormOpen(false);
      await refreshTasks();
    });
  const handleCompleteSprint = (sprint: SprintRecord) =>
    runAction(async () => {
      await saveSprint({
        id: sprint.id,
        projectId: sprint.projectId,
        name: sprint.name,
        goal: sprint.goal,
        status: "completed",
      });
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

  const activeLiveLogs = activeTask ? liveLogs.filter((l) => l.taskId === activeTask.id) : [];

  return {
    ...props, ...filters, branches, tasks, sprints, activeTask, runs, activeLiveLogs,
    viewMode, setViewMode, loading, modalOpen, setModalOpen, sprintFormOpen, setSprintFormOpen,
    dispatching, cancelling, error, selectedId, setSelectedId,
    createTitle, setCreateTitle, createDescription, setCreateDescription,
    createStatus, setCreateStatus, createDueDate, setCreateDueDate,
    createSprintId, setCreateSprintId, runWithAgent, setRunWithAgent,
    projectId, setProjectId, priority, setPriority, synthetic, setSynthetic,
    openCreateModal, refreshTasks, handleQuickAdd, handleCreateFromModal,
    handleMoveStatus, handleAcceptTask, handleUpdateTask, handleDeleteTask, handleAssignSprint,
    handleCreateSprint, handleCompleteSprint, handleCancelRun,
    handleRevealArtifact: (path: string) => runAction(() => revealArtifact(path)),
    handleOpenRunLog: (runId: string) => runAction(async () => { await openRunLog(runId); }),
  };
}

export type TasksModel = ReturnType<typeof useTasks>;
