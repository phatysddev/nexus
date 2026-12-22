import type { ReactNode } from "react";
import { Select } from "../../../components/ui";
import type { SelectOption } from "../../../components/ui/Select";
import { catalogModels, groupedModelOptions } from "../../../lib/modelCatalog";
import type { ModelCapability } from "../../../types/settings";
import type { SettingsModel } from "../hooks/useSettings";

interface Props {
  model: SettingsModel;
  label: string;
  description?: string;
  layout?: "row" | "stacked";
  action?: ReactNode;
  value: string | null | undefined;
  onChange: (value: string | null) => void;
  capability?: ModelCapability;
  providerId?: string;
  disabled?: boolean;
}

export function CatalogRoutingField({
  model,
  label,
  description,
  layout = "stacked",
  action,
  value,
  onChange,
  capability = "text",
  providerId,
  disabled,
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
    : savedProvider ??
      providers.find((provider) => provider.enabled && provider.connected) ??
      providers[0];

  const options: SelectOption[] = [
    { value: "", label: "Not set" },
    ...groupedModelOptions(catalog, capability),
  ];
  if (value && unavailable) {
    options.push({
      value,
      label: value,
      badge: orphan ? "Not in catalog" : "Unavailable",
      disabled: true,
    });
  }

  const helperLinks = (
    <div className="flex flex-wrap gap-x-3 gap-y-0.5 text-[11px] text-secondary">
      {orphan && savedProvider && bareId && (
        <button
          type="button"
          className="text-mint hover:underline"
          onClick={() =>
            model.openProviderConfig(savedProvider, { modelId: bareId, capability })
          }
        >
          Add to catalog
        </button>
      )}
      {orphan && (
        <button
          type="button"
          className="hover:text-primary hover:underline"
          disabled={disabled}
          onClick={() => onChange(null)}
        >
          Clear
        </button>
      )}
      {!catalog.length && !orphan && target && (
        <button
          type="button"
          className="text-mint hover:underline"
          onClick={() => model.openProviderConfig(target)}
        >
          Add model
        </button>
      )}
    </div>
  );

  const hasHelpers = Boolean(orphan || (!catalog.length && !orphan && target));

  if (layout === "row") {
    return (
      <div className="flex items-center justify-between gap-4 py-3.5">
        <div className="min-w-0 flex-1">
          <div className="text-[13.5px] font-medium text-primary">{label}</div>
          {description && (
            <div className="mt-0.5 text-xs text-muted">{description}</div>
          )}
          {hasHelpers && <div className="mt-1">{helperLinks}</div>}
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {action}
          <Select
            ariaLabel={label}
            size="sm"
            align="right"
            mono
            searchable={options.length >= 6}
            searchPlaceholder="Search models..."
            value={value ?? (catalog.length ? "" : "no-models")}
            placeholder="Not set"
            options={options}
            disabled={disabled || (!catalog.length && !value)}
            onChange={(next) => onChange(next || null)}
            className="min-w-[200px] max-w-[240px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
          />
        </div>
      </div>
    );
  }

  return (
    <div className="min-w-0 space-y-1.5">
      <div className="text-xs font-medium text-primary">{label}</div>
      <Select
        ariaLabel={label}
        mono
        searchable={options.length >= 6}
        searchPlaceholder="Search models..."
        value={value ?? (catalog.length ? "" : "no-models")}
        placeholder="No models configured"
        options={options}
        disabled={disabled || (!catalog.length && !value)}
        onChange={(next) => onChange(next || null)}
      />
      {hasHelpers && helperLinks}
    </div>
  );
}
