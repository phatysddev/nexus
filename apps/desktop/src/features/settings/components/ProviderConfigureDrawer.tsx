import { useEffect, useRef, useState } from "react";
import { ShieldCheck, X } from "lucide-react";
import { Button, Checkbox, ToggleSwitch } from "../../../components/ui";
import { ProviderBudgetFields } from "./ProviderBudgetFields";
import type { CatalogModel } from "../../../types/settings";
import { ModelCatalogEditor } from "./ModelCatalogEditor";
import { type SettingsModel } from "../hooks/useSettings";

export function ProviderConfigureDrawer({ model }: { model: SettingsModel }) {
  const provider = model.configuringProvider;
  return provider && <ProviderDrawer key={provider.id} model={model} />;
}

function ProviderDrawer({ model }: { model: SettingsModel }) {
  const {
    configuringProvider,
    catalogSeed,
    providersStatus,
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
  const [showKey, setShowKey] = useState(false);
  const [models, setModels] = useState<CatalogModel[]>([]);
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [clearApiKey, setClearApiKey] = useState(false);
  const [baseUrl, setBaseUrl] = useState("");
  const [hasCap, setHasCap] = useState(false);
  const [monthlyBudget, setMonthlyBudget] = useState("");
  const [enabled, setEnabled] = useState(true);

  useEffect(() => {
    if (!configuringProvider) return;
    setApiKey("");
    setShowKey(false);
    setModels(catalogSeed && !configuringProvider.models.some(({ id }) => id === catalogSeed.id)
      ? [...configuringProvider.models, catalogSeed]
      : configuringProvider.models);
    setConfirmDiscard(false);
    setClearApiKey(false);
    setBaseUrl(configuringProvider.baseUrl ?? "");
    const existingCap = configuringProvider.monthlyCapUsd;
    const capped = existingCap !== null && existingCap !== undefined && existingCap > 0;
    setHasCap(capped);
    setMonthlyBudget(capped ? String(existingCap) : "");
    setEnabled(configuringProvider.enabled);
    setProviderSaveError(null);
  }, [configuringProvider, catalogSeed, setProviderSaveError]);

  useEffect(() => {
    if (focusBudgetOnOpen && configuringProvider?.id !== "ollama") {
      setHasCap(true);
      requestAnimationFrame(() => budgetInputRef.current?.focus());
      setFocusBudgetOnOpen(false);
    }
  }, [configuringProvider, focusBudgetOnOpen, setFocusBudgetOnOpen]);

  if (!configuringProvider) return null;

  const isOllama = configuringProvider.id === "ollama";
  const cloudBlocked = !isOllama && Boolean(
    providersStatus?.privacy.localOnlyRequests || providersStatus?.privacy.cloudModelUsage === false,
  );
  const catalogDirty = JSON.stringify(models) !== JSON.stringify(configuringProvider.models);
  const close = () => catalogDirty ? setConfirmDiscard(true) : setConfiguringProvider(null);
  const currentSpend = budget.find((item) => item.provider === configuringProvider.id)?.spentUsd ?? 0;
  const parsedBudget = monthlyBudget.trim() ? Number(monthlyBudget.trim()) : NaN;
  function onSubmit(e: React.FormEvent) {
    e.preventDefault();
    if (!configuringProvider || syncing || savingProvider) return;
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
            onClick={close}
            disabled={savingProvider}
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

              <ProviderBudgetFields
                inputRef={budgetInputRef}
                hasCap={hasCap}
                setHasCap={setHasCap}
                monthlyBudget={monthlyBudget}
                setMonthlyBudget={setMonthlyBudget}
                currentSpend={currentSpend}
                parsedBudget={parsedBudget}
              />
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

          <ModelCatalogEditor provider={configuringProvider} models={models} onChange={setModels}
            dirty={catalogDirty} disabled={savingProvider} cloudBlocked={cloudBlocked} syncing={syncing} setSyncing={setSyncing} />

          {confirmDiscard && catalogDirty && (
            <div role="status" className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border-subtle bg-surface-recessed p-2 text-xs text-secondary">
              <span>Discard unsaved catalog changes?</span>
              <Button type="button" variant="secondary" onClick={() => setConfiguringProvider(null)}>Discard changes</Button>
            </div>
          )}

          {testResults[configuringProvider.id] && (
            <p className="text-xs text-secondary">{testResults[configuringProvider.id].message}</p>
          )}

          <div className="flex flex-wrap items-center justify-end gap-2 pt-2">
            <Button type="button" variant="secondary" disabled={cloudBlocked || testingProvider === configuringProvider.id} onClick={() => void handleTestConnection(configuringProvider.id)}>
              {testingProvider === configuringProvider.id ? "Testing…" : "Test connection"}
            </Button>
            <Button type="button" variant="secondary" onClick={close} disabled={savingProvider}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={savingProvider || syncing}>
              {savingProvider ? "Saving…" : "Save changes"}
            </Button>
          </div>
        </form>
      </div>
    </div>
  );
}
