import { useEffect, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { AutoRoutingSettings } from "../../../types/chat";
import { getAutoRouting, isTauriRuntime, reindexAgentRouting, updateAutoRouting } from "../api";

export function useAutoRoutingSettings() {
  const [settings, setSettings] = useState<AutoRoutingSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    void getAutoRouting().then(
      (loaded) => { if (!disposed) setSettings(loaded); },
      (reason: unknown) => { if (!disposed) setError(redactSecrets(String(reason))); },
    );
    return () => { disposed = true; };
  }, []);

  function update(change: Partial<AutoRoutingSettings>) {
    setSettings((previous) => previous && { ...previous, ...change });
    setStatus("");
  }

  async function save() {
    if (!settings) return;
    setBusy(true);
    setError("");
    try {
      setSettings(await updateAutoRouting({
        ...settings,
        decisionProvider: settings.decisionProvider?.trim() || null,
        decisionModel: settings.decisionModel?.trim() || null,
      }));
      setStatus("Routing settings saved.");
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setBusy(false);
    }
  }

  async function reindex() {
    setBusy(true);
    setError("");
    try {
      const report = await reindexAgentRouting();
      setStatus(`${report.documentsChanged} documents updated · ${report.vectorsAdded} vectors added`);
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setBusy(false);
    }
  }

  return { settings, busy, status, error, update, save, reindex };
}
