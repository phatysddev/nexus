import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  Bot,
  CalendarClock,
  Check,
  Play,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  X,
} from "lucide-react";
import {
  type AgentSummary,
  type OverviewSummary,
  getOverviewSummary,
  isTauriRuntime,
  resolveApproval,
  runScheduledJobNow,
} from "../lib/nexus";
import { StatusPill } from "../components/ui";

interface OverviewDashboardViewProps {
  agents: AgentSummary[];
  pendingApprovals: number;
  onOpenChat: (initialPrompt?: string) => void;
  onOpenApprovals: () => void;
  onOpenAgents: () => void;
  onRefreshApprovals: () => Promise<void>;
}

function greetingForHour(hour: number): string {
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

function formatUnixTime(ts: number | null): string {
  if (!ts) return "Never run";
  return new Date(ts * 1000).toLocaleString();
}

export function OverviewDashboardView({
  agents,
  pendingApprovals,
  onOpenChat,
  onOpenApprovals,
  onOpenAgents,
  onRefreshApprovals,
}: OverviewDashboardViewProps) {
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
    let unlistenActivity: (() => void) | null = null;
    let unlistenCreated: (() => void) | null = null;
    let unlistenResolved: (() => void) | null = null;
    void listen("activity:updated", () => void refresh()).then((fn) => {
      unlistenActivity = fn;
    });
    void listen("approval:created", () => void refresh()).then((fn) => {
      unlistenCreated = fn;
    });
    void listen("approval:resolved", () => void refresh()).then((fn) => {
      unlistenResolved = fn;
    });
    return () => {
      unlistenActivity?.();
      unlistenCreated?.();
      unlistenResolved?.();
    };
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
      await refresh();
      await onRefreshApprovals();
    } catch (e) {
      setError(String(e));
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

  return (
    <div className="flex-1 overflow-y-auto px-6 py-6">
      <div className="mx-auto max-w-6xl space-y-6">
        {/* Date & Greeting + Quick Ask Bar (⌘K) */}
        <div className="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
          <div>
            <div className="text-xs font-medium text-muted">
              {formattedDate}
            </div>
            <h1 className="mt-0.5 text-2xl font-semibold tracking-tight text-primary">
              {greetingForHour(now.getHours())}, Local User
            </h1>
          </div>

          <div className="flex w-full max-w-lg items-center gap-2">
            <form
              onSubmit={(e) => {
                e.preventDefault();
                onOpenChat(quickPrompt.trim() || undefined);
              }}
              className="flex flex-1 items-center gap-2.5 rounded-xl border border-border-subtle bg-surface px-3.5 py-2 focus-within:border-border-strong"
            >
              <Sparkles
                className="h-4 w-4 shrink-0 text-mint"
                strokeWidth={1.75}
              />
              <input
                ref={quickInputRef}
                type="text"
                value={quickPrompt}
                onChange={(e) => setQuickPrompt(e.target.value)}
                placeholder="Quick Ask NEXUS…"
                className="min-w-0 flex-1 bg-transparent text-[13px] text-primary placeholder:text-muted focus:outline-none"
              />
              <kbd className="rounded-md border border-border-subtle bg-canvas px-1.5 py-0.5 font-mono text-[11px] text-muted">
                ⌘K
              </kbd>
            </form>

            <button
              type="button"
              onClick={() => void refresh()}
              disabled={loading}
              title="Refresh overview"
              className="inline-flex items-center gap-1.5 rounded-xl border border-border-subtle bg-surface px-3 py-2.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
                strokeWidth={1.75}
              />
            </button>
          </div>
        </div>

        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
            {error}
          </div>
        )}

        {banner && (
          <div className="rounded-xl border border-mint/30 bg-mint-bg px-4 py-3 text-xs text-mint">
            {banner}
          </div>
        )}

        {/* KPI Cards */}
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          <div className="rounded-xl border border-border-subtle bg-surface p-4">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Tasks today
            </div>
            <div className="mt-2 text-2xl font-semibold tracking-tight text-primary tabular-nums">
              {effectiveTasksToday}
            </div>
            <div className="mt-1 text-xs text-secondary">
              Proactive cron runs logged in SQLite
            </div>
          </div>

          <div className="rounded-xl border border-border-subtle bg-surface p-4">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Agents working
            </div>
            <div className="mt-2 text-2xl font-semibold tracking-tight text-primary tabular-nums">
              {effectiveAgentsWorking}
            </div>
            <div className="mt-1 text-xs text-secondary">
              Active agents ready in ~/.config/nexus/agents
            </div>
          </div>

          <button
            type="button"
            onClick={onOpenApprovals}
            className="rounded-xl border border-border-subtle bg-surface p-4 text-left transition-colors hover:border-border-strong hover:bg-surface-elevated"
          >
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Pending approvals
            </div>
            <div
              className={`mt-2 text-2xl font-semibold tracking-tight tabular-nums ${
                effectivePending > 0 ? "text-amber" : "text-primary"
              }`}
            >
              {effectivePending}
            </div>
            <div className="mt-1 text-xs text-secondary">
              {effectivePending > 0
                ? "Click to review Ask-gated actions"
                : "Governed actions clear"}
            </div>
          </button>
        </div>

        {/* Asymmetric 2-column Dashboard */}
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
          {/* Left Column: Up next + Recent activity */}
          <div className="space-y-4 lg:col-span-2">
            {/* Up next */}
            <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <CalendarClock
                    className="h-4 w-4 text-mint"
                    strokeWidth={1.75}
                  />
                  <h2 className="text-sm font-medium text-primary">Up next</h2>
                </div>
                <StatusPill
                  tone={
                    (summary?.scheduledJobs.length ?? 0) > 0
                      ? "mint"
                      : "neutral"
                  }
                  dot
                  label={`${summary?.scheduledJobs.length ?? 0} scheduled`}
                />
              </div>

              {(summary?.scheduledJobs.length ?? 0) === 0 ? (
                <p className="text-[13px] text-secondary">
                  No proactive schedules configured yet.
                </p>
              ) : (
                <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
                  {summary?.scheduledJobs.map((job) => {
                    const isRunning = runningJobId === job.id;
                    return (
                      <div
                        key={job.id}
                        className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
                      >
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="text-[13px] font-medium text-primary">
                              {job.label}
                            </span>
                            <span className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 font-mono text-[10px] text-muted">
                              {job.cron}
                            </span>
                            {job.lastStatus && (
                              <StatusPill
                                tone={
                                  job.lastStatus === "ok"
                                    ? "mint"
                                    : job.lastStatus === "failed"
                                      ? "danger"
                                      : "amber"
                                }
                                label={`Last: ${job.lastStatus}`}
                              />
                            )}
                          </div>
                          <div className="mt-1 flex flex-wrap items-center gap-2 text-xs text-secondary">
                            <span className="font-mono text-mint">
                              @{job.agentId}
                            </span>
                            <span className="text-muted">·</span>
                            <span>
                              {job.lastSummary ??
                                `Last run: ${formatUnixTime(job.lastRunAt)}`}
                            </span>
                          </div>
                        </div>

                        <button
                          type="button"
                          onClick={() => void handleRunJobNow(job.id)}
                          disabled={isRunning}
                          className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-surface px-2.5 py-1.5 text-xs font-medium text-primary transition-colors hover:border-mint/40 hover:text-mint disabled:opacity-50"
                        >
                          <Play
                            className="h-3 w-3 text-mint"
                            strokeWidth={1.75}
                          />
                          <span>{isRunning ? "Running…" : "Run now"}</span>
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </section>

            {/* Recent activity */}
            <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Activity
                    className="h-4 w-4 text-mint"
                    strokeWidth={1.75}
                  />
                  <h2 className="text-sm font-medium text-primary">
                    Recent activity
                  </h2>
                </div>
                <span className="text-[11px] text-muted">
                  SQLite activity_log
                </span>
              </div>

              {(summary?.recentActivity.length ?? 0) === 0 ? (
                <p className="text-[13px] text-secondary">
                  No activity recorded yet. Run a scheduled check or send a chat
                  message to populate this feed.
                </p>
              ) : (
                <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
                  {summary?.recentActivity.map((act) => (
                    <div
                      key={act.id}
                      className="flex items-start justify-between gap-3 px-4 py-2.5 text-xs"
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="font-medium text-primary">
                            {act.title}
                          </span>
                          <span className="font-mono text-[11px] text-mint">
                            @{act.agentId}
                          </span>
                        </div>
                        <p className="mt-0.5 truncate text-secondary">
                          {act.detail}
                        </p>
                      </div>
                      <div className="flex shrink-0 items-center gap-2">
                        <StatusPill
                          tone={
                            act.status === "ok"
                              ? "mint"
                              : act.status === "failed"
                                ? "danger"
                                : "amber"
                          }
                          label={act.status}
                        />
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </section>
          </div>

          {/* Right Column: Needs you + Agent status */}
          <div className="space-y-4">
            {/* Needs you approval card */}
            <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <ShieldAlert
                    className="h-4 w-4 text-amber"
                    strokeWidth={1.75}
                  />
                  <h2 className="text-sm font-medium text-primary">Needs you</h2>
                </div>
                <StatusPill
                  tone={effectivePending > 0 ? "amber" : "mint"}
                  label={`${effectivePending} pending`}
                />
              </div>

              {(summary?.pendingApprovalItems.length ?? 0) === 0 ? (
                <p className="text-[13px] text-secondary">
                  Actions configured with the{" "}
                  <span className="text-amber">Ask</span> policy pause here for
                  your direct review.
                </p>
              ) : (
                <div className="space-y-2.5">
                  {summary?.pendingApprovalItems.slice(0, 3).map((item) => {
                    const busy = resolvingId === item.id;
                    return (
                      <div
                        key={item.id}
                        className="space-y-2.5 rounded-xl border border-amber/30 bg-amber-bg p-3"
                      >
                        <div>
                          <div className="text-xs font-semibold text-primary">
                            {item.actionLabel}
                          </div>
                          <div className="mt-0.5 truncate font-mono text-[11px] text-secondary">
                            @{item.agentId} · {item.destination}
                          </div>
                        </div>

                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() =>
                              void handleQuickApproval(item.id, "approve_once")
                            }
                            className="inline-flex flex-1 items-center justify-center gap-1 rounded-lg bg-amber px-2.5 py-1.5 text-[11px] font-semibold text-canvas hover:opacity-90 disabled:opacity-50"
                          >
                            <Check className="h-3 w-3" strokeWidth={2} />
                            <span>Review &amp; Approve</span>
                          </button>
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() =>
                              void handleQuickApproval(item.id, "deny")
                            }
                            className="inline-flex items-center justify-center gap-1 rounded-lg border border-danger/30 bg-danger-bg px-2.5 py-1.5 text-[11px] font-medium text-danger hover:opacity-90 disabled:opacity-50"
                          >
                            <X className="h-3 w-3" strokeWidth={1.75} />
                            <span>Deny</span>
                          </button>
                        </div>
                      </div>
                    );
                  })}

                  <button
                    type="button"
                    onClick={onOpenApprovals}
                    className="w-full rounded-lg border border-border-subtle bg-canvas py-1.5 text-center text-xs font-medium text-secondary hover:border-border-strong hover:text-primary"
                  >
                    Open full Approvals Inbox →
                  </button>
                </div>
              )}
            </section>

            {/* Agent status card */}
            <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <Bot className="h-4 w-4 text-mint" strokeWidth={1.75} />
                  <h2 className="text-sm font-medium text-primary">
                    Agent status
                  </h2>
                </div>
                <button
                  type="button"
                  onClick={onOpenAgents}
                  className="text-[11px] font-medium text-mint hover:underline"
                >
                  Manage
                </button>
              </div>

              {agents.length === 0 ? (
                <p className="text-[13px] text-secondary">
                  No agents registered yet.
                </p>
              ) : (
                <div className="space-y-2">
                  {agents.map((ag) => (
                    <div
                      key={ag.name}
                      className="flex items-center justify-between gap-2 rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs"
                    >
                      <div className="min-w-0">
                        <div className="truncate font-mono font-medium text-primary">
                          @{ag.name}
                        </div>
                        <div className="text-[11px] capitalize text-muted">
                          {ag.archetype}
                        </div>
                      </div>
                      <StatusPill
                        tone={ag.enabled ? "mint" : "neutral"}
                        dot
                        label={ag.enabled ? "Ready" : "Paused"}
                      />
                    </div>
                  ))}
                </div>
              )}
            </section>
          </div>
        </div>
      </div>
    </div>
  );
}
