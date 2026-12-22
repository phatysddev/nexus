import type { CatalogModel, ModelCapability, ProviderStatus } from "../types/settings";
import type { SelectOption } from "../components/ui/Select";

export interface CatalogOption extends CatalogModel {
  provider: string;
  value: string;
}

export function catalogModels(providers: ProviderStatus[], providerId?: string): CatalogOption[] {
  return providers
    .filter((provider) => provider.enabled && (!providerId || provider.id === providerId))
    .flatMap((provider) => provider.models.map((entry) => ({
      ...entry,
      provider: provider.id,
      value: `${provider.id}/${entry.id}`,
    })));
}

export function groupedModelOptions(catalog: CatalogOption[], capability: ModelCapability): SelectOption[] {
  const preferred: SelectOption[] = [];
  const other: SelectOption[] = [];
  for (const entry of catalog) {
    const option = { value: entry.value, label: entry.value, mono: true };
    (entry.capabilities.includes(capability) ? preferred : other).push(option);
  }
  return other.length
    ? [...preferred, { value: "other-models", label: "Other models", disabled: true }, ...other]
    : preferred;
}

export function inferCapability(id: string): ModelCapability {
  if (/embed/i.test(id)) return "embedding";
  return /image|imagen/i.test(id) ? "image" : "text";
}
