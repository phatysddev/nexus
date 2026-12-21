import { RefreshCw } from "lucide-react";
import { Card, Select } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";

export function ModelRoutingCard({ model }: { model: SettingsModel }) {
  const { providersStatus, ollamaModels, loadingOllama, savingRouting, routingError, refreshOllamaModels, handleUpdatePrivacyRouting } = model;
  if (!providersStatus) return null;
  const { models, routing, providers } = providersStatus;
  const catalog = providers.filter((provider) => provider.enabled).flatMap((provider) => provider.models.map((id) => id.startsWith(`${provider.id}/`) ? id : `${provider.id}/${id}`));
  const local = (ollamaModels?.models ?? []).map((item) => item.modelId);
  const all = Array.from(new Set([...catalog, ...local]));
  const fields = [
    { label: "Primary Chat", value: models.primary, key: "primaryModel" },
    { label: "Complex Planning", value: models.planning, key: "planningModel" },
    { label: "Image Generation", value: models.imageGen, key: "imageGenModel" },
    { label: "Local Inference", value: routing.localInference, key: "localInference" },
  ] as const;
  return <Card as="section" variant="form">
    <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">Default models</h2>
    {routingError && <p role="alert" className="text-xs text-danger">{routingError}</p>}
    <div className="grid gap-4 sm:grid-cols-2">{fields.map((field) => {
      const available = field.key === "localInference" ? all.filter((id) => id.startsWith("ollama/")) : all;
      const options = Array.from(new Set([field.value, ...available]));
      return <div key={field.key} className="space-y-1.5"><div className="flex items-center justify-between"><label className="text-xs font-medium text-primary">{field.label}</label>{field.key === "localInference" && <button type="button" aria-label="Refresh Ollama models" disabled={loadingOllama} onClick={() => void refreshOllamaModels()}><RefreshCw className="h-3.5 w-3.5 text-secondary" strokeWidth={1.75} /></button>}</div><Select ariaLabel={field.label} mono value={field.value} disabled={savingRouting} onChange={(value) => void handleUpdatePrivacyRouting({ [field.key]: value })} options={options.map((id) => ({ value: id, label: id, mono: true }))} /></div>;
    })}</div>
  </Card>;
}
