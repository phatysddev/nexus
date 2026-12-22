import type { RefObject } from "react";
import { formatUsd } from "../../../lib/format";

const BUDGET_PRESETS = [10, 25, 50, 100] as const;

export function ProviderBudgetFields({
  inputRef, hasCap, setHasCap, monthlyBudget, setMonthlyBudget, currentSpend, parsedBudget,
}: {
  inputRef: RefObject<HTMLInputElement | null>;
  hasCap: boolean;
  setHasCap: (value: boolean) => void;
  monthlyBudget: string;
  setMonthlyBudget: (value: string) => void;
  currentSpend: number;
  parsedBudget: number;
}) {
  const validPreviewCap = hasCap && Number.isFinite(parsedBudget) && parsedBudget > 0 ? parsedBudget : null;
  const previewPercent = validPreviewCap ? Math.round((currentSpend / validPreviewCap) * 100) : 0;
  return (
    <div className="space-y-2 rounded-lg border border-border-subtle bg-canvas p-3">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-primary">Monthly Budget</span>
        <div className="inline-flex rounded-lg border border-border-subtle bg-surface p-0.5 text-[11px]">
          <button
            type="button"
            onClick={() => setHasCap(false)}
            className={`rounded-md px-2.5 py-1 transition-colors ${!hasCap ? "bg-surface-elevated font-medium text-primary" : "text-muted hover:text-secondary"}`}
          >
            No limit
          </button>
          <button
            type="button"
            onClick={() => {
              setHasCap(true);
              requestAnimationFrame(() => inputRef.current?.focus());
            }}
            className={`rounded-md px-2.5 py-1 transition-colors ${hasCap ? "bg-surface-elevated font-medium text-primary" : "text-muted hover:text-secondary"}`}
          >
            Monthly cap
          </button>
        </div>
      </div>

      {hasCap ? (
        <div className="space-y-2">
          <div className="flex items-center rounded-lg border border-border-subtle bg-surface px-3 focus-within:border-border-strong">
            <span className="font-mono text-xs text-muted">$</span>
            <input
              ref={inputRef}
              type="text"
              inputMode="decimal"
              aria-label="Monthly budget cap in USD"
              value={monthlyBudget}
              onChange={(e) => setMonthlyBudget(e.target.value.replace(/[^0-9.]/g, ""))}
              placeholder="25.00"
              className="h-9 min-w-0 flex-1 bg-transparent pl-1.5 font-mono text-xs tabular-nums text-primary placeholder:text-muted outline-none"
            />
            <span className="font-mono text-[11px] text-muted">USD</span>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {BUDGET_PRESETS.map((preset) => (
              <button
                key={preset}
                type="button"
                onClick={() => setMonthlyBudget(String(preset))}
                className="rounded-md border border-border-subtle bg-surface px-2.5 py-1 font-mono text-[11px] tabular-nums text-secondary transition-colors hover:border-border-strong hover:text-primary"
              >
                ${preset}
              </button>
            ))}
          </div>
          <p className="font-mono text-[11px] tabular-nums text-muted">
            {validPreviewCap
              ? `${formatUsd(currentSpend)} / ${formatUsd(validPreviewCap)} · ${previewPercent}%`
              : `${formatUsd(currentSpend)} spent this cycle`}
          </p>
        </div>
      ) : (
        <p className="font-mono text-[11px] tabular-nums text-muted">
          {formatUsd(currentSpend)} spent this cycle · <span className="font-sans">Spending is tracked with no cap.</span>
        </p>
      )}
    </div>
  );
}
