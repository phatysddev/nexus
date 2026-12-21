import { useEffect, useState } from "react";
import type {
  UpdateCheckResult,
  UpdateConfig,
  UpdateProgressEvent,
} from "../../../types";
import {
  checkForUpdates,
  downloadAndInstallUpdate,
  getUpdateSettings,
  isTauriRuntime,
  restartApp,
  subscribe,
  updateUpdateSettings,
} from "../api";

export function useUpdater() {
  const inTauri = isTauriRuntime();
  const [settings, setSettings] = useState<UpdateConfig>({
    channel: "stable",
    autoCheckOnStartup: true,
    endpointOverride: null,
  });
  const [checkResult, setCheckResult] = useState<UpdateCheckResult | null>(null);
  const [checking, setChecking] = useState(false);
  const [downloading, setDownloading] = useState(false);
  const [readyToRestart, setReadyToRestart] = useState(false);
  const [progress, setProgress] = useState<UpdateProgressEvent | null>(null);
  const [notesOpen, setNotesOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!inTauri) return;
    let active = true;
    void getUpdateSettings()
      .then((cfg) => {
        if (!active) return;
        setSettings(cfg);
        if (cfg.autoCheckOnStartup) {
          void checkForUpdates(false)
            .then((res) => {
              if (active) setCheckResult(res);
            })
            .catch(() => {});
        }
      })
      .catch(() => {});
    const offProgress = subscribe("updater:progress", (ev) => {
      setProgress(ev);
      if (ev.finished) {
        setDownloading(false);
        setReadyToRestart(true);
      }
    });
    return () => {
      active = false;
      offProgress();
    };
  }, [inTauri]);

  async function saveSettings(next: UpdateConfig) {
    setSettings(next);
    if (!inTauri) return;
    setSaving(true);
    setError(null);
    try {
      setSettings(await updateUpdateSettings(next));
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleCheckManual() {
    if (!inTauri) return;
    setChecking(true);
    setError(null);
    try {
      setCheckResult(await checkForUpdates(true));
      setReadyToRestart(false);
      setProgress(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setChecking(false);
    }
  }

  async function handleInstallAndRestart() {
    if (!inTauri) return;
    if (readyToRestart) {
      await restartApp();
      return;
    }
    setDownloading(true);
    setError(null);
    setProgress({
      downloadedBytes: 0,
      totalBytes: null,
      percent: 0,
      finished: false,
    });
    try {
      await downloadAndInstallUpdate();
      setReadyToRestart(true);
      await restartApp();
    } catch (e) {
      setDownloading(false);
      setProgress(null);
      setError(
        String(e) === "blockedByLocalOnly"
          ? "Downloads are paused by Local-only mode."
          : String(e),
      );
    }
  }

  return {
    settings,
    checkResult,
    checking,
    downloading,
    readyToRestart,
    progress,
    notesOpen,
    setNotesOpen,
    saving,
    error,
    saveSettings,
    handleCheckManual,
    handleInstallAndRestart,
  };
}
