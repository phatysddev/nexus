import { useEffect, useState } from "react";
import { ControlRow, Section, Select, StatusPill } from "../../../../components/ui";
import type { StatusTone } from "../../../../components/ui/StatusPill";
import { redactSecrets } from "../../../../lib/redact";
import { previewAgentMarkdown } from "../../api";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { AgentCard } from "../AgentCard";
import { type StudioTestOutput } from "./StudioPlayground";
import { ReferenceThumbnail } from "./StudioReferences";

function SafetyPosture({ model }: { model: StudioModel }) {
  const f = model.form;
  const external = model.kind === "external";
  const writePolicies = Object.entries(f.toolPermissions ?? {}).filter(([key]) => /write|send|delete|edit|update|create|upload|push|execute|move|trash/i.test(key));
  const possibleWrite = writePolicies.some(([, policy]) => policy === "allow");
  const connected = Boolean(f.mcpServers?.length);
  const direct = external && f.workspaceAccess === "direct";
  const worktree = external && f.workspaceAccess === "worktree";
  const write = possibleWrite || direct ? "Allowed by policy" : worktree || connected ? "Per action" : "None selected";
  const access = external ? (direct ? "Direct" : worktree ? "Git worktree" : "Read-only") : connected ? "Selected connectors" : "No tools";
  const cloud = model.localOnlyActive ? "Blocked"
    : model.kind === "generative" && f.referenceImages?.some((entry) => entry.privacy_tier === "private")
      ? f.referenceTransferPolicy === "deny" ? "References blocked" : f.referenceTransferPolicy === "allow" ? "References allowed" : "References ask"
      : "Configured model";
  const limits = [
    f.executionBudgetUsd != null ? `$${f.executionBudgetUsd}` : null,
    f.maxDurationMins != null ? `${f.maxDurationMins} min` : null,
    f.maxToolCalls != null ? `${f.maxToolCalls} calls` : null,
  ].filter(Boolean).join(" · ");
  const rows: [string, string, StatusTone][] = [
    ["Access", access, direct ? "danger" : worktree || connected ? "amber" : "mint"],
    ["External writes", write, possibleWrite || direct ? "danger" : worktree || connected ? "amber" : "neutral"],
    ["Cloud transfer", cloud, model.localOnlyActive ? "danger" : "amber"],
    ["Auto-routing", f.autoRouteEnabled === false ? "Excluded" : "Included", f.autoRouteEnabled === false ? "neutral" : "mint"],
    ["Execution limits", limits || "Runtime defaults", "neutral"],
  ];
  return <Section eyebrow="Trust & safety posture">
    {rows.map(([label, value, tone]) => <ControlRow key={label} label={label}>
      <StatusPill label={value} tone={tone} />
    </ControlRow>)}
  </Section>;
}

function MarkdownPreview({ model, defaultOpen }: { model: StudioModel; defaultOpen: boolean }) {
  const [result, setResult] = useState<{ request: string; markdown?: string; error?: string }>();
  const [open, setOpen] = useState(defaultOpen);
  const [enabled, setEnabled] = useState(String(model.agent?.enabled ?? true));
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
    <summary className="cursor-pointer rounded-lg py-1.5 text-[13px] font-medium text-primary">Generated .md frontmatter</summary>
    <div className="mt-2 space-y-2">
      <p className="wrap-anywhere font-mono text-[11px] text-muted">agents/{model.form.name || "<id>"}.md</p>
      {!model.agent?.enabled && <Select ariaLabel="Markdown save mode" value={enabled} onChange={setEnabled}
        options={[{ value: "true", label: model.agent ? "Enabled configuration" : "Activate agent" }, { value: "false", label: "Save draft" }]} />}
      {!inTauri || !valid ? <p className="text-xs text-muted">
        {!inTauri ? "Markdown preview requires the desktop runtime." : "Enter a name and unique agent ID to preview the definition."}
      </p> : result?.request !== payload ? <p role="status" className="text-xs text-muted">Rendering preview…</p>
        : result.error ? <p role="alert" className="text-xs text-amber">{result.error}</p>
          : <pre tabIndex={0} className="max-h-[38vh] overflow-auto rounded-xl border border-border-subtle bg-surface-recessed p-3 font-mono text-[11px] leading-relaxed text-secondary">{result.markdown}</pre>}
    </div>
  </details>;
}

export function StudioPreview({ model, output, markdown, revision }: {
  model: StudioModel; output: StudioTestOutput | null; markdown: boolean; revision: number;
}) {
  return <div className="studio-reveal space-y-6">
    <Section eyebrow="My Agents card preview" variant="bare">
      <ul><AgentCard agent={{
        name: model.form.name || "new-agent",
        displayName: model.form.displayName || "New agent",
        description: model.form.description,
        icon: model.form.icon,
        archetype: model.kind,
        enabled: model.agent?.enabled ?? false,
      }} /></ul>
    </Section>
    <SafetyPosture model={model} />
    {model.kind === "generative" && (Boolean(model.form.referenceImages?.length) || output?.image) && <Section eyebrow="Style preview" variant="bare">
      {output?.image && <img src={output.image} alt="Sample image from the agent test" className="max-h-60 w-full rounded-lg bg-surface-recessed object-contain" />}
      {Boolean(model.form.referenceImages?.length) && <div className="grid grid-cols-3 gap-2">
        {model.form.referenceImages?.map((entry) => <ReferenceThumbnail key={entry.id} entry={entry} detailed />)}
      </div>}
    </Section>}
    <MarkdownPreview key={revision} model={model} defaultOpen={markdown} />
  </div>;
}
