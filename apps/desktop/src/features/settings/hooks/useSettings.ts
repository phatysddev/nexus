import { useCallback, useEffect, useRef, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import { useToast } from "../../../app/ToastProvider";
import { findSettingsItem } from "../../../app/routes";
import {
  type CatalogModel,
  type ModelCapability,
  type ConfigureProviderInput,
  type OllamaModelsResult,
  type ProviderStatus,
  type ProvidersStatus,
  type ProviderTestResult,
  type UpdateBudgetGuardInput,
  type UpdateMemorySearchSettingsInput,
  type UpdatePrivacyRoutingInput,
} from "../../../types";
import {
  clearProviderApiKey,
  configureProvider,
  isTauriRuntime,
  listOllamaModels,
  openConfigDir,
  testProviderConnection,
  updateBudgetGuardConfig,
  updateMemorySearchSettings,
  updatePrivacyRoutingFlags,
} from "../api";
import { type SettingsLayoutProps } from "../settings";

export function useSettings({
  activeSection,
  onSelectSection,
  coreVersion,
  budget,
  providersStatus,
  onRefreshTelemetry,
}: SettingsLayoutProps) {
  const currentItem = findSettingsItem(activeSection);
  const toast = useToast();
  const inTauri = isTauriRuntime();
  const [providersState, setProvidersState] = useState<ProvidersStatus | null>(providersStatus);
  const providersRef = useRef<ProvidersStatus | null>(providersStatus);
  const pendingMutationsRef = useRef(0);
  const routingRevRef = useRef(0);
  const routingQueueRef = useRef<Promise<void>>(Promise.resolve());
  const budgetRevRef = useRef(0);
  const budgetQueueRef = useRef<Promise<void>>(Promise.resolve());
  const memoryRevRef = useRef(0);
  const memoryQueueRef = useRef<Promise<void>>(Promise.resolve());

  useEffect(() => {
    if (pendingMutationsRef.current > 0) return;
    providersRef.current = providersStatus;
    setProvidersState(providersStatus);
  }, [providersStatus]);

  function commitProvidersLocal(next: ProvidersStatus | null) {
    providersRef.current = next;
    setProvidersState(next);
  }
  const [testingProvider, setTestingProvider] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<
    Record<string, ProviderTestResult>
  >({});
  const [ollamaModels, setOllamaModels] = useState<OllamaModelsResult | null>(
    null,
  );
  const [loadingOllama, setLoadingOllama] = useState(false);
  const [savingRouting, setSavingRouting] = useState(false);
  const [routingError, setRoutingError] = useState<string | null>(null);
  const [configuringProvider, setConfiguringProvider] =
    useState<ProviderStatus | null>(null);
  const [catalogSeed, setCatalogSeed] = useState<CatalogModel | null>(null);
  const [focusBudgetOnOpen, setFocusBudgetOnOpen] = useState(false);
  const [savingProvider, setSavingProvider] = useState(false);
  const [clearingApiKey, setClearingApiKey] = useState(false);
  const [savingBudgetGuard, setSavingBudgetGuard] = useState(false);
  const [providerSaveError, setProviderSaveError] = useState<string | null>(
    null,
  );
  const [savingMemorySearch, setSavingMemorySearch] = useState(false);
  const [memorySearchError, setMemorySearchError] = useState<string | null>(
    null,
  );

  const refreshOllamaModels = useCallback(async () => {
    if (!inTauri) return;
    setLoadingOllama(true);
    try {
      const res = await listOllamaModels();
      setOllamaModels(res);
    } catch (err) {
      setOllamaModels({
        available: false,
        baseUrl: "http://127.0.0.1:11434",
        models: [],
        message: redactSecrets(String(err)),
      });
    } finally {
      setLoadingOllama(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void refreshOllamaModels();
  }, [refreshOllamaModels]);

  async function handleOpenConfigFolder() {
    if (!inTauri) return;
    await openConfigDir().catch(() => {});
  }

  async function handleTestConnection(
    providerId: string,
    options?: { baseUrl?: string | null; apiKeyOverride?: string | null },
  ): Promise<ProviderTestResult | null> {
    if (!inTauri) {
      const result: ProviderTestResult = {
        provider: providerId,
        ok: false,
        statusCode: null,
        latencyMs: 0,
        keySource: null,
        maskedKey: null,
        message: "Testing connections requires the Tauri desktop runtime.",
      };
      setTestResults((prev) => ({
        ...prev,
        [providerId]: result,
      }));
      return result;
    }

    setTestingProvider(providerId);
    try {
      const result = await testProviderConnection(providerId, options);
      setTestResults((prev) => ({ ...prev, [providerId]: result }));
      if (providerId === "ollama") {
        await refreshOllamaModels();
      }
      await onRefreshTelemetry();
      return result;
    } catch (err) {
      const result: ProviderTestResult = {
        provider: providerId,
        ok: false,
        statusCode: null,
        latencyMs: 0,
        keySource: null,
        maskedKey: null,
        message: redactSecrets(String(err)),
      };
      setTestResults((prev) => ({
        ...prev,
        [providerId]: result,
      }));
      return result;
    } finally {
      setTestingProvider(null);
    }
  }

  function handleUpdatePrivacyRouting(input: UpdatePrivacyRoutingInput) {
    if (!inTauri) return;
    const prev = providersRef.current;
    if (prev) {
      const next: ProvidersStatus = {
        ...prev,
        privacy: {
          ...prev.privacy,
          ...(input.cloudModelUsage !== undefined
            ? { cloudModelUsage: input.cloudModelUsage }
            : {}),
          ...(input.localOnlyRequests !== undefined
            ? { localOnlyRequests: input.localOnlyRequests }
            : {}),
        },
        models: {
          ...prev.models,
          ...(input.primaryModel !== undefined ? { primary: input.primaryModel } : {}),
          ...(input.planningModel !== undefined ? { planning: input.planningModel } : {}),
          ...(input.imageGenModel !== undefined ? { imageGen: input.imageGenModel } : {}),
          ...(input.triageModel !== undefined ? { triage: input.triageModel } : {}),
          ...(input.fallbackModel !== undefined ? { fallback: input.fallbackModel } : {}),
          ...(input.imageFallbackModel !== undefined
            ? { imageFallback: input.imageFallbackModel }
            : {}),
        },
        routing: {
          ...prev.routing,
          ...(input.localInference !== undefined
            ? { localInference: input.localInference }
            : {}),
        },
      };
      commitProvidersLocal(next);
    }

    const rev = ++routingRevRef.current;
    pendingMutationsRef.current += 1;
    setSavingRouting(true);
    setRoutingError(null);

    routingQueueRef.current = routingQueueRef.current.then(async () => {
      try {
        const saved = await updatePrivacyRoutingFlags(input);
        if (rev === routingRevRef.current) {
          commitProvidersLocal(saved);
          await onRefreshTelemetry(saved);
          toast.success("Privacy & routing preferences saved");
        }
      } catch (err) {
        if (rev === routingRevRef.current && prev) {
          commitProvidersLocal(prev);
        }
        const message = redactSecrets(String(err));
        setRoutingError(message);
        toast.error(message);
      } finally {
        pendingMutationsRef.current = Math.max(0, pendingMutationsRef.current - 1);
        if (rev === routingRevRef.current) {
          setSavingRouting(false);
        }
      }
    });
  }

  function openProviderConfig(
    provider: ProviderStatus,
    options?: { focusBudget?: boolean; modelId?: string; capability?: ModelCapability },
  ) {
    setFocusBudgetOnOpen(Boolean(options?.focusBudget));
    setCatalogSeed(options?.modelId ? {
      id: options.modelId,
      capabilities: [options.capability ?? "text"],
    } : null);
    setConfiguringProvider(provider);
  }

  function handleUpdateBudgetGuard(input: UpdateBudgetGuardInput) {
    if (!inTauri) return;
    const prev = providersRef.current;
    if (prev) {
      commitProvidersLocal({
        ...prev,
        budget: {
          ...prev.budget,
          ...(input.enabled !== undefined ? { enabled: input.enabled } : {}),
          ...(input.billingCycleDay !== undefined
            ? { billingCycleDay: input.billingCycleDay }
            : {}),
          ...(input.downgradeAtPercent !== undefined
            ? { downgradeAtPercent: input.downgradeAtPercent }
            : {}),
          ...(input.pauseBackgroundAtPercent !== undefined
            ? { pauseBackgroundAtPercent: input.pauseBackgroundAtPercent }
            : {}),
          ...(input.onLimitReached !== undefined
            ? { onLimitReached: input.onLimitReached }
            : {}),
        },
      });
    }

    const rev = ++budgetRevRef.current;
    pendingMutationsRef.current += 1;
    setSavingBudgetGuard(true);

    budgetQueueRef.current = budgetQueueRef.current.then(async () => {
      try {
        await updateBudgetGuardConfig(input);
        if (rev === budgetRevRef.current) {
          await onRefreshTelemetry();
          toast.success("Budget Guard settings saved");
        }
      } catch (err) {
        if (rev === budgetRevRef.current && prev) {
          commitProvidersLocal(prev);
        }
        toast.error(redactSecrets(String(err)));
      } finally {
        pendingMutationsRef.current = Math.max(0, pendingMutationsRef.current - 1);
        if (rev === budgetRevRef.current) {
          setSavingBudgetGuard(false);
        }
      }
    });
  }

  async function handleConfigureProvider(input: ConfigureProviderInput) {
    if (!inTauri) return;
    setSavingProvider(true);
    setProviderSaveError(null);
    try {
      const saved = await configureProvider(input);
      setCatalogSeed(null);
      setConfiguringProvider(saved.providers.find((provider) => provider.id === input.provider) ?? null);
      await onRefreshTelemetry(saved);
      if (input.provider === "ollama") {
        await refreshOllamaModels();
      }
      toast.success(`Saved ${input.provider} configuration`);
    } catch (err) {
      const message = redactSecrets(String(err));
      setProviderSaveError(message);
      toast.error(message);
    } finally {
      setSavingProvider(false);
    }
  }

  async function handleClearProviderApiKey(providerId: string): Promise<boolean> {
    if (!inTauri) return false;
    setClearingApiKey(true);
    setProviderSaveError(null);
    try {
      const saved = await clearProviderApiKey(providerId);
      setConfiguringProvider(
        saved.providers.find((provider) => provider.id === providerId) ?? null,
      );
      await onRefreshTelemetry(saved);
      toast.success(`Cleared stored API key for ${providerId}`);
      return true;
    } catch (err) {
      const message = redactSecrets(String(err));
      setProviderSaveError(message);
      toast.error(message);
      return false;
    } finally {
      setClearingApiKey(false);
    }
  }

  function handleUpdateMemorySearch(
    input: UpdateMemorySearchSettingsInput,
  ) {
    if (!inTauri) return;
    const prev = providersRef.current;
    if (prev) {
      commitProvidersLocal({
        ...prev,
        memory: {
          ...prev.memory,
          ...(input.semanticSearchEnabled !== undefined
            ? { semanticSearchEnabled: input.semanticSearchEnabled }
            : {}),
          ...(input.embeddingProvider !== undefined
            ? { embeddingProvider: input.embeddingProvider }
            : {}),
          ...(input.embeddingModel !== undefined
            ? { embeddingModel: input.embeddingModel }
            : {}),
          ...(input.clearEmbeddingModel ? { embeddingModel: null } : {}),
          ...(input.topK !== undefined ? { topK: input.topK } : {}),
        },
      });
    }

    const rev = ++memoryRevRef.current;
    pendingMutationsRef.current += 1;
    setSavingMemorySearch(true);
    setMemorySearchError(null);

    memoryQueueRef.current = memoryQueueRef.current.then(async () => {
      try {
        await updateMemorySearchSettings(input);
        if (rev === memoryRevRef.current) {
          await onRefreshTelemetry();
          toast.success("Memory search settings saved");
        }
      } catch (err) {
        if (rev === memoryRevRef.current && prev) {
          commitProvidersLocal(prev);
        }
        const message = redactSecrets(String(err));
        setMemorySearchError(message);
        toast.error(message);
      } finally {
        pendingMutationsRef.current = Math.max(0, pendingMutationsRef.current - 1);
        if (rev === memoryRevRef.current) {
          setSavingMemorySearch(false);
        }
      }
    });
  }

  return {
    activeSection,
    onSelectSection,
    coreVersion,
    budget,
    providersStatus: providersState,
    onRefreshTelemetry,
    currentItem,
    inTauri,
    testingProvider,
    testResults,
    ollamaModels,
    loadingOllama,
    savingRouting,
    routingError,
    configuringProvider,
    catalogSeed,
    setConfiguringProvider,
    focusBudgetOnOpen,
    setFocusBudgetOnOpen,
    openProviderConfig,
    savingProvider,
    clearingApiKey,
    savingBudgetGuard,
    providerSaveError,
    setProviderSaveError,
    savingMemorySearch,
    memorySearchError,
    refreshOllamaModels,
    handleOpenConfigFolder,
    handleTestConnection,
    handleUpdatePrivacyRouting,
    handleUpdateBudgetGuard,
    handleConfigureProvider,
    handleClearProviderApiKey,
    handleUpdateMemorySearch,
  };
}

export type SettingsModel = ReturnType<typeof useSettings>;
