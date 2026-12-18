import { CheckCircle2, Eye, FolderOpen, RefreshCw, Sparkles } from "lucide-react";
import { Card, StatusPill } from "../../../../components/ui";
import { formatUsd } from "../../../../lib/format";
import { revealArtifact } from "../../api";
import { formatFromMimeType } from "../../generative";
import { type GenerativeAgentWizardModel } from "../../hooks/useGenerativeAgentWizard";
import { ImagePreview } from "./ImagePreview";

export function TestStep({ model }: { model: GenerativeAgentWizardModel }) {
  const {
    imageModel, enhancerModel, aspectRatio, outputFormat,
    selectedBrain, testPrompt, setTestPrompt, testing,
    testResult, setTestAccepted, testAccepted, setPreviewOpen,
    normalizedSlug, artifactFolder, handleRunTest, inputClass,
  } = model;
  return (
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
      <Card variant="form">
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
                      {formatUsd(testResult.costUsd, 4)}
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

        <ImagePreview model={model} />
      </Card>
    </>
  );
}
