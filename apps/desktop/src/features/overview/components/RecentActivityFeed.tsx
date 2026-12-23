import { formatRelativeTime } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import { type OverviewModel } from "../hooks/useOverview";

function activityMeta(rawStatus: string): { dot: string; label: string; text: string } {
  const s = rawStatus.trim().toLowerCase();
  if (s === "ok" || s === "done" || s === "completed" || s === "accepted" || s === "approved") {
    return { dot: "bg-mint", label: "Done", text: "text-muted" };
  }
  if (s === "failed" || s === "error") {
    return { dot: "bg-danger", label: "Failed", text: "text-danger" };
  }
  if (s === "pending" || s === "awaiting_approval") {
    return { dot: "bg-amber", label: "Pending", text: "text-amber" };
  }
  if (s === "requested") {
    return { dot: "bg-muted", label: "Requested", text: "text-muted" };
  }
  if (s === "denied" || s === "cancelled") {
    return { dot: "bg-muted", label: s === "denied" ? "Denied" : "Cancelled", text: "text-muted" };
  }
  if (s === "todo") {
    return { dot: "bg-muted", label: "To Do", text: "text-muted" };
  }
  return { dot: "bg-muted", label: rawStatus, text: "text-muted" };
}

export function RecentActivityFeed({ model }: { model: OverviewModel }) {
  const { summary } = model;
  const items = summary?.recentActivity ?? [];

  return (
    <section aria-label="Recent activity" className="space-y-2.5">
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-[13px] font-medium text-primary">Recent activity</h2>
      </div>

      {items.length === 0 ? (
        <div className="border-t border-border-subtle py-4 text-[13px] text-muted">
          No activity recorded yet. Start a chat or run a scheduled check to populate this feed.
        </div>
      ) : (
        <div className="divide-y divide-[var(--border-subtle)] border-t border-border-subtle">
          {items.map((act) => {
            const meta = activityMeta(act.status);
            return (
              <div
                key={act.id}
                className="flex items-start justify-between gap-4 py-3 text-xs"
              >
                <div className="flex min-w-0 items-start gap-2.5">
                  <span
                    aria-hidden
                    className={`mt-1.5 size-1.5 shrink-0 rounded-full ${meta.dot}`}
                  />
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-baseline gap-x-2">
                      <span className="text-[13px] font-medium text-primary">
                        {redactSecrets(act.title)}
                      </span>
                      <span className="font-mono text-[11px] text-muted">
                        @{redactSecrets(act.agentId)}
                      </span>
                    </div>
                    {act.detail && (
                      <p className="mt-0.5 truncate text-[11.5px] text-muted">
                        {redactSecrets(act.detail)}
                      </p>
                    )}
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-3 pt-0.5 text-[11px]">
                  <span className={`hidden sm:inline ${meta.text}`}>
                    {meta.label}
                  </span>
                  <time
                    className="font-mono tabular-nums text-muted"
                    title={new Date(act.ts * 1000).toLocaleString()}
                  >
                    {formatRelativeTime(act.ts)}
                  </time>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
