import { useCallback, useMemo, useState, type KeyboardEvent } from "react";
import { Check, ChevronLeft, ChevronRight, Copy, FolderOpen, Layers, Maximize2 } from "lucide-react";
import { redactSecrets } from "../../../lib/redact";
import type { UiMessage } from "../chat";
import type { ChatModel } from "../hooks/useChat";
import { ImageLightboxModal } from "./ImageLightboxModal";
import { buildCaptionParts, normalizeMessageImages, type ImageDimensions, type ShowcaseImageItem } from "./imageShowcaseUtils";
import "./agentOutput.css";

const barActionClass =
  "inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-secondary outline-offset-2 transition-colors hover:bg-surface-elevated hover:text-primary focus-visible:outline-2 focus-visible:outline-mint";
const heroChevronClass =
  "absolute top-1/2 z-10 inline-flex h-8 w-8 -translate-y-1/2 items-center justify-center rounded-full border border-border-subtle bg-canvas/75 text-primary opacity-0 backdrop-blur-md outline-offset-2 transition-opacity hover:bg-surface-elevated group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 focus-visible:outline-2 focus-visible:outline-mint";

export function ChatImageShowcase({ model, msg }: { model: ChatModel; msg: UiMessage }) {
  const { copiedId, handleCopyPath, handleReveal, handleUseImageAsReference } = model;
  const images = useMemo(() => normalizeMessageImages(msg), [msg]);
  const [activeIndex, setActiveIndex] = useState(() =>
    Math.max(0, images.findIndex((image) => image.artifactId && image.artifactId === model.activeArtifactId)),
  );
  const [pixelated, setPixelated] = useState(false);
  const [lightboxOpen, setLightboxOpen] = useState(false);
  const [dimensionsById, setDimensionsById] = useState<Record<string, ImageDimensions>>({});

  const handleDimensionsLoaded = useCallback((id: string, dims: ImageDimensions) => {
    setDimensionsById((prev) => {
      const existing = prev[id];
      if (existing && existing.width === dims.width && existing.height === dims.height) return prev;
      return { ...prev, [id]: dims };
    });
  }, []);

  if (images.length === 0) return null;

  const safeIndex = Math.min(Math.max(0, activeIndex), images.length - 1);
  const active = images[safeIndex];
  const hasMultiple = images.length > 1;
  const isCopied = copiedId === `${msg.id}:${active.id}`;
  const captionParts = buildCaptionParts(active, safeIndex, images.length, dimensionsById[active.id]);
  const lineageLabel = msg.editedFrom || msg.variantLineageLabel;
  function selectVariant(index: number) {
    setActiveIndex(index);
    const artifactId = images[index]?.artifactId;
    if (artifactId) model.selectActiveArtifact(msg.id, artifactId);
  }
  const fullPathTitle = active.filePath ? redactSecrets(active.filePath) : undefined;

  const stepVariant = (delta: number) => {
    if (hasMultiple) selectVariant((safeIndex + delta + images.length) % images.length);
  };

  function handleContainerKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (!hasMultiple || lightboxOpen) return;
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      stepVariant(-1);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      stepVariant(1);
    }
  }

  const handleUseAsReference = (item: ShowcaseImageItem) =>
    handleUseImageAsReference({ imageDataUrl: item.src, filePath: item.filePath, filename: item.filename });

  const handleCopyItemPath = (item: ShowcaseImageItem) => {
    if (item.filePath) void handleCopyPath(`${msg.id}:${item.id}`, item.filePath);
  };

  return (
    <div
      className="mt-2.5 max-w-[560px] rounded-xl outline-offset-4 focus-visible:outline-2 focus-visible:outline-mint"
      tabIndex={hasMultiple ? 0 : undefined}
      onKeyDown={handleContainerKeyDown}
    >
      {lineageLabel && (
        <div className="mb-1.5 flex items-center gap-1.5 text-[11.5px] text-muted">
          <span className="truncate">
            {msg.editedFrom ? "Edited from" : "Variant of"} {redactSecrets(lineageLabel)}
            {hasMultiple ? ` · ${images.length} outputs` : ""}
          </span>
        </div>
      )}

      <div className="chat-image-checkerboard group relative inline-flex max-w-full items-center justify-center overflow-hidden rounded-xl border border-border-subtle">
        <button
          type="button"
          onClick={() => setLightboxOpen(true)}
          aria-label={hasMultiple ? `Open fullscreen preview (variant ${safeIndex + 1} of ${images.length})` : "Open fullscreen preview"}
          className="relative z-[1] block max-w-full cursor-zoom-in rounded-xl outline-offset-[-2px] focus-visible:outline-2 focus-visible:outline-mint"
        >
          <img
            src={active.src}
            alt={active.alt}
            onLoad={(e) => {
              const { naturalWidth, naturalHeight } = e.currentTarget;
              if (naturalWidth > 0 && naturalHeight > 0) {
                handleDimensionsLoaded(active.id, { width: naturalWidth, height: naturalHeight });
              }
            }}
            className={`block max-h-[460px] w-auto max-w-full object-contain ${pixelated ? "chat-image-pixelated" : ""}`}
          />
        </button>

        {hasMultiple && (
          <>
            <button type="button" aria-label="Previous variant" onClick={() => stepVariant(-1)} className={`${heroChevronClass} left-2`}>
              <ChevronLeft className="h-4 w-4" strokeWidth={1.75} />
            </button>
            <button type="button" aria-label="Next variant" onClick={() => stepVariant(1)} className={`${heroChevronClass} right-2`}>
              <ChevronRight className="h-4 w-4" strokeWidth={1.75} />
            </button>
          </>
        )}

        <div
          role="toolbar"
          aria-label="Active image actions"
          className="absolute right-2 top-2 z-10 flex items-center gap-0.5 rounded-lg border border-border-subtle bg-canvas/75 p-1 opacity-0 backdrop-blur-md transition-opacity group-hover:opacity-100 group-focus-within:opacity-100"
        >
          <button type="button" title="Open fullscreen" aria-label="Open fullscreen" onClick={() => setLightboxOpen(true)} className={barActionClass}>
            <Maximize2 className="h-3.5 w-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            aria-pressed={pixelated}
            title={pixelated ? "Disable pixel-crisp rendering" : "Enable pixel-crisp rendering"}
            aria-label="Toggle pixel-crisp rendering"
            onClick={() => setPixelated((prev) => !prev)}
            className={`inline-flex h-7 shrink-0 items-center justify-center rounded-md px-1.5 font-mono text-[10.5px] font-medium outline-offset-2 transition-colors focus-visible:outline-2 focus-visible:outline-mint ${
              pixelated ? "bg-mint-bg text-mint" : "text-secondary hover:bg-surface-elevated hover:text-primary"
            }`}
          >
            PX
          </button>
          <button type="button" title="Make variants / Use as reference" aria-label="Make variants / Use as reference" onClick={() => handleUseAsReference(active)} className={barActionClass}>
            <Layers className="h-3.5 w-3.5" strokeWidth={1.75} />
          </button>
          {active.filePath && (
            <>
              <button type="button" title="Reveal in folder" aria-label="Reveal in folder" onClick={() => void handleReveal(active.filePath!)} className={barActionClass}>
                <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
              </button>
              <button
                type="button"
                title={isCopied ? "Copied" : "Copy path"}
                aria-label={isCopied ? "Copied path" : "Copy path"}
                onClick={() => handleCopyItemPath(active)}
                className={barActionClass}
              >
                {isCopied ? <Check className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} /> : <Copy className="h-3.5 w-3.5" strokeWidth={1.75} />}
              </button>
            </>
          )}
        </div>
      </div>

      {hasMultiple && (
        <div role="listbox" aria-label="Generated variants" className="mt-2.5 flex items-center gap-2 overflow-x-auto pb-0.5">
          {images.map((item, index) => {
            const isActive = index === safeIndex;
            return (
              <button
                key={item.id}
                type="button"
                role="option"
                aria-selected={isActive}
                aria-label={`Select variant ${index + 1}`}
                onClick={() => selectVariant(index)}
                className={`chat-image-checkerboard relative h-14 w-14 shrink-0 overflow-hidden rounded-lg border outline-offset-2 transition-all focus-visible:outline-2 focus-visible:outline-mint sm:h-16 sm:w-16 ${
                  isActive ? "border-mint opacity-100 ring-1 ring-mint/30" : "border-border-subtle opacity-65 hover:opacity-100"
                }`}
              >
                <img src={item.src} alt={item.alt} className="relative z-[1] h-full w-full object-cover" />
                <span className="pointer-events-none absolute bottom-1 left-1 z-[2] rounded bg-canvas/75 px-1 font-mono text-[10px] leading-tight text-primary backdrop-blur-xs">
                  V{index + 1}
                </span>
              </button>
            );
          })}
        </div>
      )}

      {captionParts.length > 0 && (
        <div className="mt-2 truncate font-mono text-[11px] tabular-nums text-muted" title={fullPathTitle}>
          {captionParts.join(" · ")}
        </div>
      )}

      {lightboxOpen && (
        <ImageLightboxModal
          images={images}
          activeIndex={safeIndex}
          onChangeIndex={selectVariant}
          pixelated={pixelated}
          onTogglePixelated={() => setPixelated((prev) => !prev)}
          dimensionsById={dimensionsById}
          onDimensionsLoaded={handleDimensionsLoaded}
          isCopied={isCopied}
          onCopyPath={handleCopyItemPath}
          onReveal={(path) => void handleReveal(path)}
          onUseAsReference={handleUseAsReference}
          onClose={() => setLightboxOpen(false)}
        />
      )}
    </div>
  );
}
