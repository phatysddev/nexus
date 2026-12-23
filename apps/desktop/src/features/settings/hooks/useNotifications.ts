import { useCallback, useEffect, useState } from "react";
import { type NotificationsConfig, type NotificationTestResult } from "../../../types";
import { getNotificationsConfig, isTauriRuntime, sendTestNotification, updateNotificationsConfig } from "../api";
import { BROWSER_PREVIEW_NOTIFICATIONS } from "../browserPreviewDefaults";

export function useNotifications() {
  const inTauri = isTauriRuntime();
  const [cfg, setCfg] = useState<NotificationsConfig | null>(() => inTauri ? null : BROWSER_PREVIEW_NOTIFICATIONS);
  const [loading, setLoading] = useState(inTauri);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<NotificationTestResult | null>(
    null,
  );
  const [saveNotice, setSaveNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadConfig = useCallback(async () => {
    if (!inTauri) {
      setLoading(false);
      return;
    }
    setLoading(true);
    try {
      setCfg(await getNotificationsConfig());
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void loadConfig();
  }, [loadConfig]);

  async function savePatch(next: NotificationsConfig) {
    if (!cfg) return;
    setCfg(next);
    setSaveNotice(null);
    setError(null);
    if (!inTauri) return;
    setSaving(true);
    try {
      const persisted = await updateNotificationsConfig(next);
      setCfg(persisted);
      setSaveNotice("Saved to config.jsonc");
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleSendTest() {
    setError(null);
    if (!inTauri) {
      setTestResult({
        delivered: false,
        suppressedByQuietHours: false,
        message: "OS notifications require the Tauri desktop runtime.",
      });
      return;
    }
    setTesting(true);
    try {
      setTestResult(await sendTestNotification());
    } catch (e) {
      setError(String(e));
    } finally {
      setTesting(false);
    }
  }

  return {
    cfg, loading, saving, testing,
    testResult, saveNotice, error, savePatch,
    handleSendTest,
  };
}

export type NotificationsModel = ReturnType<typeof useNotifications> & { cfg: NotificationsConfig };
