import { useEffect, useState } from "react";
import { ChevronRight, Shield } from "lucide-react";
import { Button, Select, Switch } from "../../../components/ui";
import type { BudgetLimitAction } from "../../../types";
import { type SettingsModel } from "../hooks/useSettings";

const DAY_OPTIONS = Array.from({ length: 28 }, (_, index) => {
  const day = String(index + 1);
  return { value: day, label: `Day ${day}` };
});

const LIMIT_ACTION_OPTIONS: Array<{ value: BudgetLimitAction; label: string }> = [
  { value: "warn", label: "Warn only" },
  { value: "downgrade_triage", label: "Downgrade to triage" },
  { value: "block_cloud", label: "Block cloud calls" },
];

export function BudgetGuardCard({ model }: { model: SettingsModel }) {
  const { providersStatus, savingBudgetGuard, handleUpdateBudgetGuard } = model;
  const budget = providersStatus?.budget;
  const [expanded, setExpanded] = useState(false);
  const [billingCycleDay, setBillingCycleDay] = useState("1");
  const [downgradeAt, setDowngradeAt] = useState("75");
  const [pauseAt, setPauseAt] = useState("90");
  const [onLimit, setOnLimit] = useState<BudgetLimitAction>("downgrade_triage");

  useEffect(() => {
    if (!budget) return;
    setBillingCycleDay(String(budget.billingCycleDay));
    setDowngradeAt(String(budget.downgradeAtPercent));
    setPauseAt(String(budget.pauseBackgroundAtPercent));
    setOnLimit(budget.onLimitReached);
  }, [budget]);

  if (!budget) return null;

  const downgradeNum = Number(downgradeAt);
  const pauseNum = Number(pauseAt);
  const invalid =
    !Number.isInteger(downgradeNum) ||
    downgradeNum < 1 ||
    downgradeNum > 99 ||
    !Number.isInteger(pauseNum) ||
    pauseNum < downgradeNum ||
    pauseNum > 100;

  return (
    <section className="rounded-xl border border-border-subtle bg-surface p-4">
      <div className="flex items-center justify-between gap-3">
        <button
          type="button"
          onClick={() => setExpanded((value) => !value)}
          aria-expanded={expanded}
          className="flex min-w-0 flex-1 items-center gap-2 text-left"
        >
          <Shield className="h-4 w-4 shrink-0 text-mint" strokeWidth={1.75} />
          <div className="min-w-0">
            <div className="truncate text-sm font-medium text-primary">Budget Guard</div>
            <div className="truncate font-mono text-[11px] tabular-nums text-muted">
              Resets day {budget.billingCycleDay} · Downgrade {budget.downgradeAtPercent}% · Pause {budget.pauseBackgroundAtPercent}%
            </div>
          </div>
          <ChevronRight
            className={`ml-auto h-3.5 w-3.5 shrink-0 text-muted transition-transform ${expanded ? "rotate-90" : ""}`}
            strokeWidth={1.75}
          />
        </button>
        <Switch
          checked={budget.enabled}
          disabled={savingBudgetGuard}
          label="Enable Budget Guard"
          hideLabel
          onChange={(next) => void handleUpdateBudgetGuard({ enabled: next })}
        />
      </div>

      {expanded && (
        <form
          className="mt-4 space-y-4 border-t border-border-subtle pt-4"
          onSubmit={(event) => {
            event.preventDefault();
            if (invalid) return;
            void handleUpdateBudgetGuard({
              billingCycleDay: Number(billingCycleDay),
              downgradeAtPercent: downgradeNum,
              pauseBackgroundAtPercent: pauseNum,
              onLimitReached: onLimit,
            });
          }}
        >
          <div className="grid gap-3 sm:grid-cols-2">
            <div className="space-y-1">
              <label className="text-xs text-secondary">Billing cycle resets on day</label>
              <Select
                ariaLabel="Billing cycle resets on day"
                value={billingCycleDay}
                disabled={savingBudgetGuard}
                onChange={setBillingCycleDay}
                options={DAY_OPTIONS}
              />
            </div>

            <div className="space-y-1">
              <label className="text-xs text-secondary">When 100% cap is reached</label>
              <Select
                ariaLabel="When 100% cap is reached"
                value={onLimit}
                disabled={savingBudgetGuard}
                onChange={(value) => setOnLimit(value as BudgetLimitAction)}
                options={LIMIT_ACTION_OPTIONS}
              />
            </div>

            <label className="space-y-1 text-xs text-secondary">
              <span>Auto-downgrade planning at (%)</span>
              <input
                type="text"
                inputMode="numeric"
                value={downgradeAt}
                onChange={(event) => setDowngradeAt(event.target.value.replace(/[^0-9]/g, ""))}
                className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs tabular-nums text-primary outline-none focus:border-border-strong"
              />
            </label>

            <label className="space-y-1 text-xs text-secondary">
              <span>Pause background jobs at (%)</span>
              <input
                type="text"
                inputMode="numeric"
                value={pauseAt}
                onChange={(event) => setPauseAt(event.target.value.replace(/[^0-9]/g, ""))}
                className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs tabular-nums text-primary outline-none focus:border-border-strong"
              />
            </label>
          </div>

          {invalid && (
            <p role="alert" className="text-xs text-danger">
              Use 1–99% for downgrade and at least that value (up to 100%) for pause.
            </p>
          )}

          <div className="flex items-center justify-end gap-2">
            <Button type="submit" variant="secondary" disabled={savingBudgetGuard || invalid}>
              {savingBudgetGuard ? "Saving…" : "Save rules"}
            </Button>
          </div>
        </form>
      )}
    </section>
  );
}
