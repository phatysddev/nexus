import { ControlRow, Section, SegmentedControl, StatusPill, Switch } from "../../../../components/ui";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { studioInput } from "../../studio";
import { MarkdownPreview } from "./StudioPreview";
import { ChipEditor, Disclosure, Field } from "./StudioFields";

export function StudioRouting({ model }: { model: StudioModel }) {
  const f = model.form;
  return <Section variant="bare" eyebrow="Auto-routing">
    <div className="rounded-lg border border-border-subtle bg-surface">
      <ControlRow label="Include in Chat Auto-Routing">
        <Switch label="Include in Chat Auto-Routing" hideLabel checked={f.autoRouteEnabled !== false}
          onChange={(autoRouteEnabled) => model.patch({ autoRouteEnabled })} />
      </ControlRow>
    </div>
    <ChipEditor label="Routing tags" values={f.routingTags} onChange={(routingTags) => model.patch({ routingTags })} />
    <ChipEditor label="Capabilities" values={f.capabilities} onChange={(capabilities) => model.patch({ capabilities })} />
    <Disclosure title="Routing & avoid examples">
      <ExampleList label="Routing examples" hint="Prompts that should match this agent." value={f.routingExamples}
        onChange={(routingExamples) => model.patch({ routingExamples })} />
      <ExampleList label="Avoid / negative examples" hint="Prompts that should stay in general chat." value={f.antiRoutingExamples}
        onChange={(antiRoutingExamples) => model.patch({ antiRoutingExamples })} />
    </Disclosure>
  </Section>;
}

function ExampleList({ label, hint, value, onChange }: {
  label: string; hint: string; value?: string[]; onChange: (value: string[]) => void;
}) {
  return <Field label={label}>
    <span className="block text-[11px] font-normal text-muted">{hint} One prompt per line.</span>
    <textarea rows={3} className={`${studioInput} resize-y`} value={value?.join("\n") ?? ""}
      onChange={(e) => onChange(e.target.value.split("\n"))} />
  </Field>;
}

function Limit({ label, value, min, step, onChange }: {
  label: string; value?: number | null; min: number; step: number; onChange: (value: number | null) => void;
}) {
  return <Field label={label}>
    <input className={studioInput} type="number" value={value ?? ""} placeholder="Default" min={min} step={step}
      onChange={(e) => {
        const next = e.target.valueAsNumber;
        onChange(Number.isFinite(next) ? Math.max(min, step === 1 ? Math.floor(next) : next) : null);
      }} />
  </Field>;
}

export function StudioGovernance({ model }: { model: StudioModel }) {
  const form = model.form;
  const scheduled = form.schedule != null;
  const autonomy = form.autonomy ?? "inherit";
  return <section className="rounded-xl border border-border-subtle bg-surface px-3 py-2">
    <Disclosure title="Governance, limits & schedule" summary={
      <span className="flex flex-wrap justify-end gap-1">
        <StatusPill label={autonomy[0].toUpperCase() + autonomy.slice(1)} tone="neutral" />
        {form.executionBudgetUsd != null && <StatusPill label={`$${form.executionBudgetUsd.toFixed(2)} max`} tone="neutral" />}
        <StatusPill label={form.schedule?.trim() ? "Cron" : "Manual"} tone="neutral" />
      </span>
    }>
      <SegmentedControl ariaLabel="Autonomy" value={form.autonomy ?? "inherit"}
        options={[{ value: "inherit", label: "Global" }, { value: "manual", label: "Manual" }, { value: "adaptive", label: "Adaptive" }, { value: "autonomous", label: "Autonomous" }]}
        onChange={(autonomy) => model.patch({ autonomy: autonomy === "inherit" ? null : autonomy })} />
      <Section variant="bare" eyebrow="Execution limits">
        <div className="studio-fields studio-fields--three">
          <Limit label="Max cost (USD)" min={0} step={0.01} value={form.executionBudgetUsd} onChange={(executionBudgetUsd) => model.patch({ executionBudgetUsd })} />
          <Limit label="Max duration (min)" min={1} step={1} value={form.maxDurationMins ?? (model.kind === "external" ? form.timeoutMins : null)}
            onChange={(maxDurationMins) => model.patch({
              maxDurationMins, ...(model.kind === "external" && { timeoutMins: maxDurationMins }),
            })} />
          <Limit label="Max tool calls" min={0} step={1} value={form.maxToolCalls} onChange={(maxToolCalls) => model.patch({ maxToolCalls })} />
        </div>
      </Section>
      <ControlRow compact label="Proactive schedule">
        <Switch label="Proactive schedule" hideLabel checked={scheduled}
          onChange={(enabled) => model.patch({ schedule: enabled ? "" : null })} />
      </ControlRow>
      {scheduled && <Field label="Cron expression">
        <input className={`${studioInput} font-mono`} placeholder="0 9 * * 1-5" value={form.schedule ?? ""}
          onChange={(e) => model.patch({ schedule: e.target.value })} />
        <span className="block text-[11px] font-normal text-muted">Quiet Hours apply. Schedule changes take effect when the runtime restarts.</span>
      </Field>}
      <MarkdownPreview model={model} />
    </Disclosure>
  </section>;
}
