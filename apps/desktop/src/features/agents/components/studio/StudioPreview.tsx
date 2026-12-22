import { useEffect, useState } from "react";
import { Section, Select } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import { previewAgentMarkdown } from "../../api";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { AgentCard } from "../AgentCard";

export function MarkdownPreview({ model }: { model: StudioModel }) {
  const [result, setResult] = useState<{ request: string; markdown?: string; error?: string }>();
  const [open, setOpen] = useState(false);
  const [enabled, setEnabled] = useState("true");
  const payload = JSON.stringify(model.input(enabled === "true"));
  const { valid, inTauri, input } = model;

  useEffect(() => {
    if (!open || !valid || !inTauri) return;
    let active = true;
    const timer = window.setTimeout(() => {
      void previewAgentMarkdown(input(enabled === "true")).then((markdown) => {
        if (active) setResult({ request: payload, markdown });
      }).catch((reason) => {
        if (active) setResult({ request: payload, error: redactSecrets(String(reason)) });
      });
    }, 180);
    return () => { active = false; window.clearTimeout(timer); };
  }, [open, valid, inTauri, payload, input, enabled]);

  return <details id="studio-markdown" open={open} className="studio-disclosure" onToggle={(e) => setOpen(e.currentTarget.open)}>
    <summary className="cursor-pointer rounded-lg py-1.5 text-[13px] font-medium text-primary">View .md file preview</summary>
    <div className="mt-2 space-y-2">
      <p className="wrap-anywhere font-mono text-[11px] text-muted">~/.config/nexus/agents/{model.form.name || "<id>"}.md</p>
      <Select ariaLabel="Markdown save mode" value={enabled} onChange={setEnabled}
        options={[{ value: "true", label: "Enabled configuration" }, { value: "false", label: "Save draft" }]} />
      {!inTauri || !valid ? <p className="text-xs text-muted">
        {!inTauri ? "Markdown preview requires the desktop runtime." : "Enter a name and unique agent ID to preview the definition."}
      </p> : result?.request !== payload ? <p role="status" className="text-xs text-muted">Rendering preview…</p>
        : result.error ? <p role="alert" className="text-xs text-amber">{result.error}</p>
          : <pre tabIndex={0} className="max-h-[38vh] overflow-auto rounded-xl border border-border-subtle bg-surface-recessed p-3 font-mono text-[11px] leading-relaxed text-secondary">{result.markdown}</pre>}
    </div>
  </details>;
}

export function StudioPreview({ model }: { model: StudioModel }) {
  return <Section eyebrow="My Agents card preview" variant="bare">
    <ul><AgentCard agent={{
      name: model.form.name || "new-agent",
      displayName: model.form.displayName || "New agent",
      description: model.form.description,
      icon: model.form.icon,
      archetype: model.kind,
      enabled: true,
    }} /></ul>
  </Section>;
}
