import { useCallback, useEffect, useState } from "react";
import type { EmergencyStopReport, PrivacySettings } from "../../../types";
import {
  emergencyStopAll,
  getPrivacySettings,
  isTauriRuntime,
  subscribe,
  updatePrivacySettings,
} from "../api";

const DEFAULT_PRIVACY: PrivacySettings = {
  governance: {
    autonomyLevel: "adaptive",
    actionMatrix: {
      local_file_read: "allow",
      local_file_write: "ask",
      terminal_shell: "ask",
      git_operations: "ask",
      external_cloud_read: "allow",
      external_cloud_write: "ask",
    },
    maxToolCalls: 12,
    maxDurationMins: 30,
  },
  budget: {
    enabled: true,
    billingCycleDay: 1,
    downgradeAtPercent: 75,
    pauseBackgroundAtPercent: 90,
    onLimitReached: "downgrade_triage",
    monthlyUsd: {},
    downgradeThreshold: 0.75,
    pauseThreshold: 0.9,
  },
};

export function usePrivacySettings() {
  const inTauri = isTauriRuntime();
  const [settings, setSettings] = useState<PrivacySettings>(DEFAULT_PRIVACY);
  const [loading, setLoading] = useState(inTauri);
  const [loaded, setLoaded] = useState(false);
  const [saving, setSaving] = useState(false);
  const [confirmStop, setConfirmStop] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [stopReport, setStopReport] = useState<EmergencyStopReport | null>(
    null,
  );
  const [banner, setBanner] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!inTauri) {
      setLoading(false);
      return;
    }
    try {
      setSettings(await getPrivacySettings());
      setLoaded(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (!inTauri) return;
    return subscribe("runtime:emergency_stopped", (report) => {
      setStopReport(report);
    });
  }, [inTauri]);

  async function save(next: PrivacySettings) {
    if (inTauri && !loaded) { setError("Privacy settings are not loaded."); return; }
    setSettings(next);
    if (!inTauri) return;
    setSaving(true);
    setError(null);
    setBanner(null);
    try {
      const persisted = await updatePrivacySettings(next);
      setSettings(persisted);
      setBanner("Privacy & autonomy policies saved to config.jsonc.");
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  function setAutonomyLevel(level: "manual" | "adaptive" | "autonomous") {
    void save({
      ...settings,
      governance: { ...settings.governance, autonomyLevel: level },
    });
  }

  function setActionPolicy(key: string, policy: "allow" | "ask" | "deny") {
    void save({
      ...settings,
      governance: {
        ...settings.governance,
        actionMatrix: { ...settings.governance.actionMatrix, [key]: policy },
      },
    });
  }

  function updateLimits(patch: Partial<PrivacySettings["governance"]>) {
    setSettings((prev) => ({
      ...prev,
      governance: { ...prev.governance, ...patch },
    }));
  }

  async function handleEmergencyStop() {
    if (!inTauri) return;
    setStopping(true);
    setError(null);
    try {
      const report = await emergencyStopAll();
      setStopReport(report);
      setConfirmStop(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setStopping(false);
    }
  }

  return {
    settings,
    loading,
    saving,
    confirmStop,
    setConfirmStop,
    stopping,
    stopReport,
    banner,
    error,
    setAutonomyLevel,
    setActionPolicy,
    updateLimits,
    saveCurrent: () => void save(settings),
    handleEmergencyStop,
  };
}
