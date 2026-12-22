import { Download, FolderOpen, ImagePlus, RefreshCw } from "lucide-react";
import { Button } from "../../../components/ui";
import { type UiMessage } from "../chat";
import { type ChatModel } from "../hooks/useChat";

export function VariantGridCard({
  model,
  msg,
}: {
  model: ChatModel;
  msg: UiMessage;
}) {
  const variants = msg.variants ?? [];
  if (variants.length === 0) return null;

  const {
    sending,
    setPreviewImage,
    handleReveal,
    handleUseVariantAsReference,
    handleGenerateMoreVariants,
    handleExportArtifact,
  } = model;

  return (
    <div className="mt-3.5 space-y-3">
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        {variants.map((v) => (
          <div
            key={v.artifactId}
            className="overflow-hidden rounded-xl border border-border-subtle bg-canvas"
          >
            <button
              type="button"
              onClick={() =>
                setPreviewImage({
                  url: v.imageDataUrl,
                  title: `Variant #${v.variantIndex + 1} · ${msg.enhancedPrompt ?? ""}`,
                })
              }
              className="flex w-full items-center justify-center bg-[radial-gradient(var(--border-subtle)_1px,transparent_1px)] p-3 [background-size:14px_14px]"
            >
              <img
                src={v.imageDataUrl}
                alt={`Variant ${v.variantIndex + 1}`}
                className="max-h-56 rounded-lg object-contain"
              />
            </button>

            <div className="space-y-2 border-t border-border-subtle bg-surface px-3 py-2.5 text-xs">
              <div className="flex items-center justify-between gap-2 text-[11px] text-muted">
                <span>Variant #{v.variantIndex + 1}</span>
                <span className="font-mono tabular-nums">${v.costUsd.toFixed(4)}</span>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  variant="compact"
                  onClick={() => handleUseVariantAsReference(v)}
                >
                  <ImagePlus className="h-3 w-3 text-mint" strokeWidth={1.75} />
                  <span>Use as reference</span>
                </Button>
                {msg.sourcePrompt && (
                  <Button
                    variant="compact"
                    disabled={sending}
                    onClick={() =>
                      void handleGenerateMoreVariants(
                        msg.sourcePrompt!,
                        v.artifactId,
                        v.filePath,
                      )
                    }
                  >
                    <RefreshCw className="h-3 w-3" strokeWidth={1.75} />
                    <span>More variants</span>
                  </Button>
                )}
                <Button
                  variant="compact"
                  onClick={() => void handleReveal(v.filePath)}
                >
                  <FolderOpen className="h-3 w-3" strokeWidth={1.75} />
                  <span>Open file</span>
                </Button>
                <Button
                  variant="compact"
                  onClick={() => void handleExportArtifact(v.filePath)}
                >
                  <Download className="h-3 w-3" strokeWidth={1.75} />
                  <span>Export</span>
                </Button>
              </div>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
