import { Button, Card, Select, ToggleSwitch } from "../../../components/ui";
import type { AutoRoutingSettings } from "../../../types/chat";
import { type SettingsModel } from "../hooks/useSettings";
import { useAutoRoutingSettings } from "../hooks/useAutoRoutingSettings";

const field = "mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-2.5 py-2 text-xs text-primary";
const numericFields = [
  { key: "decisionThreshold", label: "Decision threshold", min: 0.1, max: 1, step: 0.01 },
  { key: "topK", label: "Top-K", min: 1, max: 20, step: 1 },
  { key: "minMargin", label: "Minimum score margin", min: 0, max: 1, step: 0.01 },
  { key: "timeoutMs", label: "Timeout (ms)", min: 500, max: 30000, step: 1 },
] as const;

export function AutoRoutingCard({ model }: { model: SettingsModel }) {
  const { settings, busy, status, error, update, save, reindex } = useAutoRoutingSettings();
  const catalog = (model.providersStatus?.providers ?? []).filter((provider) => provider.enabled && (!settings?.decisionProvider || provider.id === settings.decisionProvider)).flatMap((provider) => provider.models.map((id) => id.startsWith(`${provider.id}/`) ? id : `${provider.id}/${id}`));
  const decisionModels = Array.from(new Set(["", settings?.decisionModel ?? "", ...catalog]));
  return (
    <Card as="section" variant="form">
      <h2 className="text-sm font-medium text-primary">Auto-Routing Decision Model</h2>
      <p className="text-xs text-secondary">Score candidates from the local agent index. Leave the provider and model blank to use the triage tier.</p>
      {settings && (
        <form onSubmit={(event) => { event.preventDefault(); void save(); }} className="space-y-3">
          <ToggleSwitch checked={settings.enabled} onChange={(enabled) => update({ enabled })} label="Enabled" disabled={busy} />
          <fieldset disabled={busy} className="grid gap-3 sm:grid-cols-2">
            <div className="space-y-1 text-xs text-secondary">
              <label className="block">Decision provider</label>
              <Select
                ariaLabel="Decision provider"
                disabled={busy}
                value={settings.decisionProvider ?? ""}
                onChange={(val) => update({ decisionProvider: val || null })}
                options={[
                  { value: "", label: "From model or triage tier" },
                  { value: "gemini", label: "Gemini" },
                  { value: "openai", label: "OpenAI" },
                  { value: "anthropic", label: "Anthropic" },
                  { value: "ollama", label: "Ollama" },
                ]}
              />
            </div>
            <div className="space-y-1 text-xs text-secondary">
              <label>Decision model</label>
              <Select ariaLabel="Decision model" value={settings.decisionModel ?? ""} onChange={(value) => update({ decisionModel: value || null })} options={decisionModels.map((id) => ({ value: id, label: id || "Triage tier", mono: Boolean(id) }))} />
            </div>
            {numericFields.map(({ key, label, min, max, step }) => (
              <label key={key} className="text-xs text-secondary">
                {label}
                <input className={field} type="number" required min={min} max={max} step={step}
                  value={Number.isNaN(settings[key]) ? "" : settings[key]}
                  onChange={(event) => update({ [key]: event.target.valueAsNumber })} />
              </label>
            ))}
            <div className="space-y-1 text-xs text-secondary">
              <label className="block">Local fallback mode</label>
              <Select
                ariaLabel="Local fallback mode"
                disabled={busy}
                value={settings.localFallbackMode}
                onChange={(val) =>
                  update({
                    localFallbackMode: val as AutoRoutingSettings["localFallbackMode"],
                  })
                }
                options={[
                  { value: "ollama_then_general", label: "Ollama, then general chat" },
                  { value: "vector_threshold", label: "Ollama, then general chat with local scores" },
                  { value: "general_only", label: "General chat only" },
                ]}
              />
            </div>
          </fieldset>
          <div className="flex flex-wrap items-center gap-2">
            <Button type="submit" variant="primarySmall" disabled={busy}>Save routing settings</Button>
            <Button variant="draft" disabled={busy} onClick={() => void reindex()}>Reindex agents</Button>
          </div>
        </form>
      )}
      {status && <p role="status" className="text-xs text-secondary">{status}</p>}
      {error && <p role="alert" className="text-xs text-danger">{error}</p>}
    </Card>
  );
}
