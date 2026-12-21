import { ImageIcon, ShieldCheck } from "lucide-react";
import { PolicyBadge } from "../../../../components/ui";
import { type GenerativeAgentWizardModel } from "../../hooks/useGenerativeAgentWizard";
import { RoutingMetadataPreview } from "../RoutingMetadataFields";

export function StylePreview({ model }: { model: GenerativeAgentWizardModel }) {
  const {
    step, category, description, outputType,
    imageModel, enhancerModel, stylePrompt, outputFormat,
    backgroundMode, refImagePolicy, referenceTransferPolicy,
    referenceImages, primaryReferenceId, referencePreviews,
    normalizedSlug, artifactFolder,
  } = model;
  const primaryRef =
    referenceImages.find((r) => r.id === primaryReferenceId) ??
    referenceImages[0] ??
    null;
  const primaryPreviewUrl = primaryRef
    ? referencePreviews[primaryRef.id] ?? null
    : null;
  const transferBadgePolicy =
    referenceTransferPolicy === "allow"
      ? "allowed"
      : referenceTransferPolicy === "deny"
        ? "denied"
        : "ask";
  return (
    <aside className="hidden w-[320px] shrink-0 overflow-y-auto border-l border-border-subtle bg-surface p-5 lg:block">
      <div className="space-y-4">
        <RoutingMetadataPreview form={model.routingMetadata} />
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

          {step !== 2 && (
            <div className="mt-3 overflow-hidden rounded-lg border border-border-subtle bg-surface">
              {primaryPreviewUrl ? (
                <img
                  src={primaryPreviewUrl}
                  alt={primaryRef?.filename ?? "Primary style preview"}
                  className="h-28 w-full object-contain bg-[radial-gradient(#1F262E_1px,transparent_1px)] [background-size:10px_10px]"
                />
              ) : (
                <div className="flex h-20 items-center justify-center bg-[radial-gradient(#1F262E_1px,transparent_1px)] [background-size:10px_10px] text-[11px] text-muted">
                  {primaryRef
                    ? `Reference: ${primaryRef.filename} (${primaryRef.width}×${primaryRef.height})`
                    : "Pixel-art default preview"}
                </div>
              )}
            </div>
          )}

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
            <PolicyBadge policy={transferBadgePolicy} />
          </div>
        </div>
      </div>
    </aside>
  );
}
