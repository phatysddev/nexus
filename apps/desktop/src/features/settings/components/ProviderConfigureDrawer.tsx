import { useEffect, useState } from "react";
import { ShieldCheck, X } from "lucide-react";
import { Button, Checkbox, ToggleSwitch } from "../../../components/ui";
import { listProviderModels } from "../api";
import { redactSecrets } from "../../../lib/redact";
import { type SettingsModel } from "../hooks/useSettings";

export function ProviderConfigureDrawer({ model }: { model: SettingsModel }) {
  const {
    configuringProvider,
    setConfiguringProvider,
    savingProvider,
    providerSaveError,
    setProviderSaveError,
    handleConfigureProvider,
    handleTestConnection,
    testingProvider,
    testResults,
  } = model;

  const [apiKey, setApiKey] = useState("");
  const [syncError, setSyncError] = useState("");
  const [syncing, setSyncing] = useState(false);
  const [showKey, setShowKey] = useState(false);
  const [models, setModels] = useState<string[]>([]);
  const [modelId, setModelId] = useState("");
  const [clearApiKey, setClearApiKey] = useState(false);
  const [baseUrl, setBaseUrl] = useState("");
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
    setMonthlyBudget(
      configuringProvider.monthlyCapUsd !== null &&
        configuringProvider.monthlyCapUsd !== undefined
        ? String(configuringProvider.monthlyCapUsd)
        : "",
    );
    setEnabled(configuringProvider.enabled);
    setProviderSaveError(null);
  }, [configuringProvider, setProviderSaveError]);

  if (!configuringProvider) return null;

  const isOllama = configuringProvider.id === "ollama";

  function onSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!configuringProvider) return;
    const parsedBudget = monthlyBudget.trim()
      ? Number(monthlyBudget.trim())
      : undefined;
    void handleConfigureProvider({
      provider: configuringProvider.id,
      apiKey: !isOllama && !clearApiKey && apiKey.trim() ? apiKey.trim() : undefined,
      clearApiKey: !isOllama && clearApiKey ? true : undefined,
      baseUrl: baseUrl.trim(),
      monthlyBudgetUsd:
        !isOllama && parsedBudget !== undefined && !Number.isNaN(parsedBudget)
          ? parsedBudget
          : undefined,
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
          {!isOllama ? (
            <>
              <label className="block space-y-1.5">
                <span className="text-xs font-medium text-primary">
                  API Key
                </span>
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
                <button type="button" className="text-xs text-secondary hover:text-primary" onClick={() => setShowKey(!showKey)}>{showKey ? "Hide key" : "Reveal key"}</button>
                <p className="flex items-center gap-1.5 text-[11px] text-muted">
                  <ShieldCheck
                    className="h-3.5 w-3.5 text-mint"
                    strokeWidth={1.75}
                  />
                  <span>
                    Saved to <code className="font-mono">auth.json</code> with{" "}
                    <code className="font-mono">0600</code> permissions. Leave
                    blank to keep existing key.
                  </span>
                </p>
              </label>

              {(

                <Checkbox
                  checked={clearApiKey}
                  onChange={setClearApiKey}
                  label="Remove stored key from auth.json"
                />
              )}

              <label className="block space-y-1.5">
                <span className="text-xs font-medium text-primary">
                  Monthly Budget Cap (USD)
                </span>
                <input
                  type="number"
                  min={0}
                  step="1"
                  value={monthlyBudget}
                  onChange={(e) => setMonthlyBudget(e.target.value)}
                  placeholder="0"
                  className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs text-primary outline-none focus:border-border-strong"
                />
                <p className="text-[11px] text-muted">
                  Set 0 for no cap (Anthropic defaults to $0.00/mo).
                </p>
              </label>
            </>
          ) : null}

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
            <div className="flex flex-wrap gap-1.5">{models.map((id) => <span key={id} className="inline-flex items-center gap-1 rounded-lg border border-border-subtle px-2 py-1 font-mono text-xs text-secondary">{id}<button type="button" aria-label={`Remove ${id}`} onClick={() => setModels(models.filter((item) => item !== id))}>×</button></span>)}</div>
            <div className="flex gap-2"><input value={modelId} onChange={(event) => setModelId(event.target.value)} placeholder="Model ID" className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary" /><Button type="button" variant="secondary" onClick={() => { const id = modelId.trim(); if (id && !models.includes(id)) setModels([...models, id]); setModelId(""); }}>Add model</Button></div>
            <Button type="button" variant="secondary" disabled={syncing || !configuringProvider.enabled} onClick={() => { setSyncing(true); setSyncError(""); void listProviderModels(configuringProvider.id, true).then((found) => setModels((previous) => Array.from(new Set([...previous, ...found]))), (error: unknown) => setSyncError(redactSecrets(String(error)))).finally(() => setSyncing(false)); }}>{syncing ? "Syncing…" : isOllama ? "Refresh Ollama" : "Sync from provider"}</Button>
            {syncError && <p role="alert" className="text-xs text-secondary">{syncError}</p>}
          </div>
          {testResults[configuringProvider.id] && <p className="text-xs text-secondary">{testResults[configuringProvider.id].message}</p>}
          <div className="flex flex-wrap items-center justify-end gap-2 pt-2">
            <Button type="button" variant="secondary" disabled={testingProvider === configuringProvider.id} onClick={() => void handleTestConnection(configuringProvider.id)}>{testingProvider === configuringProvider.id ? "Testing…" : "Test connection"}</Button>
            <Button
              type="button"
              variant="secondary"
              onClick={() => setConfiguringProvider(null)}
              disabled={savingProvider}
            >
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
