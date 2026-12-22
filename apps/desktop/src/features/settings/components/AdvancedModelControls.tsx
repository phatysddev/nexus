import type { SettingsModel } from "../hooks/useSettings";
import { CatalogRoutingField } from "./CatalogRoutingField";

export function AdvancedModelControls({ model }: { model: SettingsModel }) {
  const { providersStatus, savingRouting, handleUpdatePrivacyRouting } = model;
  if (!providersStatus) return null;
  const { models } = providersStatus;
  const fields = [
    { label: "Fallback", description: "Secondary model when primary fails", value: models.fallback, key: "fallbackModel" },
    { label: "Image fallback", description: "Backup image generation model", value: models.imageFallback, key: "imageFallbackModel", capability: "image" },
    { label: "Triage", description: "Lightweight model for routing and classification", value: models.triage, key: "triageModel" },
  ] as const;
  return (
    <div className="divide-y divide-border-subtle">
      {fields.map(({ key, ...field }) => (
        <CatalogRoutingField
          key={key}
          {...field}
          layout="row"
          model={model}
          disabled={savingRouting}
          onChange={(value) => void handleUpdatePrivacyRouting({ [key]: value })}
        />
      ))}
    </div>
  );
}
