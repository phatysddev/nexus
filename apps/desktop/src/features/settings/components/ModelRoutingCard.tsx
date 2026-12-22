import { Card } from "../../../components/ui";
import type { SettingsModel } from "../hooks/useSettings";
import { CatalogRoutingField } from "./CatalogRoutingField";

export function ModelRoutingCard({ model }: { model: SettingsModel }) {
  const { providersStatus, savingRouting, routingError, handleUpdatePrivacyRouting } = model;
  if (!providersStatus) return null;
  const { models, routing } = providersStatus;
  const fields = [
    { label: "Primary Chat", value: models.primary, key: "primaryModel" },
    { label: "Complex Planning", value: models.planning, key: "planningModel" },
    { label: "Image Generation", value: models.imageGen, key: "imageGenModel", capability: "image" },
    { label: "Local Inference", value: routing.localInference, key: "localInference", providerId: "ollama" },
  ] as const;

  return (
    <Card as="section" variant="form">
      <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">Default models</h2>
      {routingError && <p role="alert" className="text-xs text-danger">{routingError}</p>}
      <div className="grid gap-4 sm:grid-cols-2">
        {fields.map(({ key, ...field }) => (
          <CatalogRoutingField key={key} {...field} model={model} disabled={savingRouting}
            onChange={(value) => void handleUpdatePrivacyRouting({ [key]: value })} />
        ))}
      </div>
    </Card>
  );
}
