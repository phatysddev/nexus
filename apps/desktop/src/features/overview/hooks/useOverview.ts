import { useCallback, useEffect, useRef, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import { type OverviewSummary } from "../../../types";
import { getOverviewSummary, isTauriRuntime, resolveApproval, runScheduledJobNow, subscribe } from "../api";
import { type OverviewViewProps } from "../overview";

export function useOverview({
  agents,
  pendingApprovals,
  onOpenChat,
  onOpenApprovals,
  onOpenAgents,
  onRefreshApprovals,
}: OverviewViewProps) {
  const toast = useToast();
  const inTauri = isTauriRuntime();
  const [quickPrompt, setQuickPrompt] = useState("");
  const quickInputRef = useRef<HTMLInputElement | null>(null);

  const [summary, setSummary] = useState<OverviewSummary | null>(null);
  const [loading, setLoading] = useState(inTauri);
  const [runningJobId, setRunningJobId] = useState<string | null>(null);
  const [resolvingId, setResolvingId] = useState<number | null>(null);
  const [banner, setBanner] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (!inTauri) {
      setLoading(false);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      setSummary(await getOverviewSummary());
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!inTauri) return;
    const disposers = [
      subscribe("activity:updated", refresh),
      subscribe("approval:created", (payload) => {
        if (payload.origin !== "autonomous") return;
        void refresh();
      }),
      subscribe("approval:resolved", (payload) => {
        if (payload.origin === "chat_inline") return;
        void refresh();
      }),
      subscribe("task:updated", refresh),
    ];
    return () => disposers.forEach((dispose) => dispose());
  }, [inTauri, refresh]);

  // ⌘K / Ctrl+K shortcut to focus Quick Ask
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        quickInputRef.current?.focus();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  async function handleRunJobNow(jobId: string) {
    if (!inTauri) return;
    setRunningJobId(jobId);
    setError(null);
    setBanner(null);
    try {
      const rec = await runScheduledJobNow(jobId);
      setBanner(`Scheduled job "${rec.jobId}" finished (${rec.status}): ${rec.summary}`);
      await refresh();
      await onRefreshApprovals();
    } catch (e) {
      setError(String(e));
    } finally {
      setRunningJobId(null);
    }
  }

  async function handleQuickApproval(
    id: number,
    decision: "approve_once" | "deny",
  ) {
    if (!inTauri) return;
    setResolvingId(id);
    setError(null);
    setBanner(null);
    try {
      const res = await resolveApproval(id, decision);
      setBanner(res.executionOutcome);
      toast.success(decision === "deny" ? "Action denied" : "Action approved");
      await refresh();
      await onRefreshApprovals();
    } catch (e) {
      const message = String(e);
      setError(message);
      toast.error(message);
    } finally {
      setResolvingId(null);
    }
  }

  const now = new Date();
  const formattedDate = now.toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
    year: "numeric",
  });

  const effectivePending = summary?.pendingApprovals ?? pendingApprovals;
  const effectiveAgentsWorking =
    summary?.agentsWorking ?? agents.filter((a) => a.enabled).length;
  const effectiveTasksToday = summary?.tasksToday ?? 0;

  return {
    agents, onOpenChat, onOpenApprovals, onOpenAgents,
    quickPrompt, setQuickPrompt, quickInputRef, summary,
    loading, runningJobId, resolvingId, banner,
    error, refresh, handleRunJobNow, handleQuickApproval,
    now, formattedDate, effectivePending, effectiveAgentsWorking,
    effectiveTasksToday,
  };
}

export type OverviewModel = ReturnType<typeof useOverview>;
