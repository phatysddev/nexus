import { Checkbox, ControlRow, Section, SegmentedControl } from "../../../../components/ui";
import type { VariantFidelity } from "../../../../types";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { catalogOptions, defaultVariants, studioInput } from "../../studio";
import { Disclosure, Editor, Field, SelectField } from "./StudioFields";
import { StudioReferences } from "./StudioReferences";

export function StudioModelFields({ model }: { model: StudioModel }) {
  const f = model.form;
  const imageAgent = model.kind === "generative";
  const activeModel = imageAgent ? f.promptEnhancerModel : f.model;
  return <Section variant="bare" eyebrow="Model">
    <div className="studio-fields items-start">
      <SelectField label="Model" value={activeModel} options={catalogOptions(model.providersStatus, false, activeModel)}
        onChange={(value) => model.patch(imageAgent ? { promptEnhancerModel: value || null }
          : { model: value || null, provider: value.split("/")[0] || null })} />
      <Field label="Temperature">
        <div className="flex min-h-9 items-center gap-3">
          <input type="range" min={0} max={2} step={0.05} value={f.temperature ?? 0.3} className="min-w-0 grow accent-mint"
            onChange={(e) => model.patch({ temperature: Number(e.target.value) })} />
          <output className="w-9 text-right font-mono text-xs text-secondary">{(f.temperature ?? 0.3).toFixed(2)}</output>
        </div>
      </Field>
    </div>
    <Disclosure title="Response preferences">
      <div className="studio-fields">
        <Field label="Output format"><input className={studioInput} placeholder="Structured summary"
          value={f.responseFormat ?? ""} onChange={(e) => model.patch({ responseFormat: e.target.value })} /></Field>
        <Field label="Preferred currency"><input className={studioInput} placeholder="Default" maxLength={6}
          value={f.preferredCurrency ?? ""} onChange={(e) => model.patch({ preferredCurrency: e.target.value.toUpperCase() })} /></Field>
      </div>
      <div className="flex flex-wrap gap-3">
        <Checkbox label="Cite sources" checked={f.includeSourceReferences ?? true} onChange={(includeSourceReferences) => model.patch({ includeSourceReferences })} />
        <Checkbox label="Report uncertainty" checked={f.reportUncertainty ?? true} onChange={(reportUncertainty) => model.patch({ reportUncertainty })} />
      </div>
    </Disclosure>
  </Section>;
}

export function StudioImageSettings({ model }: { model: StudioModel }) {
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
