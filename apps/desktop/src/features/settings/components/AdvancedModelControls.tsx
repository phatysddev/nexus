import { useEffect, useState } from "react";
import { Button, Select } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";

export function AdvancedModelControls({ model }: { model: SettingsModel }) {
  const { providersStatus, ollamaModels, savingRouting, handleUpdatePrivacyRouting } = model;
  const [downgrade, setDowngrade] = useState("");
  const [pause, setPause] = useState("");
  useEffect(() => {
    if (providersStatus) { setDowngrade(String(providersStatus.budget.downgradeThreshold * 100)); setPause(String(providersStatus.budget.pauseThreshold * 100)); }
  }, [providersStatus]);
  if (!providersStatus) return null;
  const { providers, models } = providersStatus;
  const catalog = providers.filter((provider) => provider.enabled).flatMap((provider) => provider.models.map((id) => id.startsWith(`${provider.id}/`) ? id : `${provider.id}/${id}`));
  const options = [...catalog, ...(ollamaModels?.models ?? []).map((item) => item.modelId)];
  const fields = [{ label: "Text fallback", value: models.fallback, key: "fallbackModel" }, { label: "Image fallback", value: models.imageFallback, key: "imageFallbackModel" }, { label: "Triage model", value: models.triage, key: "triageModel" }] as const;
  return <div className="space-y-4">
    <div className="grid gap-3 sm:grid-cols-2">{fields.map((field) => <div key={field.key} className="space-y-1"><label className="text-xs text-secondary">{field.label}</label><Select ariaLabel={field.label} mono value={field.value} disabled={savingRouting} onChange={(value) => void handleUpdatePrivacyRouting({ [field.key]: value })} options={Array.from(new Set([field.value, ...options])).map((id) => ({ value: id, label: id, mono: true }))} /></div>)}</div>
    <form className="space-y-3" onSubmit={(event) => { event.preventDefault(); void handleUpdatePrivacyRouting({ downgradeThreshold: Number(downgrade) / 100, pauseThreshold: Number(pause) / 100 }); }}>
      <h3 className="text-sm font-medium text-primary">Budget guard thresholds</h3><div className="grid gap-3 sm:grid-cols-2">{[{ label: "Downgrade planning at (%)", value: downgrade, set: setDowngrade }, { label: "Pause background jobs at (%)", value: pause, set: setPause }].map((field) => <label key={field.label} className="text-xs text-secondary">{field.label}<input type="number" min="0" max="100" step="1" required value={field.value} onChange={(event) => field.set(event.target.value)} className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-primary" /></label>)}</div><p className="text-xs text-muted">Planning downgrades at {downgrade}%; background jobs pause at {pause}%.</p><Button type="submit" variant="secondary" disabled={savingRouting || Number(downgrade) > Number(pause)}>Save thresholds</Button>
    </form>
  </div>;
}
