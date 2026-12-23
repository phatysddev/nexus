import { useCallback, useEffect, useState } from "react";
import type { EmergencyStopReport, PrivacySettings } from "../../../types";
import {
  emergencyStopAll,
  getPrivacySettings,
  isTauriRuntime,
  subscribe,
  updatePrivacySettings,
} from "../api";
import { BROWSER_PREVIEW_PRIVACY } from "../browserPreviewDefaults";

export function usePrivacySettings() {
  const inTauri = isTauriRuntime();
  const [settings, setSettings] = useState<PrivacySettings | null>(() => inTauri ? null : BROWSER_PREVIEW_PRIVACY);
  const [loading, setLoading] = useState(inTauri);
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
    if (inTauri && !settings) { setError("Privacy settings are not loaded."); return; }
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
    if (!settings) return;
    void save({
      ...settings,
      governance: { ...settings.governance, autonomyLevel: level },
    });
  }

  function setActionPolicy(key: string, policy: "allow" | "ask" | "deny") {
    if (!settings) return;
    void save({
      ...settings,
      governance: {
        ...settings.governance,
        actionMatrix: { ...settings.governance.actionMatrix, [key]: policy },
      },
    });
  }

  function updateLimits(patch: Partial<PrivacySettings["governance"]>) {
    setSettings((prev) => prev && ({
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
    saveCurrent: () => { if (settings) void save(settings); },
    handleEmergencyStop,
  };
}
