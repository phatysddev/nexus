import { Select } from "../../../components/ui";
import type { SelectOption } from "../../../components/ui/Select";
import { catalogModels, groupedModelOptions } from "../../../lib/modelCatalog";
import type { ModelCapability } from "../../../types/settings";
import type { SettingsModel } from "../hooks/useSettings";

interface Props {
  model: SettingsModel;
  label: string;
  value: string | null | undefined;
  onChange: (value: string | null) => void;
  capability?: ModelCapability;
  providerId?: string;
  disabled?: boolean;
}

export function CatalogRoutingField({
  model, label, value, onChange, capability = "text", providerId, disabled,
}: Props) {
  const providers = model.providersStatus?.providers ?? [];
  const catalog = catalogModels(providers, providerId);
  const savedProvider = providers.find((provider) => value?.startsWith(`${provider.id}/`));
  const bareId = savedProvider && value ? value.slice(savedProvider.id.length + 1) : undefined;
  const inCatalog = savedProvider?.models.some(({ id }) => id === bareId);
  const orphan = Boolean(value && !inCatalog);
  const unavailable = Boolean(value && !catalog.some((entry) => entry.value === value));
  const target = providerId
    ? providers.find((provider) => provider.id === providerId)
    : savedProvider ?? providers.find((provider) => provider.enabled && provider.connected) ?? providers[0];

  const options: SelectOption[] = [
    { value: "", label: "None (unset)" },
    ...groupedModelOptions(catalog, capability),
  ];
  if (value && unavailable) {
    options.push({ value, label: value, badge: orphan ? "Not in catalog" : "Unavailable", disabled: true });
  }

  return (
    <div className="min-w-0 space-y-1.5">
      <div className="text-xs font-medium text-primary">{label}</div>
      <Select
        ariaLabel={label}
        mono
        value={value ?? (catalog.length ? "" : "no-models")}
        placeholder="No models configured"
        options={options}
        disabled={disabled || (!catalog.length && !value)}
        onChange={(next) => onChange(next || null)}
      />
      <div className="flex flex-wrap gap-x-3 text-[11px] text-secondary">
        {orphan && savedProvider && bareId && (
          <button type="button" className="hover:text-primary hover:underline"
            onClick={() => model.openProviderConfig(savedProvider, { modelId: bareId, capability })}>
            Add to catalog
          </button>
        )}
        {orphan && (
          <button type="button" className="hover:text-primary hover:underline"
            disabled={disabled} onClick={() => onChange(null)}>Clear</button>
        )}
        {!catalog.length && !orphan && target && (
          <button type="button" className="hover:text-primary hover:underline"
            onClick={() => model.openProviderConfig(target)}>Add model</button>
        )}
      </div>
    </div>
  );
}
