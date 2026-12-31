import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronLeft, ChevronRight, Copy, FolderOpen, Layers, X } from "lucide-react";
import { redactSecrets } from "../../../lib/redact";
import { extractFilename, type ImageDimensions, type ShowcaseImageItem } from "./imageShowcaseUtils";
import "./agentOutput.css";

interface ImageLightboxModalProps {
  images: ShowcaseImageItem[];
  activeIndex: number;
  onChangeIndex: (index: number) => void;
  itemKind?: "variant" | "attachment";
  pixelated: boolean;
  onTogglePixelated: () => void;
  dimensionsById: Record<string, ImageDimensions>;
  onDimensionsLoaded: (id: string, dims: ImageDimensions) => void;
  isCopied: boolean;
  onCopyPath: (item: ShowcaseImageItem) => void;
  onReveal: (filePath: string) => void;
  onUseAsReference: (item: ShowcaseImageItem) => void;
  onClose: () => void;
}

const iconBtn =
  "inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-secondary outline-offset-2 transition-colors hover:bg-surface-elevated hover:text-primary focus-visible:outline-2 focus-visible:outline-mint";
const chevronBtn =
  "absolute top-1/2 z-10 inline-flex h-10 w-10 -translate-y-1/2 items-center justify-center rounded-full border border-border-subtle bg-surface-glass text-primary backdrop-blur-md outline-offset-2 transition-colors hover:bg-surface-elevated focus-visible:outline-2 focus-visible:outline-mint";

export function ImageLightboxModal({
  images, activeIndex, onChangeIndex, itemKind = "variant", pixelated, onTogglePixelated,
  dimensionsById, onDimensionsLoaded, isCopied, onCopyPath, onReveal, onUseAsReference, onClose,
}: ImageLightboxModalProps) {
  const closeRef = useRef<HTMLButtonElement>(null);
  const safeIndex = images.length > 0 ? Math.min(Math.max(0, activeIndex), images.length - 1) : 0;
  const active = images[safeIndex];
  const hasMultiple = images.length > 1;
  const isAttachment = itemKind === "attachment";

  useEffect(() => {
    const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    closeRef.current?.focus();
    return () => previousFocus?.focus();
  }, []);

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      } else if (hasMultiple && event.key === "ArrowLeft") {
        event.preventDefault();
        onChangeIndex((safeIndex - 1 + images.length) % images.length);
      } else if (hasMultiple && event.key === "ArrowRight") {
        event.preventDefault();
        onChangeIndex((safeIndex + 1) % images.length);
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [hasMultiple, images.length, onChangeIndex, onClose, safeIndex]);

  if (!active || typeof document === "undefined") return null;

  const dims = dimensionsById[active.id];
  const fullPath = active.filePath ? redactSecrets(active.filePath) : undefined;
  const displayName = active.filename ?? extractFilename(active.filePath) ?? active.alt;
  const metaParts = [
    hasMultiple ? (isAttachment ? `${safeIndex + 1} / ${images.length}` : `V${safeIndex + 1} / ${images.length}`) : null,
    dims && dims.width > 0 && dims.height > 0 ? `${dims.width}×${dims.height}` : null,
    active.format ?? null,
    active.exifStripped === true ? "EXIF stripped" : null,
  ].filter((part): part is string => Boolean(part));

  const step = (delta: number) => onChangeIndex((safeIndex + delta + images.length) % images.length);

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Image preview"
      onClick={onClose}
      className="chat-lightbox-backdrop fixed inset-0 z-50 flex flex-col items-center justify-between gap-3 p-4 backdrop-blur-sm sm:p-6"
    >
      <div className="relative flex min-h-0 w-full flex-1 items-center justify-center">
        {hasMultiple && (
          <button
            type="button"
            aria-label="Previous image"
            onClick={(e) => { e.stopPropagation(); step(-1); }}
            className={`${chevronBtn} left-1 sm:left-3`}
          >
            <ChevronLeft className="h-5 w-5" strokeWidth={1.75} />
          </button>
        )}

        <div
          onClick={(e) => e.stopPropagation()}
          className="chat-image-checkerboard inline-flex max-h-[78vh] max-w-[90vw] items-center justify-center overflow-hidden rounded-lg border border-border-subtle"
        >
          <img
            src={active.src}
            alt={active.alt}
            onLoad={(e) => {
              const { naturalWidth, naturalHeight } = e.currentTarget;
              if (naturalWidth > 0 && naturalHeight > 0) {
                onDimensionsLoaded(active.id, { width: naturalWidth, height: naturalHeight });
              }
            }}
            className={`relative z-[1] block max-h-[78vh] max-w-[90vw] rounded-lg object-contain ${pixelated ? "chat-image-pixelated" : ""}`}
          />
        </div>

        {hasMultiple && (
          <button
            type="button"
            aria-label="Next image"
            onClick={(e) => { e.stopPropagation(); step(1); }}
            className={`${chevronBtn} right-1 sm:right-3`}
          >
            <ChevronRight className="h-5 w-5" strokeWidth={1.75} />
          </button>
        )}
      </div>

      <div onClick={(e) => e.stopPropagation()} className="flex w-full max-w-4xl flex-col items-center gap-2.5">
        {hasMultiple && (
          <div role="listbox" aria-label={isAttachment ? "Attached image thumbnails" : "Variant thumbnails"} className="flex max-w-full items-center gap-2 overflow-x-auto pb-0.5">
            {images.map((item, index) => {
              const isActive = index === safeIndex;
              return (
                <button
                  key={item.id}
                  type="button"
                  role="option"
                  aria-selected={isActive}
                  aria-label={isAttachment ? `Select image ${index + 1}` : `Select variant ${index + 1}`}
                  onClick={() => onChangeIndex(index)}
                  className={`chat-image-checkerboard relative h-12 w-12 shrink-0 overflow-hidden rounded-lg border outline-offset-2 transition-all focus-visible:outline-2 focus-visible:outline-mint ${
                    isActive ? "border-mint opacity-100 ring-1 ring-mint/30" : "border-border-subtle opacity-65 hover:opacity-100"
                  }`}
                >
                  <img src={item.src} alt={item.alt} className="relative z-[1] h-full w-full object-cover" />
                  <span className="pointer-events-none absolute bottom-0.5 left-0.5 z-[2] rounded bg-canvas/75 px-1 font-mono text-[10px] leading-tight text-primary backdrop-blur-xs">
                    {isAttachment ? index + 1 : `V${index + 1}`}
                  </span>
                </button>
              );
            })}
          </div>
        )}

        <div className="flex w-full flex-wrap items-center justify-between gap-3 rounded-xl border border-border-subtle bg-surface-glass px-3.5 py-2 backdrop-blur-md">
          <div className="flex min-w-0 flex-1 items-center gap-2 font-mono text-[11px] tabular-nums text-muted">
            {metaParts.length > 0 && <span className="shrink-0 text-secondary">{metaParts.join(" · ")}</span>}
            {metaParts.length > 0 && displayName && <span aria-hidden="true">·</span>}
            <span className="truncate text-primary" title={fullPath ?? displayName}>{displayName}</span>
          </div>

          <div className="flex shrink-0 items-center gap-1" role="toolbar" aria-label="Image actions">
            <button
              type="button"
              aria-pressed={pixelated}
              title={pixelated ? "Disable pixel-crisp rendering" : "Enable pixel-crisp rendering"}
              aria-label="Toggle pixel-crisp rendering"
              onClick={onTogglePixelated}
              className={`inline-flex h-8 shrink-0 items-center justify-center rounded-lg px-2 font-mono text-[11px] font-medium outline-offset-2 transition-colors focus-visible:outline-2 focus-visible:outline-mint ${
                pixelated ? "bg-mint-bg text-mint" : "text-secondary hover:bg-surface-elevated hover:text-primary"
              }`}
            >
              PX
            </button>
            <button
              type="button"
              title="Make variants / Use as reference"
              aria-label="Make variants / Use as reference"
              onClick={() => { onUseAsReference(active); onClose(); }}
              className={iconBtn}
            >
              <Layers className="h-4 w-4" strokeWidth={1.75} />
            </button>
            {active.filePath && (
              <>
                <button type="button" title="Reveal in folder" aria-label="Reveal in folder" onClick={() => onReveal(active.filePath!)} className={iconBtn}>
                  <FolderOpen className="h-4 w-4" strokeWidth={1.75} />
                </button>
                <button
                  type="button"
                  title={isCopied ? "Copied" : "Copy path"}
                  aria-label={isCopied ? "Copied path" : "Copy path"}
                  onClick={() => onCopyPath(active)}
                  className={iconBtn}
                >
                  {isCopied ? <Check className="h-4 w-4 text-mint" strokeWidth={1.75} /> : <Copy className="h-4 w-4" strokeWidth={1.75} />}
                </button>
              </>
            )}
            <button ref={closeRef} type="button" title="Close (Esc)" aria-label="Close" onClick={onClose} className={iconBtn}>
              <X className="h-4 w-4" strokeWidth={1.75} />
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}
