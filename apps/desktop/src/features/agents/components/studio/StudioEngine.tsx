import { useState } from "react";
import { Button, Checkbox, ControlRow, Section, SegmentedControl, StatusPill } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import type { AdapterDetectionResult, ExternalAdapterKind, ExecutionRuntime, VariantFidelity, WorkspaceAccess } from "../../../../types";
import { runAdapterPreflight } from "../../api";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { catalogOptions, defaultVariants, studioInput } from "../../studio";
import { Disclosure, Editor, Field, SelectField } from "./StudioFields";
import { StudioReferences } from "./StudioReferences";

const adapters = [
  { value: "codex", label: "Codex" },
  { value: "claude_code", label: "Claude Code" },
  { value: "antigravity", label: "Antigravity" },
];
const executions = [
  { value: "local", label: "Local" },
  { value: "docker_sandbox", label: "Container Sandbox" },
  { value: "remote", label: "Remote" },
];

function NativeEngine({ model }: { model: StudioModel }) {
  const f = model.form;
  return <>
    <SelectField label="Model" value={f.model} options={catalogOptions(model.providersStatus, false, f.model)}
      onChange={(value) => model.patch({ model: value || null, provider: value.split("/")[0] || null })} />
    <Field label="Temperature">
      <div className="flex items-center gap-3">
        <input type="range" min={0} max={1} step={0.05} value={f.temperature ?? 0.3} className="grow accent-mint"
          onChange={(e) => model.patch({ temperature: Number(e.target.value) })} />
        <output className="w-9 text-right font-mono text-xs text-secondary">{(f.temperature ?? 0.3).toFixed(2)}</output>
      </div>
    </Field>
    <Editor label="System prompt" value={f.systemPrompt} onChange={(systemPrompt) => model.patch({ systemPrompt })} />
    <div className="studio-fields">
      <Field label="Preferred currency"><input className={studioInput} placeholder="Default" maxLength={6}
        value={f.preferredCurrency ?? ""} onChange={(e) => model.patch({ preferredCurrency: e.target.value.toUpperCase() })} /></Field>
      <Field label="Output format"><input className={studioInput} placeholder="Structured summary"
        value={f.outputFormat ?? ""} onChange={(e) => model.patch({ outputFormat: e.target.value })} /></Field>
    </div>
    <div className="flex flex-wrap gap-3">
      <Checkbox label="Cite sources" checked={f.includeSourceReferences ?? true} onChange={(includeSourceReferences) => model.patch({ includeSourceReferences })} />
      <Checkbox label="Report uncertainty" checked={f.reportUncertainty ?? true} onChange={(reportUncertainty) => model.patch({ reportUncertainty })} />
    </div>
  </>;
}

function ExternalEngine({ model }: { model: StudioModel }) {
  const form = model.form;
  const adapter = form.adapter ?? "codex";
  const [detection, setDetection] = useState<AdapterDetectionResult>();
  const [detecting, setDetecting] = useState(false);

  async function detect() {
    setDetection(undefined);
    setDetecting(true);
    try {
      const [result] = await runAdapterPreflight({ adapter, executablePath: form.executablePath, synthetic: false });
      if (!result || result.synthetic) throw new Error("Live adapter preflight is unavailable.");
      setDetection(result);
    } catch (reason) {
      model.setError(redactSecrets(String(reason)));
    } finally {
      setDetecting(false);
    }
  }

  return <>
    <div className="studio-fields">
      <SelectField label="Adapter" value={adapter} options={adapters}
        onChange={(value) => { setDetection(undefined); model.patch({ adapter: value as ExternalAdapterKind, executablePath: null }); }} />
      <SelectField label="Execution runtime" value={form.executionRuntime ?? "local"} options={executions}
        onChange={(value) => model.patch({ executionRuntime: value as ExecutionRuntime })} />
    </div>
    <div className="flex flex-wrap items-center gap-2">
      <Button variant="compact" onClick={() => void detect()} disabled={detecting || !model.inTauri}>
        {detecting ? "Detecting…" : "Detect installation"}
      </Button>
      {detection?.adapter === adapter && <StatusPill label={detection.installed ? `Installed ${detection.version ?? ""}`.trim() : "Adapter unavailable"}
        tone={detection.installed ? "mint" : "amber"} />}
      {detection?.adapter === adapter && !detection.installed && <span className="text-xs text-muted">{redactSecrets(detection.message)}</span>}
    </div>
    {form.executionRuntime === "remote" && <SelectField label="Remote worker" value={form.remoteServerId}
      options={[{ value: "", label: "Select worker" }, ...model.remotes.filter((remote) => remote.enabled)
        .map((remote) => ({ value: remote.id, label: remote.name }))]}
      onChange={(value) => model.patch({ remoteServerId: value || null })} />}
    {form.executionRuntime === "docker_sandbox" && <Field label="Container image">
      <input className={studioInput} placeholder="Default sandbox image" value={form.sandboxImage ?? ""}
        onChange={(e) => model.patch({ sandboxImage: e.target.value })} />
    </Field>}
    <div className="studio-fields">
      <SelectField label="Registered project" value={form.projectId}
        options={[{ value: "", label: "No project selected" }, ...model.projects.map((project) => ({ value: project.id, label: project.name }))]}
        onChange={(value) => model.patch({ projectId: value || null, workspacePath: null })} />
      <SelectField label="Workspace access" value={form.workspaceAccess ?? "read_only"}
        options={[{ value: "read_only", label: "Read-only" }, { value: "worktree", label: "Git worktree" }]}
        onChange={(value) => model.patch({ workspaceAccess: value as WorkspaceAccess })} />
    </div>
    <Editor label="Agent instructions" value={form.systemPrompt} onChange={(systemPrompt) => model.patch({ systemPrompt })} />
  </>;
}

function GenerativeEngine({ model }: { model: StudioModel }) {
  const f = model.form;
  const variants = f.variantDefaults ?? defaultVariants;
  const output = f.outputType === "asset_variants" || f.outputType === "Asset Variants" ? "asset_variants" : "image_generation";
  const aspectRatio = f.aspectRatio ?? "1:1";
  return <>
    <div className="space-y-1.5">
      <p className="text-xs font-medium text-secondary">Output type</p>
      <SegmentedControl ariaLabel="Output type" value={output} onChange={(outputType) => model.patch({ outputType })} options={[
        { value: "image_generation", label: "Image Generation" }, { value: "asset_variants", label: "Asset Variants" },
      ]} />
    </div>
    <SelectField label="Image model" value={f.imageModel} options={catalogOptions(model.providersStatus, true, f.imageModel)}
      onChange={(value) => model.patch({ imageModel: value || null })} />
    <Editor label="Style prompt" value={f.stylePrompt} onChange={(stylePrompt) => model.patch({ stylePrompt })} />
    <Disclosure title="System prompt">
      <textarea aria-label="System prompt" className={`${studioInput} resize-y font-mono`} rows={4}
        value={f.systemPrompt} onChange={(e) => model.patch({ systemPrompt: e.target.value })} />
    </Disclosure>
    <div className="studio-fields studio-fields--three">
      <SelectField label="Aspect ratio" value={aspectRatio}
        options={["1:1", "2:3", "3:2"].map((value) => ({ value, label: value }))}
        onChange={(value) => model.patch({ aspectRatio: value, variantDefaults: { ...variants, aspect_ratio: value } })} />
      <SelectField label="Format" value={f.outputFormat ?? "PNG"}
        options={["PNG", "JPEG", "WEBP"].map((value) => ({ value, label: value }))}
        onChange={(outputFormat) => model.patch({ outputFormat })} />
      <Field label={output === "asset_variants" ? "Default variants" : "Images per run"}>
        <input className={studioInput} type="number" min={1} max={6}
          value={output === "asset_variants" ? variants.count : f.imagesPerRun ?? 1}
          onChange={(e) => {
            const count = Math.max(1, Math.min(6, Number(e.target.value)));
            model.patch(output === "asset_variants" ? { variantDefaults: { ...variants, count } } : { imagesPerRun: count });
          }} />
      </Field>
    </div>
    {output === "asset_variants" && <div className="studio-fields items-end">
      <SelectField label="Style fidelity" value={variants.fidelity} options={[
        { value: "strict", label: "Strict" }, { value: "balanced", label: "Balanced" }, { value: "creative", label: "Creative" },
      ]} onChange={(value) => model.patch({ variantDefaults: { ...variants, fidelity: value as VariantFidelity } })} />
      <ControlRow label="Preserve palette" compact><Checkbox checked={variants.preserve_palette} ariaLabel="Preserve palette"
        onChange={(value) => model.patch({ variantDefaults: { ...variants, preserve_palette: value } })} /></ControlRow>
    </div>}
    <StudioReferences model={model} />
  </>;
}

export function StudioEngine({ model }: { model: StudioModel }) {
  return <Section variant="bare" eyebrow="Behavior & engine">
    <div className="studio-reveal space-y-3" key={model.kind}>
      {model.kind === "native" && <NativeEngine model={model} />}
      {model.kind === "external" && <ExternalEngine model={model} />}
      {model.kind === "generative" && <GenerativeEngine model={model} />}
    </div>
  </Section>;
}
