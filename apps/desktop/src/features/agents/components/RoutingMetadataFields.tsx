import { useState } from "react";
import { Button, ToggleSwitch } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import type { RoutingDecision } from "../../../types/chat";
import { RoutingScores } from "../../chat/components/RoutingDetails";
import { isTauriRuntime, previewAgentRoute } from "../api";
import type { RoutingMetadataForm } from "../hooks/useRoutingMetadata";

const field = "w-full rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs text-primary";

export function RoutingMetadataFields({ form }: { form: RoutingMetadataForm }) {
  return (
    <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-4">
      <div className="space-y-2">
        <label className="block text-xs font-medium text-primary" htmlFor="agent-routing-tags">Routing Tags</label>
        <div className="flex gap-2">
          <input id="agent-routing-tags" className={field} value={form.tagInput}
            placeholder="Add a tag or alias in any language"
            onChange={(event) => form.setTagInput(event.target.value)}
            onKeyDown={(event) => {
              if (event.nativeEvent.isComposing || event.key !== "Enter") return;
              event.preventDefault();
              form.addTags();
            }} />
          <Button variant="draft" onClick={form.addTags} disabled={!form.tagInput.trim()}>Add</Button>
        </div>
        <div className="flex flex-wrap gap-1.5">
          {form.routingTags.map((tag) => (
            <button key={tag} type="button" aria-label={`Remove tag ${tag}`}
              className="rounded-full bg-mint-bg px-2 py-0.5 text-[11px] text-mint"
              onClick={() => form.setRoutingTags((tags) => tags.filter((item) => item !== tag))}>
              {tag} ×
            </button>
          ))}
        </div>
      </div>
      <label className="block space-y-1 text-xs text-secondary">
        <span>Avoid / Negative Examples (optional)</span>
        <textarea className={field} rows={2} placeholder="One prompt per line"
          value={form.negativeExamples} onChange={(event) => form.setNegativeExamples(event.target.value)} />
      </label>
      <ToggleSwitch checked={form.autoRouteEnabled} onChange={form.setAutoRouteEnabled} label="Allow automatic routing" />
      <RoutingTest />
    </section>
  );
}

export function RoutingMetadataPreview({ form }: { form: RoutingMetadataForm }) {
  return (
    <div className="space-y-1.5 text-[11px] text-muted">
      <p>Local vector index: <span className={form.vectorReady ? "text-mint" : "text-secondary"}>
        {form.vectorReady ? "Ready" : "Pending"}
      </span></p>
      <p className="break-words">Routing Tags: {form.metadata.routingTags.join(" · ") || "—"}</p>
    </div>
  );
}

function RoutingTest() {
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
    <details className="border-t border-border-subtle pt-2 text-xs text-secondary">
      <summary className="cursor-pointer text-primary">Test routing</summary>
      <p className="my-2 text-[11px] text-muted">Tests the saved agent catalog with the configured decision model.</p>
      <div className="flex gap-2">
        <input className={field} aria-label="Routing test prompt" value={prompt} onChange={(event) => setPrompt(event.target.value)} />
        <Button variant="draft" disabled={busy || !prompt.trim() || !isTauriRuntime()} onClick={() => void test()}>
          {busy ? "Testing…" : "Test"}
        </Button>
      </div>
      {error && <p className="mt-2 text-danger">{error}</p>}
      {decision && <div className="mt-2 space-y-2">
        <p>Result: {decision.selectedAgentName ?? "General chat"}</p>
        <RoutingScores decision={decision} />
      </div>}
    </details>
  );
}
