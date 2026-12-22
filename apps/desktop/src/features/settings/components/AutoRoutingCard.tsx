import { useState } from "react";
import { Activity, Loader2 } from "lucide-react";
import { Button, Select, Switch } from "../../../components/ui";
import type { SelectOption } from "../../../components/ui/Select";
import { redactSecrets } from "../../../lib/redact";
import type { AutoRoutingSettings } from "../../../types/chat";
import type { ModelPingResult } from "../../../types/settings";
import { pingProviderModel } from "../api";
import { type SettingsModel } from "../hooks/useSettings";
import { useAutoRoutingSettings } from "../hooks/useAutoRoutingSettings";

const numericFields = [
  { key: "decisionThreshold", label: "Decision threshold", min: 0.1, max: 1, step: 0.01 },
  { key: "topK", label: "Top-K", min: 1, max: 20, step: 1 },
  { key: "minMargin", label: "Minimum score margin", min: 0, max: 1, step: 0.01 },
  { key: "timeoutMs", label: "Timeout (ms)", min: 500, max: 30000, step: 1 },
] as const;

const DECISION_MODELS: ReadonlyArray<SelectOption & { provider: "gemini" | "openai" }> = [
  {
    value: "gemini/gemini-decision-2",
    label: "gemini/gemini-decision-2",
    provider: "gemini",
    mono: true,
  },
  {
    value: "gemini/gemini-decision-1",
    label: "gemini/gemini-decision-1",
    provider: "gemini",
    mono: true,
  },
  {
    value: "openai/gpt-6-luna",
    label: "openai/gpt-6-luna",
    provider: "openai",
    mono: true,
  },
];

function formatPingTitle(result: ModelPingResult): string {
  const parts = [`${result.probeKind} · ${result.latencyMs}ms`];
  if (result.detail) parts.push(result.detail);
  if (result.inputTokens !== null || result.outputTokens !== null) {
    parts.push(`${result.inputTokens ?? 0} in / ${result.outputTokens ?? 0} out tok`);
  }
  return parts.join(" · ");
}

export function AutoRoutingCard({ model }: { model: SettingsModel }) {
  const { settings, busy, status, error, update, save, reindex } = useAutoRoutingSettings();
  const [pinging, setPinging] = useState(false);
  const [pingResult, setPingResult] = useState<ModelPingResult | null>(null);

  const decisionValue =
    settings?.decisionModel && settings.decisionProvider && !settings.decisionModel.includes("/")
      ? `${settings.decisionProvider}/${settings.decisionModel}`
      : settings?.decisionModel ?? "";

  const providerFilter = settings?.decisionProvider ?? "";
  const filteredModels = providerFilter
    ? DECISION_MODELS.filter((entry) => entry.provider === providerFilter)
    : DECISION_MODELS;

  const modelOptions: SelectOption[] = [
    { value: "", label: "Not set" },
    ...filteredModels.map(({ provider: _provider, ...opt }) => opt),
  ];
  if (decisionValue && !modelOptions.some((opt) => opt.value === decisionValue)) {
    modelOptions.push({ value: decisionValue, label: decisionValue, mono: true });
  }

  const isBlocked = Boolean(
    pingResult && !pingResult.ok && /local-only/i.test(pingResult.detail ?? ""),
  );

  async function handlePingDecisionModel() {
    if (!decisionValue || !model.inTauri || pinging || busy) return;
    const slash = decisionValue.indexOf("/");
    const provider = slash >= 0 ? decisionValue.slice(0, slash) : providerFilter;
    const modelId = slash >= 0 ? decisionValue.slice(slash + 1) : decisionValue;
    if (!provider || !modelId) return;

    setPinging(true);
    try {
      const res = await pingProviderModel({
        provider,
        modelId,
        capability: "text",
      });
      setPingResult(res);
    } catch (err) {
      setPingResult({
        ok: false,
        modelId,
        capability: "text",
        latencyMs: 0,
        probeKind: "decision",
        httpStatus: null,
        detail: redactSecrets(String(err)),
        inputTokens: null,
        outputTokens: null,
      });
    } finally {
      setPinging(false);
    }
  }

  return (
    <section className="pt-2">
      <div className="mb-1 text-xs font-medium text-muted">
        Auto-routing decision model
      </div>
      <p className="mb-2 text-xs text-muted">
        Score candidates using the Decisions API (<code className="font-mono">gemini-decision-2</code>, <code className="font-mono">gemini-decision-1</code>, <code className="font-mono">gpt-6-luna</code>). Leave unset to use the triage tier.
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
                value={providerFilter}
                onChange={(val) => {
                  const nextProvider = val || null;
                  const currentModelProvider = decisionValue.includes("/")
                    ? decisionValue.slice(0, decisionValue.indexOf("/"))
                    : null;
                  const clearModel = Boolean(
                    nextProvider && currentModelProvider && currentModelProvider !== nextProvider,
                  );
                  setPingResult(null);
                  update({
                    decisionProvider: nextProvider,
                    ...(clearModel ? { decisionModel: null } : {}),
                  });
                }}
                options={[
                  { value: "", label: "Triage tier" },
                  { value: "gemini", label: "Gemini" },
                  { value: "openai", label: "OpenAI" },
                ]}
                className="w-[180px]"
              />
            </div>

            <div className="flex items-center justify-between gap-4 py-3">
              <div className="min-w-0">
                <div className="text-[13px] text-secondary">Decision model</div>
                {pingResult && (
                  <p
                    role="status"
                    title={formatPingTitle(pingResult)}
                    className={`mt-0.5 truncate font-mono text-[11px] tabular-nums ${
                      pingResult.ok
                        ? "text-mint"
                        : isBlocked
                          ? "text-amber"
                          : "text-danger"
                    }`}
                  >
                    {pingResult.ok
                      ? `● ${pingResult.detail ?? `OK · ${pingResult.latencyMs}ms`}`
                      : `● ${isBlocked ? "Blocked" : pingResult.detail ?? "Ping failed"}`}
                  </p>
                )}
              </div>

              <div className="flex shrink-0 items-center gap-2">
                <button
                  type="button"
                  disabled={!decisionValue || !model.inTauri || pinging || busy}
                  onClick={() => void handlePingDecisionModel()}
                  aria-label="Ping decision model"
                  title={decisionValue ? `Ping ${decisionValue}` : "Select a decision model"}
                  className="inline-flex h-8 shrink-0 items-center gap-1 rounded-lg px-2 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:cursor-not-allowed disabled:opacity-40"
                >
                  {pinging ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" strokeWidth={1.75} />
                  ) : (
                    <Activity className="h-3.5 w-3.5" strokeWidth={1.75} />
                  )}
                  <span>Ping</span>
                </button>

                <Select
                  ariaLabel="Decision model"
                  size="sm"
                  align="right"
                  mono
                  searchable={false}
                  disabled={busy}
                  value={decisionValue}
                  onChange={(val) => {
                    setPingResult(null);
                    update({ decisionModel: val || null });
                  }}
                  options={modelOptions}
                  className="w-[230px]"
                />
              </div>
            </div>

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
