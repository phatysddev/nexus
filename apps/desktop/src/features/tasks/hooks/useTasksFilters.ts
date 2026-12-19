import { useMemo, useState } from "react";
import type { SprintRecord, TaskRecord } from "../../../types";

export function useTasksFilters(tasks: TaskRecord[], sprints: SprintRecord[]) {
  const [activeProjectFilter, setActiveProjectFilter] = useState<string>("all");
  const [assigneeFilter, setAssigneeFilter] = useState<string>("all");
  const [priorityFilter, setPriorityFilter] = useState<string>("all");
  const [dueFilter, setDueFilter] = useState<string>("all");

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
    return tasks.filter((t) => {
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
      return true;
    });
  }, [tasks, activeProjectFilter, assigneeFilter, priorityFilter, dueFilter]);

  const activeSprint = useMemo(
    () => sprints.find((s) => s.status === "active") ?? sprints[0] ?? null,
    [sprints],
  );

  const sprintProgress = useMemo(() => {
    if (!activeSprint) {
      const done = filteredTasks.filter((t) => t.status === "done").length;
      return { done, total: filteredTasks.length };
    }
    const scoped = filteredTasks.filter((t) => t.sprintId === activeSprint.id);
    const done = scoped.filter((t) => t.status === "done").length;
    return { done, total: scoped.length };
  }, [activeSprint, filteredTasks]);

  return {
    activeProjectFilter,
    setActiveProjectFilter,
    assigneeFilter,
    setAssigneeFilter,
    priorityFilter,
    setPriorityFilter,
    dueFilter,
    setDueFilter,
    assigneeOptions,
    filteredTasks,
    activeSprint,
    sprintProgress,
  };
}
