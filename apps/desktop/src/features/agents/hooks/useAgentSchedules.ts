import { useEffect, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { QuietHoursConfig, ScheduledJobView } from "../../../types";
import { getNotificationsConfig, getOverviewSummary, isTauriRuntime, openConfigDir, runScheduledJobNow, subscribe } from "../api";

export function useAgentSchedules(refreshVersion: number) {
  const [jobs, setJobs] = useState<ScheduledJobView[] | null>(null);
  const [quietHours, setQuietHours] = useState<QuietHoursConfig | null>(null);
  const [loadError, setLoadError] = useState("");
  const [actionError, setActionError] = useState("");
  const [runningJobId, setRunningJobId] = useState<string | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let current = true;
    let request = 0;

    async function load() {
      const id = ++request;
      try {
        const { scheduledJobs } = await getOverviewSummary();
        if (!current || request !== id) return;
        setJobs(scheduledJobs.filter((job) => job.agentId !== "nexus-system"));
        setLoadError("");
      } catch (reason) {
        if (current && request === id) setLoadError(redactSecrets(String(reason)));
      }
    }

    void load();
    void getNotificationsConfig().then((config) => {
      if (current) setQuietHours(config.quietHours);
    }).catch(() => {
      if (current) setQuietHours(null);
    });
    const unsubscribe = subscribe("job:completed", () => void load());
    return () => {
      current = false;
      unsubscribe();
    };
  }, [refreshVersion]);

  async function runNow(jobId: string) {
    setActionError("");
    setRunningJobId(jobId);
    try {
      const result = await runScheduledJobNow(jobId);
      setJobs((current) => current?.map((job) => job.id === jobId && (job.lastRunAt ?? 0) <= result.finishedAt
        ? { ...job, lastStatus: result.status, lastRunAt: result.finishedAt, lastSummary: result.summary }
        : job) ?? null);
    } catch (reason) {
      setActionError(redactSecrets(String(reason)));
    } finally {
      setRunningJobId(null);
    }
  }

  async function configure() {
    try {
      setActionError("");
      await openConfigDir();
    } catch (reason) {
      setActionError(redactSecrets(String(reason)));
    }
  }

  return { jobs, quietHours, loadError, actionError, runningJobId, runNow, configure };
}
