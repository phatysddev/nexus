import { useEffect, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { ActivityRecord, TaskRunRecord } from "../../../types";
import { getOverviewSummary, getTaskLogs, isTauriRuntime, listTasks, subscribe } from "../api";
import type { TABS } from "../agents";

export type AgentRun = Pick<TaskRunRecord, "id" | "agentId" | "status" | "startedAt" | "completedAt"> & {
  taskTitle: string;
};

export function useAgentHistory(tab: (typeof TABS)[number], refreshVersion: number) {
  const [runs, setRuns] = useState<AgentRun[] | null>(null);
  const [activity, setActivity] = useState<ActivityRecord[] | null>(null);
  const [error, setError] = useState<{ tab: typeof tab; message: string } | null>(null);

  useEffect(() => {
    if (tab === "My Agents" || !isTauriRuntime()) return;

    let current = true;
    let request = 0;
    async function load() {
      const id = ++request;
      const canCommit = () => current && id === request;
      try {
        if (tab === "Activity") {
          const summary = await getOverviewSummary();
          if (canCommit()) {
            setActivity(summary.recentActivity.filter((item) => item.agentId && item.agentId !== "system"));
          }
        } else {
          const tasks = await listTasks();
          const taskRuns = await Promise.all(
            tasks.filter((task) => task.startedAt !== null).map(async (task) => {
              const records = await getTaskLogs(task.id);
              return records.map(({ id, agentId, status, startedAt, completedAt }) => ({
                id, agentId, status, startedAt, completedAt, taskTitle: task.title,
              }));
            }),
          );
          if (canCommit()) setRuns(taskRuns.flat().sort((a, b) => b.startedAt - a.startedAt));
        }
        if (canCommit()) setError(null);
      } catch (reason) {
        if (canCommit()) setError({ tab, message: redactSecrets(String(reason)) });
      }
    }

    void load();
    const unlisten = tab === "Activity"
      ? subscribe("activity:updated", () => void load())
      : subscribe("task:updated", () => void load());
    return () => {
      current = false;
      unlisten();
    };
  }, [tab, refreshVersion]);

  const tabError = error?.tab === tab ? error.message : null;
  return {
    runs,
    activity,
    error: tabError,
    loading: isTauriRuntime() && !tabError &&
      ((tab === "Runs" && runs === null) || (tab === "Activity" && activity === null)),
  };
}

export type AgentHistory = ReturnType<typeof useAgentHistory>;
