import { CalendarClock, Play } from "lucide-react";
import { Card, StatusPill } from "../../../components/ui";
import { formatUnix } from "../../../lib/format";
import { type OverviewModel } from "../hooks/useOverview";

export function UpNextList({ model }: { model: OverviewModel }) {
  const { summary, runningJobId, handleRunJobNow } = model;
  return (
    <Card as="section" variant="compact">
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
                        `Last run: ${formatUnix(job.lastRunAt, "Never run")}`}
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
    </Card>
  );
}
