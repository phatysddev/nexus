import { formatUsd } from "../../../lib/format";
import { type OverviewModel } from "../hooks/useOverview";

export function MetricsStrip({ model }: { model: OverviewModel }) {
  const {
    effectiveTasksToday,
    effectiveAgentsWorking,
    effectivePending,
    monthSpendUsd,
    onOpenTasks,
    onOpenAgents,
    onOpenApprovals,
    onOpenSettings,
  } = model;

  const metrics = [
    {
      label: "Tasks today",
      value: String(effectiveTasksToday),
      tone: "text-primary",
      onClick: onOpenTasks,
    },
    {
      label: "Active agents",
      value: String(effectiveAgentsWorking),
      tone: "text-primary",
      onClick: onOpenAgents,
    },
    {
      label: "Pending approvals",
      value: String(effectivePending),
      tone: effectivePending > 0 ? "text-amber" : "text-primary",
      onClick: () => onOpenApprovals(),
    },
    {
      label: "Month spend",
      value: formatUsd(monthSpendUsd),
      tone: "text-primary",
      onClick: () => onOpenSettings("models"),
    },
  ];

  return (
    <section
      aria-label="Workspace metrics"
      className="grid grid-cols-2 border-y border-border-subtle py-4 sm:grid-cols-4 sm:divide-x sm:divide-[var(--border-subtle)]"
    >
      {metrics.map((metric, idx) => (
        <button
          key={metric.label}
          type="button"
          onClick={metric.onClick}
          className={`group flex flex-col items-start gap-1 py-1 text-left transition-colors hover:opacity-80 ${
            idx > 0 ? "sm:pl-5" : ""
          } ${idx < metrics.length - 1 ? "sm:pr-5" : ""}`}
        >
          <span className="text-[12px] text-muted">{metric.label}</span>
          <span className={`font-mono text-[22px] font-semibold tracking-tight tabular-nums ${metric.tone}`}>
            {metric.value}
          </span>
        </button>
      ))}
    </section>
  );
}
