import { StatusPill } from "../../../components/ui";
import { formatUsd } from "../../../lib/format";
import { type SettingsModel } from "../hooks/useSettings";

export function ProviderList({ model }: { model: SettingsModel }) {
  const { providersStatus, budget, ollamaModels, testResults, openProviderConfig } = model;
  const downgradeAt = providersStatus?.budget.downgradeAtPercent ?? 75;
  const pauseAt = providersStatus?.budget.pauseBackgroundAtPercent ?? 90;

  return (
    <section className="space-y-3">
      <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">Providers</h2>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        {(providersStatus?.providers ?? []).map((provider) => {
          const local = provider.id === "ollama";
          const offline = local && (testResults[provider.id]?.ok === false || ollamaModels?.available === false);
          const connected = provider.enabled && (local ? !offline : provider.connected);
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

          return (
            <div
              key={provider.id}
              className="group min-w-0 rounded-xl border border-border-subtle bg-surface p-4"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
                  <span className="text-sm font-medium text-primary" title={provider.label}>
                    {provider.label}
                  </span>
                  <StatusPill
                    dot
                    tone={connected ? "mint" : offline ? "amber" : "neutral"}
                    label={connected ? "Connected" : offline ? "Offline" : "Not configured"}
                    className="shrink-0"
                  />
                </div>
                <button
                  type="button"
                  onClick={() => openProviderConfig(provider)}
                  className="shrink-0 rounded-lg border border-border-strong px-2.5 py-1.5 text-xs text-primary transition-colors hover:bg-surface-elevated"
                >
                  Configure
                </button>
              </div>

              <div className="mt-4 truncate font-mono text-xs text-secondary">
                {local
                  ? "Local · No key required"
                  : provider.maskedKey
                    ? `${provider.maskedKey} · ${provider.keySource ?? ""}`
                    : "No API key configured"}
              </div>
              <div className="mt-2 text-[11px] text-muted" title={provider.models.map(({ id }) => id).join("\n") || undefined}>
                {provider.models.length} {provider.models.length === 1 ? "model" : "models"}
              </div>

              <div className="mt-4 flex items-center justify-between gap-2 text-xs">
                {local ? (
                  <span className="font-mono tabular-nums text-secondary">Local · $0/mo</span>
                ) : hasCap ? (
                  <>
                    <span className="truncate font-mono tabular-nums text-secondary">
                      {formatUsd(spent)} / {formatUsd(cap)} · {Math.round(rawPercent)}%
                    </span>
                    <button
                      type="button"
                      onClick={() => openProviderConfig(provider, { focusBudget: true })}
                      className="shrink-0 text-[11px] text-muted opacity-0 transition-opacity hover:text-primary focus-visible:opacity-100 group-hover:opacity-100"
                    >
                      Edit
                    </button>
                  </>
                ) : (
                  <>
                    <span className="truncate font-mono tabular-nums text-secondary">
                      {formatUsd(spent)} spent · <span className="font-sans text-muted">No limit</span>
                    </span>
                    <button
                      type="button"
                      onClick={() => openProviderConfig(provider, { focusBudget: true })}
                      className="shrink-0 text-[11px] font-medium text-mint hover:underline"
                    >
                      Set budget
                    </button>
                  </>
                )}
              </div>

              {!local && hasCap && (
                <div className="mt-2 h-1 overflow-hidden rounded-full bg-canvas">
                  <div className={`h-full rounded-full transition-all ${barClass}`} style={{ width: `${percent}%` }} />
                </div>
              )}
            </div>
          );
        })}
      </div>
    </section>
  );
}
