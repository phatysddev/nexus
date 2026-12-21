import { Card, Select } from "../../../../components/ui";
import { type GenerativeAgentWizardModel } from "../../hooks/useGenerativeAgentWizard";
import { ReferenceImagesManager } from "./ReferenceImagesManager";

export function ConfigurationStep({ model }: { model: GenerativeAgentWizardModel }) {
  const {
    imageModel, setImageModel, enhancerModel, setEnhancerModel,
    systemPrompt, setSystemPrompt, stylePrompt, setStylePrompt,
    aspectRatio, setAspectRatio, outputFormat, setOutputFormat,
    backgroundMode, setBackgroundMode, imagesPerRun, setImagesPerRun,
    styleRefs, setStyleRefs, inputClass,
  } = model;
  return (
    <>
      <div>
        <h1 className="text-2xl font-semibold tracking-tight text-primary">
          2. Configuration
        </h1>
        <p className="mt-1 text-[13px] text-secondary">
          Lock the image model, prompt enhancer, style prompt, and
          output preferences.
        </p>
      </div>

      <Card variant="form">
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div className="space-y-1.5">
            <label className="block text-xs font-medium text-secondary">
              Image Model
            </label>
            <Select
              ariaLabel="Image Model"
              mono
              value={imageModel}
              onChange={setImageModel}
              options={[
                "openai/gpt-image-2.5-sunburst",
                "openai/gpt-image-2.5-flare",
                "openai/gpt-image-2.6-sunburst",
                "openai/gpt-image-1.5",
                "openai/gpt-image-1-mini",
                "gemini/gemini-2.5-flash-image",
              ].map((id) => ({ value: id, label: id, mono: true }))}
            />
          </div>

          <div className="space-y-1.5">
            <label className="block text-xs font-medium text-secondary">
              Prompt Enhancer Model
            </label>
            <Select
              ariaLabel="Prompt Enhancer Model"
              mono
              value={enhancerModel}
              onChange={setEnhancerModel}
              options={[
                "openai/gpt-6.1-terra",
                "gemini/gemini-3.8-flash",
              ].map((id) => ({ value: id, label: id, mono: true }))}
            />
          </div>
        </div>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-secondary">
            System Prompt
          </span>
          <textarea
            rows={5}
            value={systemPrompt}
            onChange={(e) => setSystemPrompt(e.target.value)}
            className={`${inputClass} font-mono text-xs leading-relaxed`}
          />
        </label>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-secondary">
            Locked Style Prompt
          </span>
          <textarea
            rows={3}
            value={stylePrompt}
            onChange={(e) => setStylePrompt(e.target.value)}
            className={inputClass}
          />
        </label>

        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <div className="space-y-1">
            <label className="block text-[11px] text-muted">Aspect Ratio</label>
            <Select
              ariaLabel="Aspect Ratio"
              value={aspectRatio}
              onChange={setAspectRatio}
              options={[
                { value: "1:1 (1024x1024)", label: "1:1 (1024x1024)" },
                { value: "16:9", label: "16:9" },
                { value: "9:16", label: "9:16" },
              ]}
            />
          </div>
          <div className="space-y-1">
            <label className="block text-[11px] text-muted">Format</label>
            <Select
              ariaLabel="Format"
              value={outputFormat}
              onChange={setOutputFormat}
              options={[
                { value: "PNG", label: "PNG" },
                { value: "WEBP", label: "WEBP" },
              ]}
            />
          </div>
          <div className="space-y-1">
            <label className="block text-[11px] text-muted">Background</label>
            <Select
              ariaLabel="Background"
              value={backgroundMode}
              onChange={setBackgroundMode}
              options={[
                { value: "Transparent", label: "Transparent" },
                { value: "Solid Dark", label: "Solid Dark" },
                { value: "Scene", label: "Scene" },
              ]}
            />
          </div>
          <div className="space-y-1">
            <label className="block text-[11px] text-muted">
              Images / Run
            </label>
            <Select
              ariaLabel="Images per run"
              value={imagesPerRun}
              onChange={setImagesPerRun}
              options={[
                { value: "1", label: "1" },
                { value: "2", label: "2" },
                { value: "4", label: "4" },
              ]}
            />
          </div>
        </div>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-secondary">
            Style Reference Paths (comma-separated, optional)
          </span>
          <input
            type="text"
            value={styleRefs}
            onChange={(e) => setStyleRefs(e.target.value)}
            placeholder="refs/mage-palette.png, refs/sprite-grid.png"
            className={`${inputClass} font-mono text-xs`}
          />
        </label>

        <ReferenceImagesManager model={model} />
      </Card>
    </>
  );
}
