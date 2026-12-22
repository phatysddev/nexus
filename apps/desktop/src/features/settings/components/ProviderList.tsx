import { ChevronRight } from "lucide-react";
import { formatUsd } from "../../../lib/format";
import { type SettingsModel } from "../hooks/useSettings";

export function ProviderList({ model }: { model: SettingsModel }) {
  const { providersStatus, budget, ollamaModels, testResults, openProviderConfig } = model;
  const downgradeAt = providersStatus?.budget.downgradeAtPercent ?? 75;
  const pauseAt = providersStatus?.budget.pauseBackgroundAtPercent ?? 90;

  return (
    <section>
      <h2 className="mb-2 text-xs font-medium text-muted">Providers</h2>
      <div className="divide-y divide-border-subtle border-t border-border-subtle">
        {(providersStatus?.providers ?? []).map((provider) => {
          const local = provider.id === "ollama";
          const offline =
            local &&
            (testResults[provider.id]?.ok === false || ollamaModels?.available === false);
          const connected = provider.enabled && (local ? !offline : provider.connected);
          const statusDot = connected
            ? "bg-mint"
            : offline
              ? "bg-amber"
              : "bg-muted";
          const statusLabel = connected
            ? "Connected"
            : offline
              ? "Offline"
              : "Not configured";

          const usage = budget.find((item) => item.provider === provider.id);
          const spent = usage?.spentUsd ?? 0;
          const cap = usage?.capUsd ?? provider.monthlyCapUsd ?? null;
          const hasCap = cap !== null && cap > 0;
          const rawPercent = hasCap ? (spent / cap) * 100 : 0;
          const percent = Math.min(100, Math.max(0, rawPercent));
          const barClass =
            rawPercent >= pauseAt
              ? "bg-danger"
              : rawPercent >= downgradeAt
                ? "bg-amber"
                : "bg-mint";
          const modelCount = provider.models.length;
          const modelText = `${modelCount} ${modelCount === 1 ? "model" : "models"}`;

          return (
            <button
              key={provider.id}
              type="button"
              onClick={() => openProviderConfig(provider)}
              className="group -mx-3 flex w-[calc(100%+1.5rem)] cursor-pointer items-center justify-between gap-4 rounded-lg px-3 py-3.5 text-left transition-colors hover:bg-surface/40"
            >
              <div className="min-w-0 flex-1 space-y-1">
                <div className="flex min-w-0 items-center gap-2">
                  <span className="truncate text-[13.5px] font-medium text-primary">
                    {provider.label}
                  </span>
                  <span className="inline-flex shrink-0 items-center gap-1.5 text-xs text-muted">
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${statusDot}`}
                      aria-hidden="true"
                    />
                    <span>{statusLabel}</span>
                  </span>
                </div>

                <div className="flex min-w-0 items-center gap-2 font-mono text-[12.5px] tabular-nums text-muted">
                  {local ? (
                    <span className="truncate">
                      Local · {modelText} · $0/mo
                    </span>
                  ) : (
                    <>
                      <span className="truncate">
                        {provider.maskedKey ?? "No key"} · {modelText} ·{" "}
                        {formatUsd(spent)} / {hasCap ? formatUsd(cap) : "No limit"}
                      </span>
                      {hasCap && (
                        <span
                          className="h-[3px] w-14 shrink-0 overflow-hidden rounded-full bg-surface-recessed"
                          aria-hidden="true"
                        >
                          <span
                            className={`block h-full rounded-full transition-all ${barClass}`}
                            style={{ width: `${percent}%` }}
                          />
                        </span>
                      )}
                    </>
                  )}
                </div>
              </div>

              <span className="flex shrink-0 items-center gap-1 text-xs text-muted transition-colors group-hover:text-secondary">
                <span>Manage</span>
                <ChevronRight className="h-3.5 w-3.5" strokeWidth={1.75} />
              </span>
            </button>
          );
        })}
      </div>
    </section>
  );
}
