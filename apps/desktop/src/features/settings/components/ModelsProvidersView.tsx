import { type SettingsModel } from "../hooks/useSettings";
import { AdvancedModelControls } from "./AdvancedModelControls";
import { AutoRoutingCard } from "./AutoRoutingCard";
import { BudgetGuardCard } from "./BudgetGuardCard";
import { ModelRoutingCard } from "./ModelRoutingCard";
import { ProviderConfigureDrawer } from "./ProviderConfigureDrawer";
import { ProviderList } from "./ProviderList";

export function ModelsProvidersView({ model }: { model: SettingsModel }) {
  const { providersStatus, inTauri, handleOpenConfigFolder } = model;
  return (
    <div className="space-y-5">
      <ProviderList model={model} />
      <BudgetGuardCard model={model} />
      <ModelRoutingCard model={model} />
      <details className="rounded-xl border border-border-subtle bg-surface p-4">
        <summary className="cursor-pointer text-sm font-medium text-primary">Advanced routing & guardrails</summary>
        <div className="mt-4 space-y-4"><AdvancedModelControls model={model} /><AutoRoutingCard model={model} /></div>
      </details>
      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-3 text-xs text-muted">
        <span>{providersStatus?.authExists ? (providersStatus.authPermissionsOk ? "● auth.json · 0600 OK" : "● auth.json · Check permissions") : "● auth.json · Not created"}</span>
        <button type="button" disabled={!inTauri} onClick={() => void handleOpenConfigFolder()} className="text-secondary hover:text-primary disabled:opacity-50">Open config folder</button>
      </div>
      <ProviderConfigureDrawer model={model} />
    </div>
  );
}
