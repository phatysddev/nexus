import { useRef, useState } from "react";
import { Lock, Star, Trash2, Upload, Globe } from "lucide-react";
import { StatusPill, ToggleSwitch } from "../../../../components/ui";
import type { VariantFidelity } from "../../../../types";
import { type GenerativeAgentWizardModel } from "../../hooks/useGenerativeAgentWizard";

export function ReferenceImagesManager({
  model,
}: {
  model: GenerativeAgentWizardModel;
}) {
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [dragging, setDragging] = useState(false);
  const {
    referenceImages,
    primaryReferenceId,
    setPrimaryReferenceId,
    referencePreviews,
    uploadingRef,
    handleUploadReferenceFiles,
    handleDeleteReference,
    handleToggleReferencePrivacy,
    variantCount,
    setVariantCount,
    variantFidelity,
    setVariantFidelity,
    preservePalette,
    setPreservePalette,
    inputClass,
  } = model;

  return (
    <div className="space-y-4 border-t border-border-subtle pt-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-xs font-medium text-primary">
            Reference Images (PNG / JPEG / WebP)
          </div>
          <div className="text-[11px] text-muted">
            Stored under ~/.config/nexus/assets/references/ with EXIF stripped on upload.
          </div>
        </div>
        <button
          type="button"
          disabled={uploadingRef}
          onClick={() => fileInputRef.current?.click()}
          className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
        >
          <Upload className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          <span>{uploadingRef ? "Uploading…" : "Upload image"}</span>
        </button>
        <input
          ref={fileInputRef}
          type="file"
          accept="image/png,image/jpeg,image/webp"
          multiple
          className="hidden"
          onChange={(e) => {
            if (e.target.files) void handleUploadReferenceFiles(e.target.files);
            e.target.value = "";
          }}
        />
      </div>

      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragging(false);
          if (e.dataTransfer.files?.length) {
            void handleUploadReferenceFiles(e.dataTransfer.files);
          }
        }}
        className={`rounded-xl border border-dashed p-3 text-center text-xs transition-colors ${
          dragging
            ? "border-mint bg-mint-bg/30 text-mint"
            : "border-border-subtle bg-canvas text-muted"
        }`}
      >
        Drag and drop reference sprites or concept art here (max 10 MiB each).
      </div>

      {referenceImages.length > 0 && (
        <div className="space-y-2">
          {referenceImages.map((img) => {
            const isPrimary = primaryReferenceId === img.id;
            const isPrivate = img.privacy_tier === "private";
            const thumb = referencePreviews[img.id];
            return (
              <div
                key={img.id}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs"
              >
                <div className="flex min-w-0 items-center gap-2.5">
                  {thumb ? (
                    <img
                      src={thumb}
                      alt={img.filename}
                      className="h-9 w-9 shrink-0 rounded border border-border-subtle object-cover"
                    />
                  ) : (
                    <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded border border-border-subtle bg-surface font-mono text-[10px] text-muted">
                      IMG
                    </div>
                  )}
                  <div className="min-w-0">
                    <div className="truncate font-mono text-primary">
                      {img.filename}
                    </div>
                    <div className="text-[11px] text-muted">
                      {img.width}×{img.height} · {img.mime_type}
                    </div>
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() =>
                      void handleToggleReferencePrivacy(
                        img.id,
                        isPrivate ? "public" : "private",
                      )
                    }
                    title="Toggle Private vs Public transfer tier"
                    className="inline-flex items-center gap-1"
                  >
                    <StatusPill
                      tone={isPrivate ? "amber" : "mint"}
                      label={isPrivate ? "Private" : "Public"}
                    />
                    {isPrivate ? (
                      <Lock className="h-3 w-3 text-amber" strokeWidth={1.75} />
                    ) : (
                      <Globe className="h-3 w-3 text-mint" strokeWidth={1.75} />
                    )}
                  </button>

                  <button
                    type="button"
                    onClick={() => setPrimaryReferenceId(img.id)}
                    className={`inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] ${
                      isPrimary
                        ? "border-mint/40 bg-mint-bg text-mint"
                        : "border-border-subtle bg-surface text-secondary hover:text-primary"
                    }`}
                  >
                    <Star className="h-3 w-3" strokeWidth={1.75} />
                    <span>{isPrimary ? "Primary" : "Set primary"}</span>
                  </button>

                  <button
                    type="button"
                    onClick={() => void handleDeleteReference(img.id)}
                    className="rounded-lg border border-border-subtle bg-surface p-1 text-danger hover:border-danger/40"
                    title="Delete reference image"
                  >
                    <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      <div className="grid grid-cols-1 gap-3 border-t border-border-subtle pt-3 sm:grid-cols-3">
        <label className="block space-y-1">
          <span className="text-[11px] text-muted">Variant Count (1–6)</span>
          <input
            type="number"
            min={1}
            max={6}
            value={variantCount}
            onChange={(e) =>
              setVariantCount(
                Math.max(1, Math.min(6, Number(e.target.value) || 4)),
              )
            }
            className={`${inputClass} font-mono`}
          />
        </label>

        <label className="block space-y-1">
          <span className="text-[11px] text-muted">Style Fidelity</span>
          <select
            value={variantFidelity}
            onChange={(e) =>
              setVariantFidelity(e.target.value as VariantFidelity)
            }
            className={inputClass}
          >
            <option value="strict">Strict</option>
            <option value="balanced">Balanced</option>
            <option value="creative">Creative</option>
          </select>
        </label>

        <div className="flex items-center justify-between gap-2 rounded-lg border border-border-subtle bg-canvas px-3 py-2">
          <span className="text-xs text-primary">Preserve palette</span>
          <ToggleSwitch
            checked={preservePalette}
            label="Preserve palette"
            onChange={setPreservePalette}
          />
        </div>
      </div>
    </div>
  );
}
