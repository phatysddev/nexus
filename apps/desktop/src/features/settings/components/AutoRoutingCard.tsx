import { Button, Select, Switch } from "../../../components/ui";
import type { AutoRoutingSettings } from "../../../types/chat";
import { type SettingsModel } from "../hooks/useSettings";
import { useAutoRoutingSettings } from "../hooks/useAutoRoutingSettings";
import { CatalogRoutingField } from "./CatalogRoutingField";

const numericFields = [
  { key: "decisionThreshold", label: "Decision threshold", min: 0.1, max: 1, step: 0.01 },
  { key: "topK", label: "Top-K", min: 1, max: 20, step: 1 },
  { key: "minMargin", label: "Minimum score margin", min: 0, max: 1, step: 0.01 },
  { key: "timeoutMs", label: "Timeout (ms)", min: 500, max: 30000, step: 1 },
] as const;

export function AutoRoutingCard({ model }: { model: SettingsModel }) {
  const { settings, busy, status, error, update, save, reindex } = useAutoRoutingSettings();
  const decisionValue =
    settings?.decisionModel && settings.decisionProvider && !settings.decisionModel.includes("/")
      ? `${settings.decisionProvider}/${settings.decisionModel}`
      : settings?.decisionModel;

  return (
    <section className="pt-2">
      <div className="mb-1 text-xs font-medium text-muted">
        Auto-routing decision model
      </div>
      <p className="mb-2 text-xs text-muted">
        Score candidates from the local agent index. Leave provider and model unset to use the triage tier.
      </p>

      {settings && (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void save();
          }}
        >
          <div className="divide-y divide-border-subtle">
            <div className="flex items-center justify-between gap-4 py-3">
              <span className="text-[13px] font-medium text-primary">Auto-routing</span>
              <Switch
                checked={settings.enabled}
                onChange={(enabled) => update({ enabled })}
                label="Enable auto-routing"
                hideLabel
                disabled={busy}
              />
            </div>

            <div className="flex items-center justify-between gap-4 py-3">
              <span className="text-[13px] text-secondary">Decision provider</span>
              <Select
                ariaLabel="Decision provider"
                size="sm"
                align="right"
                disabled={busy}
                value={settings.decisionProvider ?? ""}
                onChange={(val) => update({ decisionProvider: val || null })}
                options={[
                  { value: "", label: "Triage tier" },
                  { value: "gemini", label: "Gemini" },
                  { value: "openai", label: "OpenAI" },
                  { value: "anthropic", label: "Anthropic" },
                  { value: "ollama", label: "Ollama" },
                ]}
                className="w-[180px]"
              />
            </div>

            <CatalogRoutingField
              layout="row"
              model={model}
              label="Decision model"
              value={decisionValue}
              providerId={settings.decisionProvider ?? undefined}
              disabled={busy}
              onChange={(value) => update({ decisionModel: value })}
            />

            {numericFields.map(({ key, label, min, max, step }) => (
              <div key={key} className="flex items-center justify-between gap-4 py-3">
                <label htmlFor={`routing-${key}`} className="text-[13px] text-secondary">
                  {label}
                </label>
                <input
                  id={`routing-${key}`}
                  type="number"
                  required
                  min={min}
                  max={max}
                  step={step}
                  disabled={busy}
                  value={Number.isNaN(settings[key]) ? "" : settings[key]}
                  onChange={(event) => update({ [key]: event.target.valueAsNumber })}
                  className="h-8 w-[140px] rounded-lg border border-border-subtle bg-surface-recessed px-3 text-right font-mono text-xs tabular-nums text-primary outline-none focus:border-border-strong disabled:opacity-50"
                />
              </div>
            ))}

            <div className="flex items-center justify-between gap-4 py-3">
              <span className="text-[13px] text-secondary">Local fallback mode</span>
              <Select
                ariaLabel="Local fallback mode"
                size="sm"
                align="right"
                disabled={busy}
                value={settings.localFallbackMode}
                onChange={(val) =>
                  update({
                    localFallbackMode: val as AutoRoutingSettings["localFallbackMode"],
                  })
                }
                options={[
                  { value: "ollama_then_general", label: "Ollama, then general" },
                  { value: "vector_threshold", label: "Ollama + local scores" },
                  { value: "general_only", label: "General chat only" },
                ]}
                className="w-[210px]"
              />
            </div>
          </div>

          <div className="mt-3 flex flex-wrap items-center justify-end gap-2">
            <Button variant="secondary" disabled={busy} onClick={() => void reindex()}>
              Reindex agents
            </Button>
            <Button type="submit" variant="primarySmall" disabled={busy}>
              Save routing settings
            </Button>
          </div>
        </form>
      )}

      {status && (
        <p role="status" className="mt-2 text-xs text-secondary">
          {status}
        </p>
      )}
      {error && (
        <p role="alert" className="mt-2 text-xs text-danger">
          {error}
        </p>
      )}
    </section>
  );
}
