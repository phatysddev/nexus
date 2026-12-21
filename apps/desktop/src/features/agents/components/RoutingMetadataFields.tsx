import { Button, ToggleSwitch } from "../../../components/ui";
import { RoutingTestForm } from "./RoutingTestForm";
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
      <details className="border-t border-border-subtle pt-2">
        <summary className="cursor-pointer text-xs text-primary">Test routing</summary>
        <div className="mt-2"><RoutingTestForm /></div>
      </details>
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
