import { useState } from "react";
import { ChevronDown, Sparkles, LoaderCircle, Undo2 } from "lucide-react";
import { Button, Section, SegmentedControl } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { kindDescriptions, kindOptions, studioInput } from "../../studio";
import { AgentIcon, agentIconPresets, customGlyph } from "../AgentIcon";
import { Field } from "./StudioFields";

const intents = [
  ["Summarize meetings", "Summarize selected meeting notes into decisions, action items, and open questions."],
  ["Create pixel icons", "สร้าง Agent วาดไอคอนเกม 16-bit ที่ใช้พาเลตเดียวกัน"],
  ["Review code changes", "Review changes in a selected repository and report bugs and regressions without editing files."],
];

export function PromptCapsule({ model }: { model: StudioModel }) {
  const open = model.promptOpen;
  return <section className="studio-capsule rounded-2xl p-4">
    <button type="button" className="flex w-full items-center gap-2 text-left text-[13px] font-semibold text-primary"
      aria-expanded={open} aria-controls="studio-prompt" onClick={() => model.setPromptOpen(!open)}>
      <Sparkles className="size-4 text-mint" strokeWidth={1.75} />
      Draft with AI
      <ChevronDown className={`ml-auto size-4 text-muted transition-transform ${open ? "rotate-180" : ""}`} strokeWidth={1.75} />
    </button>
    <div id="studio-prompt" hidden={!open}>
      <div className="studio-reveal mt-3">
        <textarea className="studio-description w-full resize-none bg-transparent text-[13px] leading-relaxed text-primary outline-none placeholder:text-muted"
          rows={2} maxLength={8000} aria-label="Describe the agent" value={model.prompt}
          onChange={(e) => model.setPrompt(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void model.generate();
            }
          }}
          placeholder={'Describe what you want this agent to do — e.g., "สร้าง Agent วาดไอคอนเกม 16-bit"'} />
        <div className="mt-2 flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-1 flex-wrap gap-1.5">
            {!model.prompt && !model.agent && !model.fromTemplate && !model.draft && intents.map(([label, intent]) => (
              <button type="button" key={label} className="rounded-full border border-border-subtle px-2.5 py-1 text-[11px] text-secondary transition-colors hover:border-mint/40 hover:text-primary"
                onClick={() => model.setPrompt(intent)}>{label}</button>
            ))}
          </div>
          <button type="button" disabled={!model.prompt.trim() || Boolean(model.busy) || !model.inTauri}
            onClick={() => void model.generate()}
            className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-mint/25 bg-mint-bg px-3 py-2 text-xs font-semibold text-mint transition-colors hover:border-mint/60 disabled:opacity-45">
            {model.busy === "draft" ? <LoaderCircle className="size-3.5 animate-spin" strokeWidth={1.75} /> :
              <Sparkles className="size-3.5" strokeWidth={1.75} />}
            {model.busy === "draft" ? "Generating…" : "Generate draft"}
          </button>
        </div>
      </div>
    </div>
    {model.draftError && <p role="status" className="mt-3 rounded-lg bg-amber-bg px-3 py-2 text-xs text-amber">{model.draftError}</p>}
    {model.draft && <div role="status" className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border-subtle bg-surface-recessed p-2.5 text-xs text-secondary">
      <div className="min-w-0 flex-1 wrap-anywhere">
        <p>Draft applied via {model.draft.model_used} · Review permissions before activating</p>
        {model.draft.draft_notes && <p className="mt-1 text-muted">{model.draft.draft_notes}</p>}
      </div>
      <Button variant="compact" onClick={model.undo}><Undo2 className="size-3.5" strokeWidth={1.75} />Undo draft</Button>
    </div>}
  </section>;
}

export function ArchetypeField({ model }: { model: StudioModel }) {
  return <Section variant="bare" eyebrow="Archetype">
    <SegmentedControl ariaLabel="Archetype" value={model.kind} onChange={model.setKind} options={[...kindOptions]} />
    <p className="text-xs text-secondary">{kindDescriptions[model.kind]}</p>
  </Section>;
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
  const singleEmoji = glyph === emoji.trim() && Boolean(glyph && /\p{Emoji}/u.test(glyph) &&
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
  </Section>;
}
