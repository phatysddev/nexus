import { RefreshCw } from "lucide-react";
import { type SettingsModel } from "../hooks/useSettings";
import { AdvancedRoutingSection } from "./AdvancedRoutingSection";
import { BudgetGuardCard } from "./BudgetGuardCard";
import { ModelRoutingCard } from "./ModelRoutingCard";
import { ProviderDetailView } from "./ProviderDetailView";
import { ProviderList } from "./ProviderList";

export function ModelsProvidersView({ model }: { model: SettingsModel }) {
  const {
    providersStatus,
    inTauri,
    onSelectSection,
    onRefreshTelemetry,
    handleOpenConfigFolder,
    configuringProvider,
  } = model;

  if (configuringProvider) {
    return <ProviderDetailView model={model} />;
  }

  const localOnly = Boolean(
    providersStatus?.privacy.localOnlyRequests ||
      providersStatus?.privacy.cloudModelUsage === false,
  );

  return (
    <div className="pb-6">
      <header className="mb-8 flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-0">
          <h1 className="text-[22px] font-semibold tracking-tight text-primary">
            Models &amp; Providers
          </h1>
          <p className="mt-1 text-[13px] text-secondary">
            Connect providers, manage model catalogs, and set defaults.
          </p>
        </div>

        <div className="flex shrink-0 items-center gap-3 pt-1">
          <button
            type="button"
            onClick={() => onSelectSection("privacy")}
            className="inline-flex items-center gap-1.5 text-xs text-secondary transition-colors hover:text-primary"
          >
            <span
              className="h-1.5 w-1.5 rounded-full bg-mint"
              aria-hidden="true"
            />
            <span>{localOnly ? "Local-only" : "Cloud + Local"}</span>
          </button>
          <button
            type="button"
            onClick={() => void onRefreshTelemetry()}
            aria-label="Refresh providers"
            title="Refresh providers"
            className="rounded-lg p-1.5 text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary"
          >
            <RefreshCw className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>
      </header>

      <ProviderList model={model} />
      <ModelRoutingCard model={model} />

      <section className="mt-8">
        <h2 className="mb-2 text-xs font-medium text-muted">
          Guardrails &amp; routing
        </h2>
        <div className="divide-y divide-border-subtle border-t border-border-subtle">
          <BudgetGuardCard model={model} />
          <AdvancedRoutingSection model={model} />
        </div>
      </section>

      <footer className="mt-8 flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-4 text-xs text-muted">
        <span className="inline-flex items-center gap-1.5 font-mono">
          <span
            className={`h-1.5 w-1.5 rounded-full ${
              providersStatus?.authExists
                ? providersStatus.authPermissionsOk
                  ? "bg-mint"
                  : "bg-amber"
                : "bg-muted"
            }`}
            aria-hidden="true"
          />
          <span>
            {providersStatus?.authExists
              ? providersStatus.authPermissionsOk
                ? "auth.json · 0600"
                : "auth.json · Check permissions"
              : "auth.json · Not created"}
          </span>
        </span>
        <button
          type="button"
          disabled={!inTauri}
          onClick={() => void handleOpenConfigFolder()}
          className="text-secondary transition-colors hover:text-primary disabled:opacity-50"
        >
          Open config folder
        </button>
      </footer>
    </div>
  );
}
