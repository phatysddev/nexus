import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import { formatWorkspaceDate } from "../../../lib/format";
import { type OverviewSummary } from "../../../types";
import { getOverviewSummary, isTauriRuntime, runScheduledJobNow, subscribe } from "../api";
import { type OverviewViewProps } from "../overview";

export function useOverview(props: OverviewViewProps) {
  const { agents, budget, pendingApprovals, onRefreshApprovals } = props;
  const toast = useToast();
  const inTauri = isTauriRuntime();
  const [quickPrompt, setQuickPrompt] = useState("");
  const quickInputRef = useRef<HTMLInputElement | null>(null);

  const [summary, setSummary] = useState<OverviewSummary | null>(null);
  const [loading, setLoading] = useState(inTauri);
  const [runningJobId, setRunningJobId] = useState<string | null>(null);
  const [showMockCalendar, setShowMockCalendar] = useState(true);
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
      subscribe("task:deleted", refresh),
    ];
    return () => disposers.forEach((dispose) => dispose());
  }, [inTauri, refresh]);

  async function handleRunJobNow(jobId: string) {
    if (!inTauri) return;
    setRunningJobId(jobId);
    setError(null);
    try {
      const rec = await runScheduledJobNow(jobId);
      toast.success(`${rec.jobId} finished (${rec.status}): ${rec.summary}`);
      await refresh();
      await onRefreshApprovals();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setRunningJobId(null);
    }
  }

  const now = new Date();
  let formattedDate = formatWorkspaceDate(now, "long");
  let greetingHour = now.getHours();
  if (props.timezone !== "system") {
    try {
      formattedDate = formatWorkspaceDate(now, "long", props.timezone);
      greetingHour = Number(new Intl.DateTimeFormat("en-US", {
        hour: "numeric", hourCycle: "h23", timeZone: props.timezone,
      }).format(now));
    } catch {
      // Fall back to system time for an unrecognized timezone in config.jsonc.
    }
  }

  const upcomingEvents = useMemo(() => summary?.upcomingEvents ?? [], [summary?.upcomingEvents]);
  const hasMockCalendar = useMemo(
    () => upcomingEvents.some((ev) => ev.isMock),
    [upcomingEvents],
  );
  const visibleEvents = useMemo(
    () => (showMockCalendar ? upcomingEvents : upcomingEvents.filter((ev) => !ev.isMock)),
    [showMockCalendar, upcomingEvents],
  );

  const monthSpendUsd = useMemo(
    () => budget.reduce((acc, row) => acc + (Number.isFinite(row.spentUsd) ? row.spentUsd : 0), 0),
    [budget],
  );

  const effectivePending = summary?.pendingApprovals ?? pendingApprovals;
  const effectiveAgentsWorking =
    summary?.agentsWorking ?? agents.filter((a) => a.enabled).length;
  const effectiveTasksToday = summary?.tasksToday ?? 0;

  return {
    ...props,
    quickPrompt,
    setQuickPrompt,
    quickInputRef,
    summary,
    loading,
    runningJobId,
    showMockCalendar,
    setShowMockCalendar,
    hasMockCalendar,
    visibleEvents,
    monthSpendUsd,
    error,
    refresh,
    handleRunJobNow,
    greetingHour,
    formattedDate,
    effectivePending,
    effectiveAgentsWorking,
    effectiveTasksToday,
  };
}

export type OverviewModel = ReturnType<typeof useOverview>;
