import { useState } from "react";
import { Button } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import type { RoutingDecision } from "../../../types/chat";
import { RoutingScores } from "../../chat/components/RoutingDetails";
import { isTauriRuntime, previewAgentRoute } from "../api";

const field = "min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface-recessed px-3 py-2 text-xs text-primary placeholder:text-muted";

export function RoutingTestForm() {
  const [prompt, setPrompt] = useState("");
  const [decision, setDecision] = useState<RoutingDecision | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function test() {
    setBusy(true);
    setDecision(null);
    setError("");
    try {
      setDecision(await previewAgentRoute(prompt.trim()));
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="text-xs text-secondary">
      <p className="mb-2 text-[11px] text-secondary">Preview how the saved catalog routes a prompt.</p>
      <div className="flex gap-2">
        <input className={field} aria-label="Routing test prompt" placeholder="Enter a prompt" value={prompt}
          onChange={(event) => {
            setPrompt(event.target.value);
            setDecision(null);
            setError("");
          }}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.nativeEvent.isComposing) return;
            event.preventDefault();
            if (!busy && prompt.trim() && isTauriRuntime()) void test();
          }}
          disabled={busy} />
        <Button variant="draft" disabled={busy || !prompt.trim() || !isTauriRuntime()} onClick={() => void test()}>
          {busy ? "Testing…" : "Preview"}
        </Button>
      </div>
      {!isTauriRuntime() && <p className="mt-2 text-muted">Available in the desktop app.</p>}
      {error && <p role="alert" className="mt-2 text-danger">{error}</p>}
      {decision && <div className="mt-2 space-y-2">
        <p>Result: {decision.selectedAgentName ?? "General chat"}</p>
        <RoutingScores decision={decision} />
      </div>}
    </div>
  );
}
