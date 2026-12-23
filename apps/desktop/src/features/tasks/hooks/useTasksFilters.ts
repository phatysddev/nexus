import { useCallback, useMemo, useState } from "react";
import type { SprintRecord, TaskRecord } from "../../../types";

export function useTasksFilters(tasks: TaskRecord[], sprints: SprintRecord[]) {
  const [activeProjectFilter, setActiveProjectFilter] = useState<string>("all");
  const [assigneeFilter, setAssigneeFilter] = useState<string>("all");
  const [priorityFilter, setPriorityFilter] = useState<string>("all");
  const [dueFilter, setDueFilter] = useState<string>("all");
  const [search, setSearch] = useState<string>("");
  const [showCompleted, setShowCompleted] = useState<boolean>(true);

  const assigneeOptions = useMemo(() => {
    const set = new Set<string>();
    for (const t of tasks) {
      if (t.assignedAgentId) set.add(t.assignedAgentId);
      if (t.assigneeId) set.add(t.assigneeId);
      for (const a of t.participatingAgents) set.add(a);
    }
    return Array.from(set).sort();
  }, [tasks]);

  const filteredTasks = useMemo(() => {
    const q = search.trim().toLowerCase();
    return tasks.filter((t) => {
      if (!showCompleted && (t.status === "done" || t.status === "cancelled")) {
        return false;
      }
      if (activeProjectFilter !== "all" && t.projectId !== activeProjectFilter) {
        return false;
      }
      if (assigneeFilter === "owner") {
        if (t.assigneeType === "agent" || t.assignedAgentId) return false;
      } else if (assigneeFilter !== "all") {
        const matches =
          t.assigneeId === assigneeFilter ||
          t.assignedAgentId === assigneeFilter ||
          t.participatingAgents.includes(assigneeFilter);
        if (!matches) return false;
      }
      if (priorityFilter !== "all" && t.priority !== priorityFilter) return false;
      if (dueFilter === "scheduled" && !t.dueDate) return false;
      if (dueFilter === "unscheduled" && t.dueDate) return false;
      if (q) {
        const haystack = [
          t.title,
          t.goalPrompt,
          t.assigneeId,
          t.assignedAgentId,
          t.summary,
          ...t.participatingAgents,
        ]
          .filter(Boolean)
          .join(" ")
          .toLowerCase();
        if (!haystack.includes(q)) return false;
      }
      return true;
    });
  }, [
    tasks,
    activeProjectFilter,
    assigneeFilter,
    priorityFilter,
    dueFilter,
    search,
    showCompleted,
  ]);

  const activeSprint = useMemo(
    () => sprints.find((s) => s.status === "active") ?? null,
    [sprints],
  );

  const sprintProgress = useMemo(() => {
    if (!activeSprint) return { done: 0, total: 0 };
    const scoped = tasks.filter(
      (t) =>
        t.sprintId === activeSprint.id &&
        (activeProjectFilter === "all" || t.projectId === activeProjectFilter),
    );
    const done = scoped.filter((t) => t.status === "done").length;
    return { done, total: scoped.length };
  }, [activeSprint, tasks, activeProjectFilter]);

  const activeFilterCount =
    (assigneeFilter !== "all" ? 1 : 0) +
    (priorityFilter !== "all" ? 1 : 0) +
    (dueFilter !== "all" ? 1 : 0) +
    (!showCompleted ? 1 : 0);

  const hasActiveFilters = activeFilterCount > 0;

  const resetFilters = useCallback(() => {
    setAssigneeFilter("all");
    setPriorityFilter("all");
    setDueFilter("all");
    setShowCompleted(true);
  }, []);

  return {
    activeProjectFilter,
    setActiveProjectFilter,
    assigneeFilter,
    setAssigneeFilter,
    priorityFilter,
    setPriorityFilter,
    dueFilter,
    setDueFilter,
    search,
    setSearch,
    showCompleted,
    setShowCompleted,
    activeFilterCount,
    hasActiveFilters,
    resetFilters,
    assigneeOptions,
    filteredTasks,
    activeSprint,
    sprintProgress,
  };
}
