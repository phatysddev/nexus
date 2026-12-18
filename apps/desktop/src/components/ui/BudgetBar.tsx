import type { BudgetLevel } from "../../lib/nexus";

interface BudgetBarProps {
  provider: string;
  spentUsd: number;
  capUsd: number | null;
  level?: BudgetLevel;
  className?: string;
}

const LEVEL_STYLES: Record<
  BudgetLevel,
  { bar: string; text: string; label: string }
> = {
  normal: {
    bar: "bg-mint",
    text: "text-mint",
    label: "Normal",
  },
  downgrade: {
    bar: "bg-amber",
    text: "text-amber",
    label: "Downgrade (75%+)",
  },
  pause: {
    bar: "bg-amber",
    text: "text-amber",
    label: "Paused (90%+)",
  },
  exhausted: {
    bar: "bg-danger",
    text: "text-danger",
    label: "Exhausted",
  },
};

function formatUsd(amount: number): string {
  return amount > 0 && amount < 0.01
    ? `$${amount.toFixed(4)}`
    : `$${amount.toFixed(2)}`;
}

export function BudgetBar({
  provider,
  spentUsd,
  capUsd,
  level = "normal",
  className = "",
}: BudgetBarProps) {
  const ratio = capUsd && capUsd > 0 ? Math.min(1, Math.max(0, spentUsd / capUsd)) : 0;
  const pct = ratio * 100;
  const style = LEVEL_STYLES[level];

  return (
    <div className={`space-y-1.5 ${className}`}>
      <div className="flex items-center justify-between gap-2">
        <span className="text-[13px] font-medium text-primary">{provider}</span>
        <span className={`text-[11px] font-medium ${style.text}`}>
          {style.label}
        </span>
      </div>

      <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface-elevated">
        <div
          className={`h-full rounded-full transition-all duration-300 ${style.bar}`}
          style={{ width: `${pct}%` }}
        />
      </div>

      <div className="flex items-center justify-between text-[11px] text-secondary tabular-nums">
        <span>
          {formatUsd(spentUsd)}
          {capUsd !== null ? ` / $${capUsd.toFixed(0)}` : " (uncapped)"}
        </span>
        {capUsd !== null && <span className="text-muted">{pct.toFixed(0)}%</span>}
      </div>
    </div>
  );
}
