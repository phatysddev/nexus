import { useEffect, useState } from "react";
import { ChevronRight } from "lucide-react";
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
    <div>
      <div className="flex items-center justify-between gap-4 py-3.5">
        <button
          type="button"
          onClick={() => setExpanded((value) => !value)}
          aria-expanded={expanded}
          className="group flex min-w-0 flex-1 items-center justify-between gap-4 text-left"
        >
          <div className="min-w-0">
            <div className="text-[13.5px] font-medium text-primary">
              Budget guard
            </div>
            <div className="mt-0.5 truncate font-mono text-xs tabular-nums text-muted">
              Resets day {budget.billingCycleDay} · Downgrade {budget.downgradeAtPercent}% · Pause{" "}
              {budget.pauseBackgroundAtPercent}%
            </div>
          </div>
          <span className="flex shrink-0 items-center gap-1 text-xs text-muted transition-colors group-hover:text-secondary">
            <span>Edit</span>
            <ChevronRight
              className={`h-3.5 w-3.5 transition-transform ${expanded ? "rotate-90" : ""}`}
              strokeWidth={1.75}
            />
          </span>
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
          className="border-t border-border-subtle/60 pb-4 pl-4"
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
          <div className="divide-y divide-border-subtle">
            <div className="flex items-center justify-between gap-4 py-3">
              <span className="text-[13px] text-secondary">Billing cycle day</span>
              <Select
                ariaLabel="Billing cycle resets on day"
                size="sm"
                align="right"
                value={billingCycleDay}
                disabled={savingBudgetGuard}
                onChange={setBillingCycleDay}
                options={DAY_OPTIONS}
                className="w-[140px]"
              />
            </div>

            <div className="flex items-center justify-between gap-4 py-3">
              <label htmlFor="budget-downgrade" className="text-[13px] text-secondary">
                Auto-downgrade %
              </label>
              <input
                id="budget-downgrade"
                type="text"
                inputMode="numeric"
                value={downgradeAt}
                onChange={(event) => setDowngradeAt(event.target.value.replace(/[^0-9]/g, ""))}
                className="h-8 w-[140px] rounded-lg border border-border-subtle bg-surface-recessed px-3 text-right font-mono text-xs tabular-nums text-primary outline-none focus:border-border-strong"
              />
            </div>

            <div className="flex items-center justify-between gap-4 py-3">
              <label htmlFor="budget-pause" className="text-[13px] text-secondary">
                Pause background %
              </label>
              <input
                id="budget-pause"
                type="text"
                inputMode="numeric"
                value={pauseAt}
                onChange={(event) => setPauseAt(event.target.value.replace(/[^0-9]/g, ""))}
                className="h-8 w-[140px] rounded-lg border border-border-subtle bg-surface-recessed px-3 text-right font-mono text-xs tabular-nums text-primary outline-none focus:border-border-strong"
              />
            </div>

            <div className="flex items-center justify-between gap-4 py-3">
              <span className="text-[13px] text-secondary">When 100% reached</span>
              <Select
                ariaLabel="When 100% cap is reached"
                size="sm"
                align="right"
                value={onLimit}
                disabled={savingBudgetGuard}
                onChange={(value) => setOnLimit(value as BudgetLimitAction)}
                options={LIMIT_ACTION_OPTIONS}
                className="w-[180px]"
              />
            </div>
          </div>

          {invalid && (
            <p role="alert" className="mt-2 text-xs text-danger">
              Use 1–99% for downgrade and at least that value (up to 100%) for pause.
            </p>
          )}

          <div className="mt-3 flex items-center justify-end gap-2">
            <Button type="submit" variant="secondary" disabled={savingBudgetGuard || invalid}>
              {savingBudgetGuard ? "Saving…" : "Save rules"}
            </Button>
          </div>
        </form>
      )}
    </div>
  );
}
