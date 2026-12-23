import { ChevronRight, Play, Plus } from "lucide-react";
import { formatEventWindow } from "../overview";
import { type OverviewModel } from "../hooks/useOverview";

export function UpNextList({ model }: { model: OverviewModel }) {
  const {
    summary,
    visibleEvents,
    runningJobId,
    handleRunJobNow,
    onOpenTasks,
    onOpenAgents,
  } = model;

  const scheduledJobs = summary?.scheduledJobs ?? [];
  const totalCount = scheduledJobs.length + visibleEvents.length;

  return (
    <section aria-label="Up next" className="space-y-2.5">
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-[13px] font-medium text-primary">Up next</h2>
        <div className="flex items-center gap-3 text-[12px] text-muted">
          <button
            type="button"
            onClick={onOpenTasks}
            className="inline-flex items-center gap-0.5 transition-colors hover:text-primary"
          >
            Tasks
            <ChevronRight className="size-3" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={onOpenAgents}
            className="inline-flex items-center gap-0.5 transition-colors hover:text-primary"
          >
            Schedules
            <ChevronRight className="size-3" strokeWidth={1.75} />
          </button>
        </div>
      </div>

      {totalCount === 0 ? (
        <div className="flex items-center justify-between gap-3 border-t border-border-subtle py-4 text-[13px] text-muted">
          <span>Nothing scheduled next.</span>
          <button
            type="button"
            onClick={onOpenTasks}
            className="inline-flex items-center gap-1 text-xs font-medium text-secondary transition-colors hover:text-primary"
          >
            <Plus className="size-3.5" strokeWidth={1.75} />
            New task
          </button>
        </div>
      ) : (
        <div className="divide-y divide-[var(--border-subtle)] border-t border-border-subtle">
          {visibleEvents.map((ev) => {
            const win = formatEventWindow(ev.start, ev.end);
            const subtitle = [
              ev.location,
              ev.attendees.length > 0
                ? `${ev.attendees.length} attendee${ev.attendees.length === 1 ? "" : "s"}`
                : null,
              ev.calendar,
            ]
              .filter(Boolean)
              .join(" · ");

            return (
              <div
                key={`cal-${ev.id}`}
                className="flex items-start gap-4 py-3 text-xs"
              >
                <div className="w-[104px] shrink-0 font-mono text-[11px] tabular-nums text-muted">
                  <div className="text-secondary">{win.when}</div>
                  {win.range && <div>{win.range}</div>}
                </div>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13px] font-medium text-primary">
                    {ev.title}
                  </div>
                  {subtitle && (
                    <div className="mt-0.5 truncate text-[11.5px] text-muted">
                      {subtitle}
                    </div>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-1.5 pt-0.5 text-[11px] text-muted">
                  <span>Calendar</span>
                  {ev.isMock && (
                    <span className="rounded border border-border-subtle px-1 py-0.5 font-mono text-[10px] leading-none text-muted">
                      Mock
                    </span>
                  )}
                </div>
              </div>
            );
          })}

          {scheduledJobs.map((job) => {
            const isRunning = runningJobId === job.id;
            return (
              <div
                key={job.id}
                className="group flex items-start gap-4 py-3 text-xs"
              >
                <div className="w-[104px] shrink-0 font-mono text-[11px] tabular-nums text-muted">
                  {job.cron}
                </div>
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13px] font-medium text-primary">
                    {job.label}
                  </div>
                  <div className="mt-0.5 truncate text-[11.5px] text-muted">
                    <span className="font-mono text-secondary">@{job.agentId}</span>
                    {job.lastSummary ? ` · ${job.lastSummary}` : " · Scheduled job"}
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-2 pt-0.5">
                  <button
                    type="button"
                    disabled={isRunning}
                    onClick={() => void handleRunJobNow(job.id)}
                    className="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium text-secondary opacity-0 transition-opacity hover:bg-surface-elevated hover:text-primary focus-visible:opacity-100 group-hover:opacity-100 disabled:opacity-50"
                  >
                    <Play className="size-3 text-mint" strokeWidth={1.75} />
                    {isRunning ? "Running…" : "Run"}
                  </button>
                  <span className="text-[11px] text-muted">Schedule</span>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
