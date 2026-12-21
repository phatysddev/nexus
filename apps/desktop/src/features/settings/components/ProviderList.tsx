import { StatusPill } from "../../../components/ui";
import { formatUsd } from "../../../lib/format";
import { type SettingsModel } from "../hooks/useSettings";

export function ProviderList({ model }: { model: SettingsModel }) {
  const { providersStatus, budget, ollamaModels, testResults, setConfiguringProvider } = model;
  return (
    <section className="space-y-3">
      <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">Providers</h2>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        {(providersStatus?.providers ?? []).map((provider) => {
          const local = provider.id === "ollama";
          const offline = local && (testResults[provider.id]?.ok === false || ollamaModels?.available === false);
          const connected = provider.enabled && (local ? !offline : provider.connected);
          const usage = budget.find((item) => item.provider === provider.id);
          const percent = usage && usage.capUsd != null && usage.capUsd > 0 ? Math.min(100, Math.max(0, usage.spentUsd / usage.capUsd * 100)) : 0;
          return (
            <div key={provider.id} className="min-w-0 rounded-xl border border-border-subtle bg-surface p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2"><span className="text-sm font-medium text-primary">{provider.label}</span><StatusPill dot tone={connected ? "mint" : offline ? "amber" : "neutral"} label={connected ? "Connected" : offline ? "Offline" : "Not configured"} /></div>
                <button type="button" onClick={() => setConfiguringProvider(provider)} className="rounded-lg border border-border-strong px-2.5 py-1.5 text-xs text-primary hover:bg-surface-elevated">Configure</button>
              </div>
              <div className="mt-4 truncate font-mono text-xs text-secondary">{local ? "Local · No key required" : provider.maskedKey ? `${provider.maskedKey} · ${provider.keySource ?? ""}` : "No API key configured"}</div>
              <div className="mt-2 text-[11px] text-muted">{provider.models.length} models</div>
              <div className="mt-4 text-xs text-secondary">{local ? "Local · $0/mo" : usage ? `${formatUsd(usage.spentUsd)} / ${usage.capUsd != null ? formatUsd(usage.capUsd) : "No cap"} · ${Math.round(percent)}%` : "No budget data"}</div>
              {!local && <div className="mt-2 h-1 overflow-hidden rounded-full bg-canvas"><div className="h-full rounded-full bg-mint" style={{ width: `${percent}%` }} /></div>}
            </div>
          );
        })}
      </div>
    </section>
  );
}
