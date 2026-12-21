import { useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { RoutingDecision } from "../../../types/chat";
import { previewAgentRoute } from "../api";

export function useRoutingPreview(localOnly?: boolean) {
  const [prompt, setPrompt] = useState("");
  const [decision, setDecision] = useState<RoutingDecision | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function test() {
    setBusy(true);
    setDecision(null);
    setError("");
    try {
      setDecision(await previewAgentRoute(prompt.trim(), localOnly));
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setBusy(false);
    }
  }

  function updatePrompt(next: string) {
    setPrompt(next);
    setDecision(null);
    setError("");
  }

  return { prompt, updatePrompt, decision, error, busy, test };
}
