import type { SettingsModel } from "../hooks/useSettings";
import { CatalogRoutingField } from "./CatalogRoutingField";

export function AdvancedModelControls({ model }: { model: SettingsModel }) {
  const { providersStatus, savingRouting, handleUpdatePrivacyRouting } = model;
  if (!providersStatus) return null;
  const { models } = providersStatus;
  const fields = [
    { label: "Text fallback", value: models.fallback, key: "fallbackModel" },
    { label: "Image fallback", value: models.imageFallback, key: "imageFallbackModel", capability: "image" },
    { label: "Triage model", value: models.triage, key: "triageModel" },
  ] as const;
  return (
    <div className="grid gap-3 sm:grid-cols-2">
      {fields.map(({ key, ...field }) => (
        <CatalogRoutingField key={key} {...field} model={model} disabled={savingRouting}
          onChange={(value) => void handleUpdatePrivacyRouting({ [key]: value })} />
      ))}
    </div>
  );
}
