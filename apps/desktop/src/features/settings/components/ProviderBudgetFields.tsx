import type { RefObject } from "react";
import { formatUsd } from "../../../lib/format";

const BUDGET_PRESETS = [10, 25, 50, 100] as const;

export function ProviderBudgetFields({
  inputRef,
  hasCap,
  setHasCap,
  monthlyBudget,
  setMonthlyBudget,
  currentSpend,
  parsedBudget,
}: {
  inputRef: RefObject<HTMLInputElement | null>;
  hasCap: boolean;
  setHasCap: (value: boolean) => void;
  monthlyBudget: string;
  setMonthlyBudget: (value: string) => void;
  currentSpend: number;
  parsedBudget: number;
}) {
  const validPreviewCap =
    hasCap && Number.isFinite(parsedBudget) && parsedBudget > 0 ? parsedBudget : null;
  const previewPercent = validPreviewCap
    ? Math.round((currentSpend / validPreviewCap) * 100)
    : 0;

  return (
    <div className="space-y-2.5 py-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="text-[13.5px] font-medium text-primary">
            Monthly budget
          </div>
          <p className="mt-0.5 font-mono text-xs tabular-nums text-muted">
            {validPreviewCap
              ? `${formatUsd(currentSpend)} / ${formatUsd(validPreviewCap)} · ${previewPercent}%`
              : hasCap
                ? `${formatUsd(currentSpend)} spent this cycle`
                : `${formatUsd(currentSpend)} spent this cycle · No cap`}
          </p>
        </div>

        <div
          role="group"
          aria-label="Monthly budget mode"
          className="inline-flex shrink-0 rounded-lg border border-border-subtle bg-surface-recessed p-0.5 text-xs"
        >
          <button
            type="button"
            aria-pressed={!hasCap}
            onClick={() => setHasCap(false)}
            className={`rounded-md px-2.5 py-1 transition-colors ${
              !hasCap
                ? "bg-surface-elevated font-medium text-primary"
                : "text-muted hover:text-secondary"
            }`}
          >
            No limit
          </button>
          <button
            type="button"
            aria-pressed={hasCap}
            onClick={() => {
              setHasCap(true);
              requestAnimationFrame(() => inputRef.current?.focus());
            }}
            className={`rounded-md px-2.5 py-1 transition-colors ${
              hasCap
                ? "bg-surface-elevated font-medium text-primary"
                : "text-muted hover:text-secondary"
            }`}
          >
            Monthly cap
          </button>
        </div>
      </div>

      {hasCap && (
        <div className="flex flex-wrap items-center gap-2 pt-0.5">
          <div className="flex h-8 w-[160px] items-center rounded-lg border border-border-subtle bg-surface-recessed px-2.5 focus-within:border-border-strong">
            <span className="font-mono text-xs text-muted">$</span>
            <input
              ref={inputRef}
              type="text"
              inputMode="decimal"
              aria-label="Monthly budget cap in USD"
              value={monthlyBudget}
              onChange={(e) => setMonthlyBudget(e.target.value.replace(/[^0-9.]/g, ""))}
              placeholder="25.00"
              className="h-full min-w-0 flex-1 bg-transparent pl-1.5 font-mono text-xs tabular-nums text-primary placeholder:text-muted outline-none"
            />
            <span className="font-mono text-[11px] text-muted">USD</span>
          </div>

          <div className="flex flex-wrap items-center gap-1">
            {BUDGET_PRESETS.map((preset) => {
              const active = monthlyBudget.trim() === String(preset);
              return (
                <button
                  key={preset}
                  type="button"
                  onClick={() => setMonthlyBudget(String(preset))}
                  className={`rounded-md px-2 py-1 font-mono text-xs tabular-nums transition-colors ${
                    active
                      ? "bg-mint-bg font-medium text-mint"
                      : "text-muted hover:bg-surface-elevated/60 hover:text-primary"
                  }`}
                >
                  ${preset}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
