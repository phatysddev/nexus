import { useState } from "react";
import {
  CheckCircle2,
  Eye,
  FolderOpen,
  ImageIcon,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import {
  type AgentRunOutput,
  type AgentSummary,
  type MemoryEntry,
  isTauriRuntime,
  revealArtifact,
  runGenerativeAgent,
  saveAgent,
} from "../lib/nexus";
import { PolicyBadge, StatusPill, WizardStepper } from "../components/ui";

interface CreateGenerativeAgentWizardProps {
  initialAgent?: AgentSummary | null;
  memories: MemoryEntry[];
  onCancel: () => void;
  onSaved: (agent: AgentSummary) => Promise<void>;
  onAfterTest?: () => Promise<void>;
}

const WIZARD_STEPS = [
  { id: "identity", label: "Identity" },
  { id: "configuration", label: "Configuration" },
  { id: "tools", label: "Tools & Trust" },
  { id: "test", label: "Test & Activate" },
];

const DEFAULT_SYSTEM_PROMPT = `You are **Pixel Gen Style**, a pixel-art prompt engineer for a game studio.

Rewrite the user's request into a single, detailed image-generation prompt that:
1. Strictly follows the Art Bible provided in context (palette, proportions, lighting).
2. Describes subject, pose, silhouette, key colours and accessories.
3. Ends with the style prompt.

Reply with the final prompt only — no commentary.`;

const DEFAULT_STYLE_PROMPT =
  "pixel art, 32x32 sprite scaled up, limited 16-colour palette, crisp 1px outline, top-left lighting, no anti-aliasing, transparent background";

function aspectRatioToSize(aspectRatio: string): string {
  if (aspectRatio.startsWith("16:9")) return "1536x1024";
  if (aspectRatio.startsWith("9:16")) return "1024x1536";
  return "1024x1024";
}

function formatFromMimeType(
  mimeType: string | null | undefined,
  fallback: string,
): string {
  if (!mimeType) return fallback;
  const sub = mimeType.split("/")[1]?.toUpperCase();
  if (!sub) return fallback;
  return sub === "JPEG" ? "JPG" : sub;
}

export function CreateGenerativeAgentWizard({
  initialAgent,
  memories,
  onCancel,
  onSaved,
  onAfterTest,
}: CreateGenerativeAgentWizardProps) {
  const isEditing = Boolean(initialAgent);
  const [step, setStep] = useState(0);

  // Step 1: Identity
  const [name, setName] = useState(initialAgent?.name ?? "pixel-gen-style");
  const [category, setCategory] = useState(
    initialAgent?.category ?? "Game Assets",
  );
  const [description, setDescription] = useState(
    initialAgent?.description ??
      "Generates consistent pixel-art game assets that follow the project's Art Bible.",
  );
  const [outputType, setOutputType] = useState(
    initialAgent?.outputType ?? "Image Generation",
  );
  const [capabilities, setCapabilities] = useState(
    initialAgent?.capabilities.length
      ? initialAgent.capabilities.join(", ")
      : "sprites, character-art, palette-lock, transparent-bg",
  );
  const [routingExample, setRoutingExample] = useState(
    initialAgent?.routingExamples[0] ??
      "Create a Pixel Art mage character for my game",
  );

  // Step 2: Configuration
  const [imageModel, setImageModel] = useState(() => {
    const raw = initialAgent?.imageModel;
    if (!raw || raw === "openai/gpt-image-1") {
      return "openai/gpt-image-2.5-sunburst";
    }
    return raw;
  });
  const [enhancerModel, setEnhancerModel] = useState(
    initialAgent?.promptEnhancerModel ?? "openai/gpt-6.1-terra",
  );
  const [systemPrompt, setSystemPrompt] = useState(
    initialAgent?.systemPrompt || DEFAULT_SYSTEM_PROMPT,
  );
  const [stylePrompt, setStylePrompt] = useState(
    initialAgent?.stylePrompt ?? DEFAULT_STYLE_PROMPT,
  );
  const [aspectRatio, setAspectRatio] = useState(
    initialAgent?.aspectRatio ?? "1:1 (1024x1024)",
  );
  const [outputFormat, setOutputFormat] = useState(
    initialAgent?.outputFormat ?? "PNG",
  );
  const [backgroundMode, setBackgroundMode] = useState(
    initialAgent?.background ?? "Transparent",
  );
  const [imagesPerRun, setImagesPerRun] = useState(
    initialAgent?.imagesPerRun ? String(initialAgent.imagesPerRun) : "1",
  );
  const [styleRefs, setStyleRefs] = useState(
    initialAgent?.styleReferences.join(", ") ?? "",
  );

  // Step 3: Tools & Trust
  const [outputDestination, setOutputDestination] = useState(
    initialAgent?.outputDestination ?? "",
  );
  const [refImagePolicy, setRefImagePolicy] = useState<"allowed" | "ask">(
    initialAgent?.referenceImagePolicy === "ask" ? "ask" : "allowed",
  );
  const [selectedBrain, setSelectedBrain] = useState<string[]>(
    initialAgent?.brain.length
      ? initialAgent.brain
      : ["projects/game-art-bible.md"],
  );
  const [genBudgetCap, setGenBudgetCap] = useState(
    initialAgent?.generationBudgetCap ?? "$10.00 / month",
  );

  // Step 4: Test & Activate
  const [testPrompt, setTestPrompt] = useState(
    "Create a Pixel Art mage character holding a glowing emerald staff",
  );
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<AgentRunOutput | null>(null);
  const [testAccepted, setTestAccepted] = useState(false);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const normalizedSlug = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const slugValid = /^[a-z0-9-]+$/.test(normalizedSlug);

  const defaultDestination =
    normalizedSlug === "pixel-gen-style"
      ? "Pixel-Gen"
      : normalizedSlug || "agent";
  const effectiveOutputSubdir =
    outputDestination.trim() || defaultDestination;
  const artifactFolder = `~/.config/nexus/artifacts/${effectiveOutputSubdir}`;

  function toggleBrainDoc(path: string) {
    setSelectedBrain((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path],
    );
  }

  async function handleRunTest() {
    if (!isTauriRuntime()) {
      setError("Test generation requires the Tauri desktop runtime.");
      return;
    }
    if (!testPrompt.trim()) return;

    setError(null);
    setTestAccepted(false);
    setTesting(true);
    try {
      const res = await runGenerativeAgent({
        agentName: normalizedSlug || "pixel-gen-style",
        prompt: testPrompt.trim(),
        temporary: true,
        systemPrompt,
        stylePrompt,
        promptEnhancerModel: enhancerModel,
        imageModel,
        brain: selectedBrain,
        artifactSubdir: effectiveOutputSubdir,
        size: aspectRatioToSize(aspectRatio),
      });
      setTestResult(res);
      await onAfterTest?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setTesting(false);
    }
  }

  async function handleSave(activate: boolean) {
    if (!slugValid) {
      setError("Agent slug must contain lowercase letters, digits, or hyphens.");
      return;
    }
    if (!isTauriRuntime()) {
      setError("Saving agents requires the Tauri desktop runtime.");
      return;
    }

    setError(null);
    setSaving(true);
    try {
      const parsedImagesPerRun = Number.parseInt(imagesPerRun, 10);
      const saved = await saveAgent({
        name: normalizedSlug,
        description: description.trim(),
        archetype: "generative",
        tier: "imageGen",
        promptEnhancerModel: enhancerModel.trim() || null,
        imageModel: imageModel.trim() || null,
        stylePrompt: stylePrompt.trim() || null,
        styleReferences: styleRefs
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        enabled: activate,
        brain: selectedBrain,
        systemPrompt: systemPrompt.trim(),
        category: category.trim() || null,
        outputType: outputType.trim() || null,
        capabilities: capabilities
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        routingExamples: routingExample.trim() ? [routingExample.trim()] : [],
        aspectRatio: aspectRatio.trim() || null,
        outputFormat: outputFormat.trim() || null,
        background: backgroundMode.trim() || null,
        imagesPerRun: Number.isFinite(parsedImagesPerRun)
          ? parsedImagesPerRun
          : 1,
        outputDestination: effectiveOutputSubdir,
        referenceImagePolicy: refImagePolicy,
        generationBudgetCap: genBudgetCap.trim() || null,
      });
      await onSaved(saved);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  const inputClass =
    "w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none";

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-canvas">
      {/* Top Horizontal Stepper Bar */}
      <div className="flex flex-wrap items-center justify-between gap-4 border-b border-border-subtle bg-sidebar/60 px-6 py-3.5">
        <div className="overflow-x-auto">
          <WizardStepper steps={WIZARD_STEPS} currentStep={step} />
        </div>
        <StatusPill
          tone="mint"
          label={isEditing ? `Editing @${initialAgent?.name}` : "Generative Agent"}
        />
      </div>

      {error && (
        <div className="flex items-center justify-between gap-3 border-b border-danger/30 bg-danger-bg px-6 py-2 text-xs text-danger">
          <span className="truncate">{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            className="shrink-0 rounded px-1.5 py-0.5 hover:bg-danger/20"
          >
            Dismiss
          </button>
        </div>
      )}

      {/* Split Form + Sticky Preview / Permission Summary */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div className="flex-1 overflow-y-auto px-6 py-6">
          <div className="mx-auto max-w-2xl space-y-5">
            {step === 0 && (
              <>
                <div>
                  <h1 className="text-2xl font-semibold tracking-tight text-primary">
                    1. Identity
                  </h1>
                  <p className="mt-1 text-[13px] text-secondary">
                    Define the generative agent name, output format, and routing
                    hints.
                  </p>
                </div>

                <div className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <label className="block space-y-1.5">
                      <span className="text-xs font-medium text-secondary">
                        Agent ID (slug)
                      </span>
                      <input
                        type="text"
                        value={name}
                        disabled={isEditing}
                        onChange={(e) => setName(e.target.value)}
                        placeholder="pixel-gen-style"
                        className={`${inputClass} font-mono disabled:opacity-60`}
                      />
                    </label>

                    <label className="block space-y-1.5">
                      <span className="text-xs font-medium text-secondary">
                        Category
                      </span>
                      <input
                        type="text"
                        value={category}
                        onChange={(e) => setCategory(e.target.value)}
                        className={inputClass}
                      />
                    </label>
                  </div>

                  <label className="block space-y-1.5">
                    <span className="text-xs font-medium text-secondary">
                      Description
                    </span>
                    <textarea
                      rows={2}
                      value={description}
                      onChange={(e) => setDescription(e.target.value)}
                      className={inputClass}
                    />
                  </label>

                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <label className="block space-y-1.5">
                      <span className="text-xs font-medium text-secondary">
                        Output Type
                      </span>
                      <select
                        value={outputType}
                        onChange={(e) => setOutputType(e.target.value)}
                        className={inputClass}
                      >
                        <option value="Image Generation">Image Generation</option>
                        <option value="Asset Variants">Asset Variants</option>
                      </select>
                    </label>

                    <label className="block space-y-1.5">
                      <span className="text-xs font-medium text-secondary">
                        Capabilities Tags
                      </span>
                      <input
                        type="text"
                        value={capabilities}
                        onChange={(e) => setCapabilities(e.target.value)}
                        className={inputClass}
                      />
                    </label>
                  </div>

                  <label className="block space-y-1.5">
                    <span className="text-xs font-medium text-secondary">
                      Routing Example Prompt
                    </span>
                    <input
                      type="text"
                      value={routingExample}
                      onChange={(e) => setRoutingExample(e.target.value)}
                      className={inputClass}
                    />
                  </label>
                </div>
              </>
            )}

            {step === 1 && (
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

                <div className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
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
                </div>
              </>
            )}

            {step === 2 && (
              <>
                <div>
                  <h1 className="text-2xl font-semibold tracking-tight text-primary">
                    3. Tools & Trust
                  </h1>
                  <p className="mt-1 text-[13px] text-secondary">
                    Configure generation permissions, Personal Brain scope, and
                    artifact destination.
                  </p>
                </div>

                <div className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
                  <div className="space-y-2.5">
                    <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                      Generation Tools
                    </div>

                    <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
                      <div>
                        <div className="text-[13px] font-medium text-primary">
                          Image Generation ({imageModel})
                        </div>
                        <div className="text-xs text-secondary">
                          Calls configured provider with automatic fallback on
                          429/5xx
                        </div>
                      </div>
                      <PolicyBadge policy="allowed" />
                    </div>

                    <div className="flex items-center justify-between gap-4 rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
                      <div className="min-w-0 flex-1 space-y-1.5">
                        <div className="text-[13px] font-medium text-primary">
                          Save Artifacts Locally
                        </div>
                        <div className="flex items-center gap-2">
                          <span className="shrink-0 font-mono text-[11px] text-muted">
                            ~/.config/nexus/artifacts/
                          </span>
                          <input
                            type="text"
                            value={outputDestination}
                            onChange={(e) =>
                              setOutputDestination(e.target.value)
                            }
                            placeholder={defaultDestination}
                            className="w-full max-w-[200px] rounded border border-border-subtle bg-surface px-2 py-1 font-mono text-[11px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                          />
                        </div>
                      </div>
                      <PolicyBadge policy="allowed" />
                    </div>

                    <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
                      <div>
                        <div className="text-[13px] font-medium text-primary">
                          Reference Image Policy
                        </div>
                        <div className="text-xs text-secondary">
                          Controls reading local style reference files
                        </div>
                      </div>
                      <select
                        value={refImagePolicy}
                        onChange={(e) =>
                          setRefImagePolicy(e.target.value as "allowed" | "ask")
                        }
                        className="rounded-lg border border-border-subtle bg-surface px-2.5 py-1 text-xs text-primary outline-none"
                      >
                        <option value="allowed">Allowed</option>
                        <option value="ask">Ask</option>
                      </select>
                    </div>
                  </div>

                  <div className="space-y-2.5 border-t border-border-subtle pt-4">
                    <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                      Personal Brain Context Scope
                    </div>
                    <div className="space-y-1.5">
                      {(memories.length > 0
                        ? memories.map((m) => m.path)
                        : ["projects/game-art-bible.md", "profile.md"]
                      ).map((docPath) => {
                        const checked = selectedBrain.includes(docPath);
                        return (
                          <label
                            key={docPath}
                            className="flex cursor-pointer items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs hover:border-border-strong"
                          >
                            <span className="font-mono text-primary">
                              {docPath}
                            </span>
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() => toggleBrainDoc(docPath)}
                              className="h-4 w-4 accent-[#6EE7B7]"
                            />
                          </label>
                        );
                      })}
                    </div>
                  </div>

                  <label className="block space-y-1.5 border-t border-border-subtle pt-4">
                    <span className="text-xs font-medium text-secondary">
                      Generation Budget Cap Note
                    </span>
                    <input
                      type="text"
                      value={genBudgetCap}
                      onChange={(e) => setGenBudgetCap(e.target.value)}
                      className={inputClass}
                    />
                  </label>
                </div>
              </>
            )}

            {step === 3 && (
              <>
                <div>
                  <h1 className="text-2xl font-semibold tracking-tight text-primary">
                    4. Test & Activate
                  </h1>
                  <p className="mt-1 text-[13px] text-secondary">
                    Review your generative pipeline and run a live test before
                    activating.
                  </p>
                </div>

                {/* Review Checklist */}
                <div className="grid grid-cols-1 gap-3 rounded-xl border border-border-subtle bg-surface p-4 sm:grid-cols-2">
                  {[
                    { label: "Agent Slug", value: `@${normalizedSlug || "-"}` },
                    { label: "Image Model", value: imageModel },
                    { label: "Enhancer Model", value: enhancerModel },
                    {
                      label: "Brain Context",
                      value: selectedBrain.join(", ") || "None",
                    },
                  ].map((item) => (
                    <div
                      key={item.label}
                      className="rounded-lg border border-border-subtle bg-canvas px-3 py-2"
                    >
                      <div className="text-[11px] text-muted">{item.label}</div>
                      <div className="mt-0.5 truncate font-mono text-xs text-primary">
                        {item.value}
                      </div>
                    </div>
                  ))}
                </div>

                {/* Test Generation */}
                <div className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
                  <label className="block space-y-1.5">
                    <span className="text-xs font-medium text-secondary">
                      Test Generation Prompt
                    </span>
                    <textarea
                      rows={2}
                      value={testPrompt}
                      onChange={(e) => setTestPrompt(e.target.value)}
                      className={inputClass}
                    />
                  </label>

                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <button
                      type="button"
                      onClick={() => void handleRunTest()}
                      disabled={testing || !testPrompt.trim()}
                      className="inline-flex items-center gap-2 rounded-lg bg-mint px-3.5 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
                    >
                      {testResult ? (
                        <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
                      ) : (
                        <Sparkles className="h-3.5 w-3.5" strokeWidth={1.75} />
                      )}
                      <span>
                        {testing
                          ? "Generating test image…"
                          : testResult
                            ? "Generate again"
                            : "Generate test image"}
                      </span>
                    </button>

                    {!testResult?.imageDataUrl && (
                      <span className="text-xs text-muted">
                        Generate and accept a test image to enable activation.
                      </span>
                    )}
                  </div>

                  {testResult?.imageDataUrl && (
                    <div className="overflow-hidden rounded-xl border border-border-subtle bg-canvas">
                      <div className="flex justify-center bg-canvas p-4">
                        <img
                          src={testResult.imageDataUrl}
                          alt="Wizard test output"
                          className="max-h-72 rounded-lg object-contain"
                        />
                      </div>
                      <div className="space-y-3 border-t border-border-subtle bg-surface p-4 text-xs">
                        <dl className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                          <div className="rounded-lg border border-border-subtle bg-canvas px-3 py-2">
                            <dt className="text-[11px] text-muted">Model</dt>
                            <dd className="mt-0.5 flex items-center justify-between gap-2 font-mono text-xs text-primary">
                              <span className="truncate">
                                {testResult.imageModel ?? imageModel}
                              </span>
                              <span className="shrink-0 text-[11px] text-muted">
                                ${testResult.costUsd.toFixed(4)}
                                {testResult.fellBack ? " · fallback" : ""}
                              </span>
                            </dd>
                          </div>
                          <div className="rounded-lg border border-border-subtle bg-canvas px-3 py-2">
                            <dt className="text-[11px] text-muted">Format</dt>
                            <dd className="mt-0.5 font-mono text-xs text-primary">
                              {formatFromMimeType(
                                testResult.imageMimeType,
                                outputFormat,
                              )}
                            </dd>
                          </div>
                          <div className="rounded-lg border border-border-subtle bg-canvas px-3 py-2">
                            <dt className="text-[11px] text-muted">
                              Aspect ratio
                            </dt>
                            <dd className="mt-0.5 font-mono text-xs text-primary">
                              {aspectRatio}
                            </dd>
                          </div>
                          <div className="rounded-lg border border-border-subtle bg-canvas px-3 py-2">
                            <dt className="flex items-center justify-between text-[11px] text-muted">
                              <span>Storage</span>
                              <StatusPill tone="mint" label="Local-only" />
                            </dt>
                            <dd className="mt-0.5 truncate font-mono text-[11px] text-secondary">
                              {testResult.artifactPath ?? artifactFolder}
                            </dd>
                          </div>
                        </dl>

                        {testResult.enhancedPrompt && (
                          <p className="text-secondary">
                            <span className="font-medium text-primary">
                              Enhanced:{" "}
                            </span>
                            {testResult.enhancedPrompt}
                          </p>
                        )}

                        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-3">
                          <div className="flex flex-wrap items-center gap-2">
                            <button
                              type="button"
                              onClick={() => setPreviewOpen(true)}
                              className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-2.5 py-1.5 text-xs font-medium text-primary hover:bg-surface-elevated"
                            >
                              <Eye className="h-3.5 w-3.5" strokeWidth={1.75} />
                              Open preview
                            </button>
                            {testResult.artifactPath && (
                              <button
                                type="button"
                                onClick={() =>
                                  void revealArtifact(testResult.artifactPath!)
                                }
                                className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1.5 text-xs text-secondary hover:border-border-strong hover:text-primary"
                              >
                                <FolderOpen
                                  className="h-3.5 w-3.5"
                                  strokeWidth={1.75}
                                />
                                Reveal
                              </button>
                            )}
                          </div>

                          <button
                            type="button"
                            onClick={() => setTestAccepted(true)}
                            disabled={testAccepted}
                            className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition-colors ${
                              testAccepted
                                ? "border border-mint/40 bg-mint-bg text-mint"
                                : "border border-mint bg-mint-bg text-mint hover:bg-mint hover:text-mint-text"
                            }`}
                          >
                            <CheckCircle2
                              className="h-3.5 w-3.5"
                              strokeWidth={1.75}
                            />
                            <span>
                              {testAccepted
                                ? "Test result accepted"
                                : "Accept test result"}
                            </span>
                          </button>
                        </div>
                      </div>
                    </div>
                  )}

                  {previewOpen && testResult?.imageDataUrl && (
                    <div
                      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-6"
                      role="dialog"
                      aria-modal="true"
                      aria-label="Test image preview"
                    >
                      <div className="flex max-h-full w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-border-strong bg-surface">
                        <div className="flex items-center justify-between border-b border-border-subtle px-4 py-3">
                          <div className="min-w-0">
                            <div className="text-sm font-medium text-primary">
                              Test Output Preview
                            </div>
                            <div className="truncate font-mono text-[11px] text-muted">
                              {testResult.artifactPath ?? artifactFolder}
                            </div>
                          </div>
                          <button
                            type="button"
                            onClick={() => setPreviewOpen(false)}
                            className="rounded-lg p-1.5 text-muted hover:bg-surface-elevated hover:text-primary"
                          >
                            <X className="h-4 w-4" strokeWidth={1.75} />
                          </button>
                        </div>
                        <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto bg-canvas p-6">
                          <img
                            src={testResult.imageDataUrl}
                            alt="Full test output preview"
                            className="max-h-[70vh] rounded-lg object-contain"
                          />
                        </div>
                        <div className="flex items-center justify-between gap-3 border-t border-border-subtle px-4 py-3 text-xs">
                          <span className="font-mono text-secondary">
                            {testResult.imageModel ?? imageModel} ·{" "}
                            {formatFromMimeType(
                              testResult.imageMimeType,
                              outputFormat,
                            )}{" "}
                            · {aspectRatio}
                          </span>
                          {testResult.artifactPath && (
                            <button
                              type="button"
                              onClick={() =>
                                void revealArtifact(testResult.artifactPath!)
                              }
                              className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-1.5 font-medium text-primary hover:bg-surface-elevated"
                            >
                              <FolderOpen
                                className="h-3.5 w-3.5"
                                strokeWidth={1.75}
                              />
                              Reveal in folder
                            </button>
                          )}
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              </>
            )}
          </div>
        </div>

        {/* Right Sticky Preview / Permission Summary Card (w-[320px]) */}
        <aside className="hidden w-[320px] shrink-0 overflow-y-auto border-l border-border-subtle bg-surface p-5 lg:block">
          <div className="space-y-4">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              {step === 2 ? "PERMISSION SUMMARY" : "STYLE PREVIEW"}
            </div>

            <div className="rounded-xl border border-border-subtle bg-canvas p-4">
              <div className="flex items-center gap-3">
                <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-mint/40 bg-mint-bg text-mint">
                  {step === 2 ? (
                    <ShieldCheck className="h-5 w-5" strokeWidth={1.75} />
                  ) : (
                    <ImageIcon className="h-5 w-5" strokeWidth={1.75} />
                  )}
                </div>
                <div className="min-w-0">
                  <div className="truncate font-mono text-xs font-semibold text-primary">
                    @{normalizedSlug || "pixel-gen-style"}
                  </div>
                  <div className="truncate text-[11px] text-secondary">
                    {category} · {outputType}
                  </div>
                </div>
              </div>

              <p className="mt-3 text-xs leading-relaxed text-secondary">
                {description || "No description yet."}
              </p>

              <div className="mt-3 space-y-1.5 border-t border-border-subtle pt-3 text-[11px]">
                <div className="flex justify-between gap-2">
                  <span className="text-muted">Image model</span>
                  <span className="truncate font-mono text-primary">
                    {imageModel}
                  </span>
                </div>
                <div className="flex justify-between gap-2">
                  <span className="text-muted">Enhancer</span>
                  <span className="truncate font-mono text-primary">
                    {enhancerModel}
                  </span>
                </div>
                <div className="flex justify-between gap-2">
                  <span className="text-muted">Output</span>
                  <span className="text-primary">
                    {outputFormat} · {backgroundMode}
                  </span>
                </div>
              </div>
            </div>

            <div className="rounded-xl border border-border-subtle bg-canvas p-4">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                Style Prompt
              </div>
              <p className="mt-2 text-xs leading-relaxed text-secondary">
                {stylePrompt}
              </p>
            </div>

            <div className="rounded-xl border border-border-subtle bg-canvas p-4">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                Destination & Trust
              </div>
              <p className="mt-1.5 truncate font-mono text-[11px] text-secondary">
                {artifactFolder}
              </p>
              <div className="mt-2.5 flex flex-wrap gap-1.5">
                <PolicyBadge policy="allowed" />
                <PolicyBadge policy={refImagePolicy} />
              </div>
            </div>
          </div>
        </aside>
      </div>

      {/* Sticky Bottom Footer */}
      <footer className="flex items-center justify-between gap-3 border-t border-border-subtle bg-sidebar px-6 py-3">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={step === 0 ? onCancel : () => setStep((s) => s - 1)}
            disabled={saving}
            className="rounded-lg border border-border-strong bg-surface px-3.5 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
          >
            {step === 0 ? "Cancel" : "Back"}
          </button>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => void handleSave(false)}
            disabled={saving || !slugValid}
            className="rounded-lg border border-border-subtle bg-surface px-3.5 py-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
          >
            Save draft
          </button>

          {step < WIZARD_STEPS.length - 1 ? (
            <button
              type="button"
              onClick={() => setStep((s) => s + 1)}
              disabled={!slugValid}
              className="rounded-lg bg-mint px-4 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-40"
            >
              Continue
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void handleSave(true)}
              disabled={
                saving ||
                !slugValid ||
                !testAccepted ||
                !testResult?.imageDataUrl
              }
              className="inline-flex items-center gap-1.5 rounded-lg bg-mint px-4 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
            >
              <CheckCircle2 className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{saving ? "Saving…" : "Activate agent"}</span>
            </button>
          )}
        </div>
      </footer>
    </div>
  );
}
