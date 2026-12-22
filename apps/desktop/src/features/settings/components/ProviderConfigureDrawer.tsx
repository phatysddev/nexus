import { useEffect, useRef, useState } from "react";
import { ShieldCheck, X } from "lucide-react";
import { Button, Checkbox, ToggleSwitch } from "../../../components/ui";
import { formatUsd } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import { listProviderModels } from "../api";
import { type SettingsModel } from "../hooks/useSettings";

const BUDGET_PRESETS = [10, 25, 50, 100] as const;

export function ProviderConfigureDrawer({ model }: { model: SettingsModel }) {
  const {
    configuringProvider,
    setConfiguringProvider,
    focusBudgetOnOpen,
    setFocusBudgetOnOpen,
    budget,
    savingProvider,
    providerSaveError,
    setProviderSaveError,
    handleConfigureProvider,
    handleTestConnection,
    testingProvider,
    testResults,
  } = model;

  const budgetInputRef = useRef<HTMLInputElement>(null);
  const [apiKey, setApiKey] = useState("");
  const [syncError, setSyncError] = useState("");
  const [syncing, setSyncing] = useState(false);
  const [showKey, setShowKey] = useState(false);
  const [models, setModels] = useState<string[]>([]);
  const [modelId, setModelId] = useState("");
  const [clearApiKey, setClearApiKey] = useState(false);
  const [baseUrl, setBaseUrl] = useState("");
  const [hasCap, setHasCap] = useState(false);
  const [monthlyBudget, setMonthlyBudget] = useState("");
  const [enabled, setEnabled] = useState(true);

  useEffect(() => {
    if (!configuringProvider) return;
    setApiKey("");
    setShowKey(false);
    setSyncError("");
    setModels(configuringProvider.models);
    setModelId("");
    setClearApiKey(false);
    setBaseUrl(configuringProvider.baseUrl ?? "");
    const existingCap = configuringProvider.monthlyCapUsd;
    const capped = existingCap !== null && existingCap !== undefined && existingCap > 0;
    setHasCap(capped);
    setMonthlyBudget(capped ? String(existingCap) : "");
    setEnabled(configuringProvider.enabled);
    setProviderSaveError(null);
    if (focusBudgetOnOpen && configuringProvider.id !== "ollama") {
      if (!capped) {
        setHasCap(true);
      }
      requestAnimationFrame(() => {
        budgetInputRef.current?.focus();
      });
      setFocusBudgetOnOpen(false);
    }
  }, [configuringProvider, focusBudgetOnOpen, setFocusBudgetOnOpen, setProviderSaveError]);

  if (!configuringProvider) return null;

  const isOllama = configuringProvider.id === "ollama";
  const currentSpend = budget.find((item) => item.provider === configuringProvider.id)?.spentUsd ?? 0;
  const parsedBudget = monthlyBudget.trim() ? Number(monthlyBudget.trim()) : NaN;
  const validPreviewCap = hasCap && Number.isFinite(parsedBudget) && parsedBudget > 0 ? parsedBudget : null;
  const previewPercent = validPreviewCap ? Math.round((currentSpend / validPreviewCap) * 100) : 0;

  function onSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!configuringProvider) return;
    if (!isOllama && hasCap) {
      if (!Number.isFinite(parsedBudget) || parsedBudget <= 0 || parsedBudget > 100_000) {
        setProviderSaveError("Enter a monthly budget cap between $0.01 and $100,000.");
        return;
      }
    }
    void handleConfigureProvider({
      provider: configuringProvider.id,
      apiKey: !isOllama && !clearApiKey && apiKey.trim() ? apiKey.trim() : undefined,
      clearApiKey: !isOllama && clearApiKey ? true : undefined,
      baseUrl: baseUrl.trim(),
      monthlyBudgetUsd: !isOllama && hasCap ? parsedBudget : undefined,
      clearMonthlyBudget: !isOllama && !hasCap ? true : undefined,
      enabled,
      models,
    });
  }

  return (
    <div className="fixed inset-0 z-50 flex justify-end bg-scrim" role="dialog" aria-modal="true">
      <div className="h-full w-full max-w-md overflow-y-auto border-l border-border-strong bg-surface p-5 shadow-2xl">
        <div className="flex items-start justify-between gap-3">
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Configure Provider
            </div>
            <h3 className="mt-0.5 text-base font-semibold text-primary">
              {configuringProvider.label}
            </h3>
          </div>
          <button
            type="button"
            onClick={() => setConfiguringProvider(null)}
            className="rounded-lg p-1 text-muted hover:bg-surface-elevated hover:text-primary"
            aria-label="Close configure drawer"
          >
            <X className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>

        <form onSubmit={onSubmit} className="mt-4 space-y-4">
          {providerSaveError && (
            <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
              {providerSaveError}
            </div>
          )}

          <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3 py-2.5">
            <span className="text-xs font-medium text-primary">Enable provider</span>
            <ToggleSwitch checked={enabled} onChange={setEnabled} label="Enable provider" className="[&>span:last-child]:sr-only" />
          </div>

          {!isOllama && (
            <>
              <label className="block space-y-1.5">
                <span className="text-xs font-medium text-primary">API Key</span>
                <input
                  type={showKey ? "text" : "password"}
                  value={apiKey}
                  disabled={clearApiKey}
                  onChange={(e) => setApiKey(e.target.value)}
                  placeholder={
                    configuringProvider.maskedKey ??
                    (configuringProvider.id === "anthropic"
                      ? "sk-ant-..."
                      : configuringProvider.id === "gemini"
                        ? "AIza..."
                        : "sk-...")
                  }
                  className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong disabled:opacity-50"
                />
                <button type="button" className="text-xs text-secondary hover:text-primary" onClick={() => setShowKey(!showKey)}>
                  {showKey ? "Hide key" : "Reveal key"}
                </button>
                <p className="flex items-center gap-1.5 text-[11px] text-muted">
                  <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-mint" strokeWidth={1.75} />
                  <span>
                    Saved to <code className="font-mono">auth.json</code> with <code className="font-mono">0600</code> permissions. Leave blank to keep existing key.
                  </span>
                </p>
              </label>

              <Checkbox
                checked={clearApiKey}
                onChange={setClearApiKey}
                label="Remove stored key from auth.json"
              />

              <div className="space-y-2 rounded-lg border border-border-subtle bg-canvas p-3">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-medium text-primary">Monthly Budget</span>
                  <div className="inline-flex rounded-lg border border-border-subtle bg-surface p-0.5 text-[11px]">
                    <button
                      type="button"
                      onClick={() => setHasCap(false)}
                      className={`rounded-md px-2.5 py-1 transition-colors ${!hasCap ? "bg-surface-elevated font-medium text-primary" : "text-muted hover:text-secondary"}`}
                    >
                      No limit
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setHasCap(true);
                        requestAnimationFrame(() => budgetInputRef.current?.focus());
                      }}
                      className={`rounded-md px-2.5 py-1 transition-colors ${hasCap ? "bg-surface-elevated font-medium text-primary" : "text-muted hover:text-secondary"}`}
                    >
                      Monthly cap
                    </button>
                  </div>
                </div>

                {hasCap ? (
                  <div className="space-y-2">
                    <div className="flex items-center rounded-lg border border-border-subtle bg-surface px-3 focus-within:border-border-strong">
                      <span className="font-mono text-xs text-muted">$</span>
                      <input
                        ref={budgetInputRef}
                        type="text"
                        inputMode="decimal"
                        aria-label="Monthly budget cap in USD"
                        value={monthlyBudget}
                        onChange={(e) => setMonthlyBudget(e.target.value.replace(/[^0-9.]/g, ""))}
                        placeholder="25.00"
                        className="h-9 min-w-0 flex-1 bg-transparent pl-1.5 font-mono text-xs tabular-nums text-primary placeholder:text-muted outline-none"
                      />
                      <span className="font-mono text-[11px] text-muted">USD</span>
                    </div>
                    <div className="flex flex-wrap gap-1.5">
                      {BUDGET_PRESETS.map((preset) => (
                        <button
                          key={preset}
                          type="button"
                          onClick={() => setMonthlyBudget(String(preset))}
                          className="rounded-md border border-border-subtle bg-surface px-2.5 py-1 font-mono text-[11px] tabular-nums text-secondary transition-colors hover:border-border-strong hover:text-primary"
                        >
                          ${preset}
                        </button>
                      ))}
                    </div>
                    <p className="font-mono text-[11px] tabular-nums text-muted">
                      {validPreviewCap
                        ? `${formatUsd(currentSpend)} / ${formatUsd(validPreviewCap)} · ${previewPercent}%`
                        : `${formatUsd(currentSpend)} spent this cycle`}
                    </p>
                  </div>
                ) : (
                  <p className="font-mono text-[11px] tabular-nums text-muted">
                    {formatUsd(currentSpend)} spent this cycle · <span className="font-sans">Spending is tracked with no cap.</span>
                  </p>
                )}
              </div>
            </>
          )}

          <label className="block space-y-1.5">
            <span className="flex items-center justify-between text-xs font-medium text-primary">
              Base Endpoint URL <button type="button" className="text-secondary" onClick={() => setBaseUrl("")}>Reset to default</button>
            </span>
            <input
              type="url"
              value={baseUrl}
              onChange={(e) => setBaseUrl(e.target.value)}
              placeholder={
                isOllama
                  ? "http://127.0.0.1:11434"
                  : configuringProvider.id === "anthropic"
                    ? "https://api.anthropic.com/v1"
                    : "https://..."
              }
              className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs text-primary outline-none focus:border-border-strong"
            />
          </label>

          <div className="space-y-2">
            <div className="text-xs font-medium text-primary">Model catalog</div>
            <div className="flex flex-wrap gap-1.5">
              {models.map((id) => (
                <span key={id} className="inline-flex items-center gap-1 rounded-lg border border-border-subtle px-2 py-1 font-mono text-xs text-secondary">
                  {id}
                  <button type="button" aria-label={`Remove ${id}`} onClick={() => setModels(models.filter((item) => item !== id))}>×</button>
                </span>
              ))}
            </div>
            <div className="flex gap-2">
              <input value={modelId} onChange={(event) => setModelId(event.target.value)} placeholder="Model ID" className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary" />
              <Button type="button" variant="secondary" onClick={() => { const id = modelId.trim(); if (id && !models.includes(id)) setModels([...models, id]); setModelId(""); }}>Add model</Button>
            </div>
            <Button
              type="button"
              variant="secondary"
              disabled={syncing || !configuringProvider.enabled}
              onClick={() => {
                setSyncing(true);
                setSyncError("");
                void listProviderModels(configuringProvider.id, true)
                  .then(
                    (found) => setModels((previous) => Array.from(new Set([...previous, ...found]))),
                    (error: unknown) => setSyncError(redactSecrets(String(error))),
                  )
                  .finally(() => setSyncing(false));
              }}
            >
              {syncing ? "Syncing…" : isOllama ? "Refresh Ollama" : "Sync from provider"}
            </Button>
            {syncError && <p role="alert" className="text-xs text-secondary">{syncError}</p>}
          </div>

          {testResults[configuringProvider.id] && (
            <p className="text-xs text-secondary">{testResults[configuringProvider.id].message}</p>
          )}

          <div className="flex flex-wrap items-center justify-end gap-2 pt-2">
            <Button type="button" variant="secondary" disabled={testingProvider === configuringProvider.id} onClick={() => void handleTestConnection(configuringProvider.id)}>
              {testingProvider === configuringProvider.id ? "Testing…" : "Test connection"}
            </Button>
            <Button type="button" variant="secondary" onClick={() => setConfiguringProvider(null)} disabled={savingProvider}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={savingProvider}>
              {savingProvider ? "Saving…" : "Save changes"}
            </Button>
          </div>
        </form>
      </div>
    </div>
  );
}
