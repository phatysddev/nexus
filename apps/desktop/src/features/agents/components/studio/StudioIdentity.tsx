import { useState, type ReactNode } from "react";
import { Sparkles, Undo2 } from "lucide-react";
import { Button, Keycap, Section } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { studioInput } from "../../studio";
import { AgentIcon, agentIconPresets, customGlyph } from "../AgentIcon";
import { Editor, Field } from "./StudioFields";

export function PromptCapsule({ model, templateAction }: { model: StudioModel; templateAction: ReactNode }) {
  return <>
    <div className="flex flex-wrap gap-2">
      <Button variant="secondary" aria-expanded={model.promptOpen} aria-controls="studio-prompt"
        disabled={Boolean(model.busy)} onClick={() => model.setPromptOpen(!model.promptOpen)}>
        <Sparkles className="size-4 text-mint" strokeWidth={1.75} /> Generate agent
      </Button>
      {templateAction}
    </div>
    <div id="studio-prompt" hidden={!model.promptOpen}>
      <div className="studio-capsule studio-reveal space-y-2 rounded-xl p-3">
        <textarea className="studio-description w-full resize-y bg-transparent text-[13px] leading-relaxed text-primary outline-none placeholder:text-muted"
          rows={2} maxLength={8000} aria-label="Describe the agent" value={model.prompt}
          disabled={Boolean(model.busy)} onChange={(e) => model.setPrompt(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void model.generate();
            }
          }}
          placeholder="Describe what the agent should do in Thai or English…" />
        <div className="flex items-center justify-end gap-2">
          <Keycap>⌘ / Ctrl + Enter</Keycap>
          <Button variant="primarySmall" disabled={!model.prompt.trim() || Boolean(model.busy) || !model.inTauri}
            onClick={() => void model.generate()}>{model.busy === "draft" ? "Generating…" : "Generate"}</Button>
        </div>
      </div>
    </div>
    {model.draftError && <p role="status" className="rounded-lg bg-amber-bg px-3 py-2 text-xs text-amber">{model.draftError}</p>}
    {model.draft && <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border-subtle bg-surface-recessed p-2.5 text-xs text-secondary">
      <div role="status" className="min-w-0 flex-1 wrap-anywhere">
        <p>Draft applied · Review before saving</p>
        {model.draft.draft_notes && <p className="mt-1 text-muted">{model.draft.draft_notes}</p>}
      </div>
      <Button variant="compact" disabled={Boolean(model.busy)} onClick={model.undo}>
        <Undo2 className="size-3.5" strokeWidth={1.75} /> Undo draft
      </Button>
    </div>}
  </>;
}

function IconPicker({ model }: { model: StudioModel }) {
  const [emoji, setEmoji] = useState("");
  function apply(value: string, button: HTMLButtonElement) {
    model.patch({ icon: value });
    const picker = button.closest("details");
    if (picker) {
      picker.open = false;
      picker.querySelector<HTMLElement>("summary")?.focus();
    }
  }

  const glyph = customGlyph(emoji.trim());
  const singleEmoji = glyph === emoji.trim() && Boolean(glyph && /[\p{Extended_Pictographic}\p{Regional_Indicator}\u20E3]/u.test(glyph) &&
    [...(typeof Intl.Segmenter === "function" ? new Intl.Segmenter().segment(glyph) : glyph)].length === 1);
  return <details className="studio-popover relative" onBlur={(event) => {
    if (!event.currentTarget.contains(event.relatedTarget)) event.currentTarget.open = false;
  }} onKeyDown={(event) => {
    if (event.key === "Escape" && event.currentTarget.open) {
      event.stopPropagation();
      event.currentTarget.open = false;
      event.currentTarget.querySelector<HTMLElement>("summary")?.focus();
    }
  }}>
    <summary title="Choose agent icon" aria-label="Choose agent icon" className="grid size-11 cursor-pointer list-none place-items-center rounded-xl border border-border-subtle bg-surface-recessed hover:border-mint/50">
      <AgentIcon archetype={model.kind} icon={model.form.icon} />
    </summary>
    <div className="studio-menu left-0 top-full w-64 space-y-3 p-3">
      <div className="grid grid-cols-4 gap-1">
        {agentIconPresets.map((icon) => <button type="button" key={icon} aria-label={icon} title={icon}
          aria-pressed={model.form.icon === icon} className="studio-icon-button rounded-md aria-pressed:bg-mint-bg"
          onClick={(e) => apply(icon, e.currentTarget)}><AgentIcon archetype={model.kind} icon={icon} compact /></button>)}
      </div>
      <div className="flex items-center gap-2">
        <input aria-label="Custom emoji" className={studioInput} placeholder="Custom emoji" maxLength={64} value={emoji} onChange={(e) => setEmoji(e.target.value)} />
        <Button variant="compact" disabled={!singleEmoji}
          onClick={(e) => apply(emoji.trim(), e.currentTarget)}>Set</Button>
      </div>
    </div>
  </details>;
}

export function Identity({ model }: { model: StudioModel }) {
  const form = model.form;
  return <Section eyebrow="Identity" variant="bare">
    <div className="studio-identity flex items-start gap-3">
      <div className="pt-5"><IconPicker model={model} /></div>
      <div className="min-w-0 flex-[2]">
        <Field label="Agent name">
          <input className={studioInput} value={form.displayName ?? ""} placeholder="New agent" maxLength={80}
            onChange={(e) => model.setDisplayName(e.target.value)} />
        </Field>
        <div className="mt-1.5 flex items-center gap-1 font-mono text-[11px] text-muted">
          <span aria-hidden>@</span>
          {model.agent || form.referenceImages?.length ? redactSecrets(form.name) : <input className="min-w-0 flex-1 rounded bg-transparent outline-none focus:ring-1 focus:ring-mint/50"
            aria-label="Agent ID" placeholder="agent-id" value={form.name} maxLength={64} spellCheck={false}
            onChange={(e) => model.patch({ name: e.target.value.toLowerCase().replace(/[^a-z0-9-]/g, "") })} />}
        </div>
      </div>
      <div className="min-w-0 flex-1"><Field label="Category">
        <input className={studioInput} value={form.category ?? ""} placeholder="Optional" maxLength={60}
          onChange={(e) => model.patch({ category: e.target.value })} />
      </Field></div>
    </div>
    {model.collision && <p role="alert" className="text-xs text-amber">An agent already uses this ID. Choose another ID before saving.</p>}
    <Field label="Description">
      <textarea className={`${studioInput} resize-y`} rows={2} placeholder="What does this agent do?" maxLength={450}
        value={form.description} onChange={(e) => model.patch({ description: e.target.value })} />
    </Field>
    <Editor label="Instructions" value={form.systemPrompt} onChange={(systemPrompt) => model.patch({ systemPrompt })} />
  </Section>;
}
