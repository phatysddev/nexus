import { useCallback, useEffect, useRef, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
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
  const toast = useToast();
  const initial = inTauri ? null : BROWSER_PREVIEW_PRIVACY;
  const [settings, setSettings] = useState<PrivacySettings | null>(() => initial);
  const settingsRef = useRef<PrivacySettings | null>(initial);
  const revRef = useRef(0);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const [loading, setLoading] = useState(inTauri);
  const [saving, setSaving] = useState(false);
  const [confirmStop, setConfirmStop] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [stopReport, setStopReport] = useState<EmergencyStopReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!inTauri) {
      setLoading(false);
      return;
    }
    try {
      const loaded = await getPrivacySettings();
      if (revRef.current === 0) {
        settingsRef.current = loaded;
        setSettings(loaded);
      }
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

  function save(updater: (prev: PrivacySettings) => PrivacySettings) {
    const prev = settingsRef.current;
    if (!prev) {
      if (inTauri) toast.error("Privacy settings are not loaded.");
      return;
    }
    const next = updater(prev);
    settingsRef.current = next;
    setSettings(next);
    if (!inTauri) return;

    const rev = ++revRef.current;
    setSaving(true);
    queueRef.current = queueRef.current.then(async () => {
      try {
        const persisted = await updatePrivacySettings(next);
        if (rev === revRef.current) {
          settingsRef.current = persisted;
          setSettings(persisted);
          toast.success("Privacy & autonomy settings saved");
        }
      } catch (e) {
        if (rev === revRef.current) {
          settingsRef.current = prev;
          setSettings(prev);
        }
        toast.error(String(e));
      } finally {
        if (rev === revRef.current) {
          setSaving(false);
        }
      }
    });
  }

  function setAutonomyLevel(level: "manual" | "adaptive" | "autonomous") {
    save((prev) => ({
      ...prev,
      governance: { ...prev.governance, autonomyLevel: level },
    }));
  }

  function setActionPolicy(key: string, policy: "allow" | "ask" | "deny") {
    save((prev) => ({
      ...prev,
      governance: {
        ...prev.governance,
        actionMatrix: { ...prev.governance.actionMatrix, [key]: policy },
      },
    }));
  }

  function updateLimits(patch: Partial<PrivacySettings["governance"]>) {
    const prev = settingsRef.current;
    if (!prev) return;
    const next: PrivacySettings = {
      ...prev,
      governance: { ...prev.governance, ...patch },
    };
    settingsRef.current = next;
    setSettings(next);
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
      toast.error(String(e));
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
    error,
    setAutonomyLevel,
    setActionPolicy,
    updateLimits,
    saveCurrent: () => save((prev) => prev),
    handleEmergencyStop,
  };
}
