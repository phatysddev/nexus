import { Card } from "../../../components/ui";
import { type OverviewModel } from "../hooks/useOverview";

export function KpiCards({ model }: { model: OverviewModel }) {
  const {
    onOpenApprovals, effectivePending, effectiveAgentsWorking,
    effectiveTasksToday,
  } = model;
  return (
    <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
      <Card variant="metric">
        <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          Tasks today
        </div>
        <div className="mt-2 text-2xl font-semibold tracking-tight text-primary tabular-nums">
          {effectiveTasksToday}
        </div>
        <div className="mt-1 text-xs text-secondary">
          Proactive cron runs logged in SQLite
        </div>
      </Card>

      <Card variant="metric">
        <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          Agents working
        </div>
        <div className="mt-2 text-2xl font-semibold tracking-tight text-primary tabular-nums">
          {effectiveAgentsWorking}
        </div>
        <div className="mt-1 text-xs text-secondary">
          Active agents ready in ~/.config/nexus/agents
        </div>
      </Card>

      <button
        type="button"
        onClick={() => onOpenApprovals()}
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
  );
}
