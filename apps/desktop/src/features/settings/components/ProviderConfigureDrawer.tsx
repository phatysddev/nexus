import { useEffect, useState } from "react";
import { ShieldCheck, X } from "lucide-react";
import { Button, Modal, ToggleSwitch } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";

export function ProviderConfigureDrawer({ model }: { model: SettingsModel }) {
  const {
    configuringProvider,
    setConfiguringProvider,
    savingProvider,
    providerSaveError,
    setProviderSaveError,
    handleConfigureProvider,
  } = model;

  const [apiKey, setApiKey] = useState("");
  const [clearApiKey, setClearApiKey] = useState(false);
  const [baseUrl, setBaseUrl] = useState("");
  const [monthlyBudget, setMonthlyBudget] = useState("");
  const [enabled, setEnabled] = useState(true);

  useEffect(() => {
    if (!configuringProvider) return;
    setApiKey("");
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
      enabled: isOllama ? enabled : undefined,
    });
  }

  return (
    <Modal variant="settings" role="dialog" aria-modal="true">
      <div className="w-full max-w-md rounded-xl border border-border-strong bg-surface p-5 shadow-2xl">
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

          {!isOllama ? (
            <>
              <label className="block space-y-1.5">
                <span className="text-xs font-medium text-primary">
                  API Key
                </span>
                <input
                  type="password"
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

              {configuringProvider.keySource === "auth.json" && (
                <label className="flex items-center gap-2 text-xs text-secondary">
                  <input
                    type="checkbox"
                    checked={clearApiKey}
                    onChange={(e) => setClearApiKey(e.target.checked)}
                    className="rounded border-border-strong bg-canvas"
                  />
                  <span>Remove stored key from auth.json</span>
                </label>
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
          ) : (
            <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3 py-2.5">
              <div>
                <div className="text-xs font-medium text-primary">
                  Enable Local Ollama Provider
                </div>
                <p className="text-[11px] text-muted">
                  No API key required for local inference.
                </p>
              </div>
              <ToggleSwitch
                checked={enabled}
                onChange={setEnabled}
                label="Enable Ollama"
                className="[&>span:last-child]:sr-only"
              />
            </div>
          )}

          <label className="block space-y-1.5">
            <span className="text-xs font-medium text-primary">
              Base Endpoint URL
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

          <div className="flex items-center justify-end gap-2 pt-2">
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
    </Modal>
  );
}
