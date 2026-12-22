import { Select } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";

export function AdvancedModelControls({ model }: { model: SettingsModel }) {
  const { providersStatus, ollamaModels, savingRouting, handleUpdatePrivacyRouting } = model;
  if (!providersStatus) return null;
  const { providers, models } = providersStatus;
  const catalog = providers
    .filter((provider) => provider.enabled)
    .flatMap((provider) =>
      provider.models.map((id) => (id.startsWith(`${provider.id}/`) ? id : `${provider.id}/${id}`)),
    );
  const options = [...catalog, ...(ollamaModels?.models ?? []).map((item) => item.modelId)];
  const fields = [
    { label: "Text fallback", value: models.fallback, key: "fallbackModel" },
    { label: "Image fallback", value: models.imageFallback, key: "imageFallbackModel" },
    { label: "Triage model", value: models.triage, key: "triageModel" },
  ] as const;

  return (
    <div className="grid gap-3 sm:grid-cols-2">
      {fields.map((field) => (
        <div key={field.key} className="space-y-1">
          <label className="text-xs text-secondary">{field.label}</label>
          <Select
            ariaLabel={field.label}
            mono
            value={field.value}
            disabled={savingRouting}
            onChange={(value) => void handleUpdatePrivacyRouting({ [field.key]: value })}
            options={Array.from(new Set([field.value, ...options])).map((id) => ({
              value: id,
              label: id,
              mono: true,
            }))}
          />
        </div>
      ))}
    </div>
  );
}
