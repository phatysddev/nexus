import { useEffect, useState } from "react";
import type { ApprovalRecord, OverviewSummary, TaskRecord } from "../../../types";
import { getOverviewSummary, isTauriRuntime, listApprovals, listTasks, subscribe } from "../api";

export function useBriefing(temporaryChat: boolean) {
  const [summary, setSummary] = useState<OverviewSummary | null>(null);
  const [tasks, setTasks] = useState<TaskRecord[] | null>(null);
  const [approvals, setApprovals] = useState<ApprovalRecord[] | null>(null);

  useEffect(() => {
    setSummary(null);
    if (!isTauriRuntime()) return;
    let live = true;
    let overviewId = 0;
    let taskId = 0;
    let approvalId = 0;
    function refreshOverview() {
      if (temporaryChat) return;
      const id = ++overviewId;
      void getOverviewSummary().then((value) => {
        if (live && id === overviewId) setSummary(value);
      }).catch(() => {});
    }
    function refreshTasks() {
      const id = ++taskId;
      void listTasks().then((value) => {
        if (live && id === taskId) setTasks(value);
      }).catch(() => {});
    }
    function refreshApprovals() {
      const id = ++approvalId;
      void listApprovals("pending", "autonomous").then((value) => {
        if (live && id === approvalId) setApprovals(value);
      }).catch(() => {});
    }
    refreshOverview();
    refreshTasks();
    refreshApprovals();
    const off = [
      subscribe("activity:updated", refreshOverview),
      subscribe("approval:created", (payload) => {
        if (payload.origin !== "autonomous") return;
        refreshApprovals();
      }),
      subscribe("approval:resolved", (payload) => {
        if (payload.origin === "chat_inline") return;
        refreshApprovals();
      }),
      subscribe("task:updated", refreshTasks),
    ];
    return () => {
      live = false;
      off.forEach((dispose) => dispose());
    };
  }, [temporaryChat]);

  return { summary, tasks, approvals };
}
