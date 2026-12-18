import { Card } from "../../../../components/ui";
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
          <label className="block space-y-1.5">
            <span className="text-xs font-medium text-secondary">
              Image Model
            </span>
            <select
              value={imageModel}
              onChange={(e) => setImageModel(e.target.value)}
              className={`${inputClass} font-mono`}
            >
              <option value="openai/gpt-image-2.5-sunburst">
                openai/gpt-image-2.5-sunburst
              </option>
              <option value="openai/gpt-image-2.5-flare">
                openai/gpt-image-2.5-flare
              </option>
              <option value="openai/gpt-image-2.6-sunburst">
                openai/gpt-image-2.6-sunburst
              </option>
              <option value="openai/gpt-image-1.5">
                openai/gpt-image-1.5
              </option>
              <option value="openai/gpt-image-1-mini">
                openai/gpt-image-1-mini
              </option>
              <option value="gemini/gemini-2.5-flash-image">
                gemini/gemini-2.5-flash-image
              </option>
            </select>
          </label>

          <label className="block space-y-1.5">
            <span className="text-xs font-medium text-secondary">
              Prompt Enhancer Model
            </span>
            <select
              value={enhancerModel}
              onChange={(e) => setEnhancerModel(e.target.value)}
              className={`${inputClass} font-mono`}
            >
              <option value="openai/gpt-6.1-terra">
                openai/gpt-6.1-terra
              </option>
              <option value="gemini/gemini-3.8-flash">
                gemini/gemini-3.8-flash
              </option>
            </select>
          </label>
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
          <label className="block space-y-1">
            <span className="text-[11px] text-muted">Aspect Ratio</span>
            <select
              value={aspectRatio}
              onChange={(e) => setAspectRatio(e.target.value)}
              className={inputClass}
            >
              <option>1:1 (1024x1024)</option>
              <option>16:9</option>
              <option>9:16</option>
            </select>
          </label>
          <label className="block space-y-1">
            <span className="text-[11px] text-muted">Format</span>
            <select
              value={outputFormat}
              onChange={(e) => setOutputFormat(e.target.value)}
              className={inputClass}
            >
              <option>PNG</option>
              <option>WEBP</option>
            </select>
          </label>
          <label className="block space-y-1">
            <span className="text-[11px] text-muted">Background</span>
            <select
              value={backgroundMode}
              onChange={(e) => setBackgroundMode(e.target.value)}
              className={inputClass}
            >
              <option>Transparent</option>
              <option>Solid Dark</option>
              <option>Scene</option>
            </select>
          </label>
          <label className="block space-y-1">
            <span className="text-[11px] text-muted">
              Images / Run
            </span>
            <select
              value={imagesPerRun}
              onChange={(e) => setImagesPerRun(e.target.value)}
              className={inputClass}
            >
              <option>1</option>
              <option>2</option>
              <option>4</option>
            </select>
          </label>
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
