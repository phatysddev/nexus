import { useCallback, useEffect, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import { useToast } from "../../../app/ToastProvider";
import { findSettingsItem } from "../../../app/routes";
import {
  type CatalogModel,
  type ModelCapability,
  type ConfigureProviderInput,
  type OllamaModelsResult,
  type ProviderStatus,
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

  async function handleUpdatePrivacyRouting(input: UpdatePrivacyRoutingInput) {
    if (!inTauri) return;
    setSavingRouting(true);
    setRoutingError(null);
    try {
      const saved = await updatePrivacyRoutingFlags(input);
      await onRefreshTelemetry(saved);
      toast.success("Privacy & routing preferences saved");
    } catch (err) {
      const message = redactSecrets(String(err));
      setRoutingError(message);
      toast.error(message);
    } finally {
      setSavingRouting(false);
    }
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

  async function handleUpdateBudgetGuard(input: UpdateBudgetGuardInput) {
    if (!inTauri) return;
    setSavingBudgetGuard(true);
    try {
      await updateBudgetGuardConfig(input);
      await onRefreshTelemetry();
      toast.success("Budget Guard settings saved");
    } catch (err) {
      toast.error(redactSecrets(String(err)));
    } finally {
      setSavingBudgetGuard(false);
    }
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

  async function handleUpdateMemorySearch(
    input: UpdateMemorySearchSettingsInput,
  ) {
    if (!inTauri) return;
    setSavingMemorySearch(true);
    setMemorySearchError(null);
    try {
      await updateMemorySearchSettings(input);
      await onRefreshTelemetry();
      toast.success("Memory search settings saved");
    } catch (err) {
      const message = redactSecrets(String(err));
      setMemorySearchError(message);
      toast.error(message);
    } finally {
      setSavingMemorySearch(false);
    }
  }

  return {
    activeSection,
    onSelectSection,
    coreVersion,
    budget,
    providersStatus,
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
