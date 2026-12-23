import { useCallback, useEffect, useRef, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import { type NotificationsConfig, type NotificationTestResult } from "../../../types";
import { getNotificationsConfig, isTauriRuntime, sendTestNotification, updateNotificationsConfig } from "../api";
import { BROWSER_PREVIEW_NOTIFICATIONS } from "../browserPreviewDefaults";

export function useNotifications() {
  const inTauri = isTauriRuntime();
  const toast = useToast();
  const initial = inTauri ? null : BROWSER_PREVIEW_NOTIFICATIONS;
  const [cfg, setCfg] = useState<NotificationsConfig | null>(() => initial);
  const cfgRef = useRef<NotificationsConfig | null>(initial);
  const revRef = useRef(0);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const [loading, setLoading] = useState(inTauri);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<NotificationTestResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadConfig = useCallback(async () => {
    if (!inTauri) {
      setLoading(false);
      return;
    }
    setLoading(true);
    try {
      const loaded = await getNotificationsConfig();
      if (revRef.current === 0) {
        cfgRef.current = loaded;
        setCfg(loaded);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void loadConfig();
  }, [loadConfig]);

  function patchConfig(updater: (prev: NotificationsConfig) => NotificationsConfig) {
    const prev = cfgRef.current;
    if (!prev) return;
    const next = updater(prev);
    cfgRef.current = next;
    setCfg(next);
    setError(null);
    if (!inTauri) return;

    const rev = ++revRef.current;
    setSaving(true);
    queueRef.current = queueRef.current.then(async () => {
      try {
        const persisted = await updateNotificationsConfig(next);
        if (rev === revRef.current) {
          cfgRef.current = persisted;
          setCfg(persisted);
          toast.success("Notification preferences saved");
        }
      } catch (e) {
        if (rev === revRef.current) {
          cfgRef.current = prev;
          setCfg(prev);
        }
        toast.error(String(e));
      } finally {
        if (rev === revRef.current) {
          setSaving(false);
        }
      }
    });
  }

  function savePatch(next: NotificationsConfig) {
    patchConfig(() => next);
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
      toast.error(String(e));
    } finally {
      setTesting(false);
    }
  }

  return {
    cfg,
    loading,
    saving,
    testing,
    testResult,
    error,
    patchConfig,
    savePatch,
    handleSendTest,
  };
}

export type NotificationsModel = ReturnType<typeof useNotifications> & { cfg: NotificationsConfig };
