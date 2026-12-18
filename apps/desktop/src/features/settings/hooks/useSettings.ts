import { useCallback, useEffect, useState } from "react";
import { findSettingsItem } from "../../../app/routes";
import {
  type ConfigureProviderInput,
  type OllamaModelsResult,
  type ProviderStatus,
  type ProviderTestResult,
  type UpdateMemorySearchSettingsInput,
  type UpdatePrivacyRoutingInput,
} from "../../../types";
import {
  configureProvider,
  isTauriRuntime,
  listOllamaModels,
  openConfigDir,
  testProviderConnection,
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
  const [savingProvider, setSavingProvider] = useState(false);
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
        message: String(err),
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

  async function handleTestConnection(providerId: string) {
    if (!inTauri) {
      setTestResults((prev) => ({
        ...prev,
        [providerId]: {
          provider: providerId,
          ok: false,
          statusCode: null,
          latencyMs: 0,
          keySource: null,
          maskedKey: null,
          message: "Testing connections requires the Tauri desktop runtime.",
        },
      }));
      return;
    }

    setTestingProvider(providerId);
    try {
      const result = await testProviderConnection(providerId);
      setTestResults((prev) => ({ ...prev, [providerId]: result }));
      if (providerId === "ollama") {
        await refreshOllamaModels();
      }
      await onRefreshTelemetry();
    } catch (err) {
      setTestResults((prev) => ({
        ...prev,
        [providerId]: {
          provider: providerId,
          ok: false,
          statusCode: null,
          latencyMs: 0,
          keySource: null,
          maskedKey: null,
          message: String(err),
        },
      }));
    } finally {
      setTestingProvider(null);
    }
  }

  async function handleUpdatePrivacyRouting(input: UpdatePrivacyRoutingInput) {
    if (!inTauri) return;
    setSavingRouting(true);
    setRoutingError(null);
    try {
      await updatePrivacyRoutingFlags(input);
      await onRefreshTelemetry();
    } catch (err) {
      setRoutingError(String(err));
    } finally {
      setSavingRouting(false);
    }
  }

  async function handleConfigureProvider(input: ConfigureProviderInput) {
    if (!inTauri) return;
    setSavingProvider(true);
    setProviderSaveError(null);
    try {
      await configureProvider(input);
      await onRefreshTelemetry();
      if (input.provider === "ollama") {
        await refreshOllamaModels();
      }
      setConfiguringProvider(null);
    } catch (err) {
      setProviderSaveError(String(err));
    } finally {
      setSavingProvider(false);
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
    } catch (err) {
      setMemorySearchError(String(err));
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
    setConfiguringProvider,
    savingProvider,
    providerSaveError,
    setProviderSaveError,
    savingMemorySearch,
    memorySearchError,
    refreshOllamaModels,
    handleOpenConfigFolder,
    handleTestConnection,
    handleUpdatePrivacyRouting,
    handleConfigureProvider,
    handleUpdateMemorySearch,
  };
}

export type SettingsModel = ReturnType<typeof useSettings>;
