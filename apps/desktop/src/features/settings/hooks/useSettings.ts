import { useState } from "react";
import { findSettingsItem } from "../../../app/routes";
import { type ProviderTestResult } from "../../../types";
import { isTauriRuntime, openConfigDir, testProviderConnection } from "../api";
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

  return {
    activeSection, onSelectSection, coreVersion, budget,
    providersStatus, onRefreshTelemetry, currentItem, inTauri,
    testingProvider, testResults, handleOpenConfigFolder, handleTestConnection,
  };
}

export type SettingsModel = ReturnType<typeof useSettings>;
