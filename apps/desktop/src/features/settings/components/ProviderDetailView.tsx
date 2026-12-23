import { useEffect, useMemo, useRef, useState } from "react";
import { Activity, ArrowLeft, Loader2 } from "lucide-react";
import { Button, StatusDot, Switch } from "../../../components/ui";
import type { CatalogModel, ProviderTestResult } from "../../../types/settings";
import { type SettingsModel } from "../hooks/useSettings";
import { ModelCatalogEditor } from "./ModelCatalogEditor";
import { ProviderApiKeyRow } from "./ProviderApiKeyRow";
import { ProviderBudgetFields } from "./ProviderBudgetFields";

export function ProviderDetailView({ model }: { model: SettingsModel }) {
  const provider = model.configuringProvider;
  if (!provider) return null;
  return <ProviderDetailForm key={provider.id} model={model} />;
}

function ProviderDetailForm({ model }: { model: SettingsModel }) {
  const {
    configuringProvider,
    catalogSeed,
    providersStatus,
    ollamaModels,
    inTauri,
    setConfiguringProvider,
    focusBudgetOnOpen,
    setFocusBudgetOnOpen,
    budget,
    savingProvider,
    clearingApiKey,
    providerSaveError,
    setProviderSaveError,
    handleConfigureProvider,
    handleClearProviderApiKey,
    handleTestConnection,
    testingProvider,
    testResults,
  } = model;

  const budgetInputRef = useRef<HTMLInputElement>(null);
  const keyInputRef = useRef<HTMLInputElement>(null);
  const [apiKey, setApiKey] = useState("");
  const [editingKey, setEditingKey] = useState(false);
  const [showKey, setShowKey] = useState(false);
  const [clearApiKey, setClearApiKey] = useState(false);
  const [models, setModels] = useState<CatalogModel[]>([]);
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [baseUrl, setBaseUrl] = useState("");
  const [hasCap, setHasCap] = useState(false);
  const [monthlyBudget, setMonthlyBudget] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [endpointPingResult, setEndpointPingResult] = useState<ProviderTestResult | null>(null);

  const savedIds = useMemo(
    () => new Set((configuringProvider?.models ?? []).map(({ id }) => id)),
    [configuringProvider],
  );

  useEffect(() => {
    if (!configuringProvider) return;
    setApiKey("");
    setEditingKey(false);
    setShowKey(false);
    setClearApiKey(false);
    setModels(
      catalogSeed && !configuringProvider.models.some(({ id }) => id === catalogSeed.id)
        ? [...configuringProvider.models, catalogSeed]
        : configuringProvider.models,
    );
    setConfirmDiscard(false);
    setBaseUrl(configuringProvider.baseUrl ?? "");
    const existingCap = configuringProvider.monthlyCapUsd;
    const capped = existingCap !== null && existingCap !== undefined && existingCap > 0;
    setHasCap(capped);
    setMonthlyBudget(capped ? String(existingCap) : "");
    setEnabled(configuringProvider.enabled);
    setEndpointPingResult(null);
    setProviderSaveError(null);
  }, [configuringProvider, catalogSeed, setProviderSaveError]);

  useEffect(() => {
    if (focusBudgetOnOpen && configuringProvider?.id !== "ollama") {
      setHasCap(true);
      requestAnimationFrame(() => budgetInputRef.current?.focus());
      setFocusBudgetOnOpen(false);
    }
  }, [configuringProvider, focusBudgetOnOpen, setFocusBudgetOnOpen]);

  const isOllama = configuringProvider?.id === "ollama";
  const initialCap = configuringProvider?.monthlyCapUsd;
  const initialHasCap = initialCap !== null && initialCap !== undefined && initialCap > 0;
  const initialBudgetText = initialHasCap ? String(initialCap) : "";

  const isDirty = Boolean(
    configuringProvider &&
      (enabled !== configuringProvider.enabled ||
        baseUrl.trim() !== (configuringProvider.baseUrl ?? "").trim() ||
        (!isOllama && (apiKey.trim() !== "" || clearApiKey)) ||
        (!isOllama && (hasCap !== initialHasCap || (hasCap && monthlyBudget.trim() !== initialBudgetText))) ||
        JSON.stringify(models) !== JSON.stringify(configuringProvider.models)),
  );

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (
        document.querySelector('[role="dialog"]') ||
        document.querySelector('[data-nexus-portal="select"]')
      ) {
        return;
      }
      const active = document.activeElement;
      if (
        active instanceof HTMLElement &&
        (active.tagName === "INPUT" ||
          active.tagName === "TEXTAREA" ||
          active.tagName === "SELECT" ||
          active.isContentEditable)
      ) {
        return;
      }
      event.preventDefault();
      if (isDirty) {
        setConfirmDiscard(true);
      } else {
        setConfiguringProvider(null);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isDirty, setConfiguringProvider]);

  if (!configuringProvider) return null;

  const cloudBlocked =
    !isOllama &&
    Boolean(
      providersStatus?.privacy.localOnlyRequests ||
        providersStatus?.privacy.cloudModelUsage === false,
    );
  const offline =
    isOllama &&
    (testResults[configuringProvider.id]?.ok === false || ollamaModels?.available === false);
  const connected = enabled && (isOllama ? !offline : configuringProvider.connected);
  const statusTone = connected ? "mint" : offline ? "amber" : "muted";
  const statusLabel = connected ? "Connected" : offline ? "Offline" : "Not configured";
  const currentSpend =
    budget.find((item) => item.provider === configuringProvider.id)?.spentUsd ?? 0;
  const parsedBudget = monthlyBudget.trim() ? Number(monthlyBudget.trim()) : NaN;
  const isTesting = testingProvider === configuringProvider.id;
  const draftBaseUrl = baseUrl.trim() || null;
  const draftApiKey = !isOllama && !clearApiKey && apiKey.trim() ? apiKey.trim() : null;
  const endpointBlocked = Boolean(
    endpointPingResult &&
      !endpointPingResult.ok &&
      /local-only/i.test(endpointPingResult.message),
  );

  async function runEndpointPing() {
    if (!configuringProvider || cloudBlocked || isTesting) return;
    const res = await handleTestConnection(configuringProvider.id, {
      baseUrl: draftBaseUrl,
      apiKeyOverride: draftApiKey,
    });
    if (res) setEndpointPingResult(res);
  }

  function resetForm() {
    if (!configuringProvider) return;
    setApiKey("");
    setEditingKey(false);
    setShowKey(false);
    setClearApiKey(false);
    setModels(configuringProvider.models);
    setBaseUrl(configuringProvider.baseUrl ?? "");
    setHasCap(initialHasCap);
    setMonthlyBudget(initialBudgetText);
    setEnabled(configuringProvider.enabled);
    setEndpointPingResult(null);
    setConfirmDiscard(false);
    setProviderSaveError(null);
  }

  function handleBack() {
    if (isDirty) {
      setConfirmDiscard(true);
    } else {
      setConfiguringProvider(null);
    }
  }

  function onSubmit(event: React.FormEvent) {
    event.preventDefault();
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
    <form onSubmit={onSubmit} className="pb-4">
      <button
        type="button"
        onClick={handleBack}
        disabled={savingProvider}
        className="mb-4 inline-flex items-center gap-1.5 text-xs text-secondary transition-colors hover:text-primary disabled:opacity-50"
      >
        <ArrowLeft className="h-3.5 w-3.5" strokeWidth={1.75} />
        <span>Models &amp; Providers</span>
      </button>

      <header className="mb-6 flex flex-wrap items-center justify-between gap-4">
        <div className="flex min-w-0 items-center gap-2.5">
          <h1 className="truncate text-[22px] font-semibold tracking-tight text-primary">
            {configuringProvider.label}
          </h1>
          <span className="inline-flex shrink-0 items-center gap-1.5 text-xs text-muted">
            <StatusDot tone={statusTone} />
            <span>{statusLabel}</span>
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-3">
          <button
            type="button"
            disabled={cloudBlocked || isTesting}
            onClick={() => void runEndpointPing()}
            className="rounded-lg px-2.5 py-1.5 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:cursor-not-allowed disabled:opacity-45"
          >
            {isTesting ? "Testing…" : "Test connection"}
          </button>
          <Switch
            checked={enabled}
            onChange={setEnabled}
            label="Enable provider"
            hideLabel
          />
        </div>
      </header>

      {providerSaveError && (
        <div
          role="alert"
          className="mb-4 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger"
        >
          {providerSaveError}
        </div>
      )}

      <div className="divide-y divide-border-subtle border-t border-border-subtle">
        {!isOllama && (
          <ProviderApiKeyRow
            provider={configuringProvider}
            inputRef={keyInputRef}
            apiKey={apiKey}
            setApiKey={(value) => {
              setApiKey(value);
              setEndpointPingResult(null);
            }}
            editingKey={editingKey}
            setEditingKey={setEditingKey}
            showKey={showKey}
            setShowKey={setShowKey}
            clearApiKey={clearApiKey}
            setClearApiKey={(value) => {
              setClearApiKey(value);
              setEndpointPingResult(null);
            }}
            clearingKey={clearingApiKey || savingProvider}
            onClearKey={() => {
              void handleClearProviderApiKey(configuringProvider.id).then((cleared) => {
                if (!cleared) return;
                setApiKey("");
                setEditingKey(false);
                setShowKey(false);
                setClearApiKey(false);
                setEndpointPingResult(null);
              });
            }}
          />
        )}

        {!isOllama && (
          <ProviderBudgetFields
            inputRef={budgetInputRef}
            hasCap={hasCap}
            setHasCap={setHasCap}
            monthlyBudget={monthlyBudget}
            setMonthlyBudget={setMonthlyBudget}
            currentSpend={currentSpend}
            parsedBudget={parsedBudget}
          />
        )}

        <div className="space-y-2 py-4">
          <div className="flex items-center justify-between gap-2">
            <label htmlFor="provider-base-url" className="text-[13.5px] font-medium text-primary">
              Endpoint URL
            </label>
            <div className="flex items-center gap-3 text-xs">
              {baseUrl && (
                <button
                  type="button"
                  onClick={() => {
                    setBaseUrl("");
                    setEndpointPingResult(null);
                  }}
                  className="text-muted transition-colors hover:text-primary"
                >
                  Reset
                </button>
              )}
              <button
                type="button"
                disabled={cloudBlocked || isTesting}
                onClick={() => void runEndpointPing()}
                className="inline-flex items-center gap-1 text-secondary transition-colors hover:text-primary disabled:cursor-not-allowed disabled:opacity-45"
              >
                {isTesting ? (
                  <Loader2 className="h-3 w-3 animate-spin" strokeWidth={1.75} />
                ) : (
                  <Activity className="h-3 w-3" strokeWidth={1.75} />
                )}
                <span>Ping</span>
              </button>
            </div>
          </div>
          <input
            id="provider-base-url"
            type="url"
            value={baseUrl}
            onChange={(e) => {
              setBaseUrl(e.target.value);
              setEndpointPingResult(null);
            }}
            placeholder={
              isOllama
                ? "http://127.0.0.1:11434"
                : configuringProvider.id === "anthropic"
                  ? "https://api.anthropic.com/v1"
                  : "https://..."
            }
            className="h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
          />
          {endpointPingResult && (
            <p
              role="status"
              className={`font-mono text-xs tabular-nums ${
                endpointPingResult.ok
                  ? "text-mint"
                  : endpointBlocked
                    ? "text-amber"
                    : "text-danger"
              }`}
            >
              {endpointPingResult.ok
                ? `● Connected · ${endpointPingResult.latencyMs} ms`
                : `● ${endpointPingResult.message}`}
            </p>
          )}
        </div>
      </div>

      <ModelCatalogEditor
        provider={configuringProvider}
        models={models}
        savedIds={savedIds}
        baseUrl={draftBaseUrl}
        apiKeyOverride={draftApiKey}
        inTauri={inTauri}
        onChange={setModels}
        disabled={savingProvider}
        cloudBlocked={cloudBlocked}
        syncing={syncing}
        setSyncing={setSyncing}
      />

      {(isDirty || editingKey || confirmDiscard) && (
        <div className="sticky bottom-0 -mx-8 mt-6 flex flex-wrap items-center justify-between gap-3 border-t border-border-subtle bg-canvas/90 px-8 py-3 backdrop-blur">
          <span className="text-xs text-secondary">
            {confirmDiscard ? "Discard unsaved changes?" : "Unsaved changes"}
          </span>
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="secondary"
              disabled={savingProvider}
              onClick={() => {
                if (confirmDiscard) {
                  setConfiguringProvider(null);
                } else {
                  resetForm();
                }
              }}
            >
              {confirmDiscard ? "Discard & leave" : "Discard"}
            </Button>
            {confirmDiscard && (
              <Button
                type="button"
                variant="ghost"
                disabled={savingProvider}
                onClick={() => setConfirmDiscard(false)}
              >
                Keep editing
              </Button>
            )}
            <Button
              type="submit"
              variant="primarySmall"
              disabled={savingProvider || syncing}
            >
              {savingProvider ? "Saving…" : "Save changes"}
            </Button>
          </div>
        </div>
      )}
    </form>
  );
}
