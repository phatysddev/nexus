import type { BudgetLevel, BudgetStatus } from "../lib/nexus";

interface BudgetGaugeProps {
  statuses: BudgetStatus[];
  loading?: boolean;
  onRefresh: () => void;
}

const PROVIDER_LABELS: Record<string, string> = {
  openai: "OpenAI",
  gemini: "Gemini AI Studio",
};

const LEVEL_STYLES: Record<
  BudgetLevel,
  { badge: string; bar: string; label: string }
> = {
  normal: {
    badge: "bg-emerald-500/15 text-emerald-300 border-emerald-500/30",
    bar: "bg-emerald-500",
    label: "Normal",
  },
  downgrade: {
    badge: "bg-amber-500/15 text-amber-300 border-amber-500/30",
    bar: "bg-amber-500",
    label: "Downgrade (75%+)",
  },
  pause: {
    badge: "bg-orange-500/15 text-orange-300 border-orange-500/30",
    bar: "bg-orange-500",
    label: "Paused (90%+)",
  },
  exhausted: {
    badge: "bg-rose-500/15 text-rose-300 border-rose-500/30",
    bar: "bg-rose-500",
    label: "Exhausted",
  },
};

function formatUsd(amount: number): string {
  return amount < 0.01 && amount > 0 ? `$${amount.toFixed(4)}` : `$${amount.toFixed(2)}`;
}

export function BudgetGauge({ statuses, loading, onRefresh }: BudgetGaugeProps) {
  const month = statuses[0]?.month;

  return (
    <section className="rounded-xl border border-neutral-800 bg-neutral-900/70 p-3.5">
      <div className="mb-3 flex items-center justify-between">
        <div>
          <h2 className="text-xs font-semibold uppercase tracking-wider text-neutral-400">
            Monthly Budget
          </h2>
          {month && <p className="text-[11px] text-neutral-500">{month} (UTC)</p>}
        </div>
        <button
          type="button"
          onClick={onRefresh}
          disabled={loading}
          className="rounded-md border border-neutral-800 bg-neutral-900 px-2 py-1 text-[11px] text-neutral-300 transition hover:border-neutral-700 hover:bg-neutral-800 disabled:opacity-50"
        >
          {loading ? "…" : "Refresh"}
        </button>
      </div>

      {statuses.length === 0 ? (
        <p className="text-xs text-neutral-500">No budget telemetry yet.</p>
      ) : (
        <div className="space-y-3">
          {statuses.map((s) => {
            const style = LEVEL_STYLES[s.level];
            const pct = Math.min(100, Math.max(0, s.fraction * 100));
            const label = PROVIDER_LABELS[s.provider] ?? s.provider;

            return (
              <div key={s.provider} className="space-y-1.5">
                <div className="flex items-center justify-between gap-2 text-xs">
                  <span className="font-medium text-neutral-200">{label}</span>
                  <span
                    className={`rounded-full border px-1.5 py-0.5 text-[10px] font-medium ${style.badge}`}
                  >
                    {style.label}
                  </span>
                </div>

                <div className="h-2 w-full overflow-hidden rounded-full bg-neutral-800">
                  <div
                    className={`h-full rounded-full transition-all duration-300 ${style.bar}`}
                    style={{ width: `${pct}%` }}
                  />
                </div>

                <div className="flex items-center justify-between text-[11px] text-neutral-400">
                  <span className="tabular-nums">
                    {formatUsd(s.spentUsd)}
                    {s.capUsd !== null ? ` / $${s.capUsd.toFixed(0)}` : " (uncapped)"}
                  </span>
                  {s.capUsd !== null && (
                    <span className="tabular-nums text-neutral-500">
                      {pct.toFixed(1)}%
                    </span>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
