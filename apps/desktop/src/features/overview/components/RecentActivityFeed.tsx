import { Activity } from "lucide-react";
import { Card, StatusPill } from "../../../components/ui";
import { type OverviewModel } from "../hooks/useOverview";

export function RecentActivityFeed({ model }: { model: OverviewModel }) {
  const { summary } = model;
  return (
    <Card as="section" variant="compact">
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
    </Card>
  );
}
