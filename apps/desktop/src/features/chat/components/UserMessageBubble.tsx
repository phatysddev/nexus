import { useCallback, useMemo, useState } from "react";
import { ImageOff } from "lucide-react";
import type { UiMessage, UiUserAttachment } from "../chat";
import type { ChatModel } from "../hooks/useChat";
import { ImageLightboxModal } from "./ImageLightboxModal";
import {
  detectImageFormat,
  safeAttachmentBasename,
  toSafeAttachmentPreviewSrc,
  type ImageDimensions,
  type ShowcaseImageItem,
} from "./imageShowcaseUtils";

function MissingAttachmentChip({ filename }: { filename: string }) {
  return (
    <div
      title={filename}
      className="inline-flex max-w-[220px] items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--surface-recessed)] px-2.5 py-1.5 text-xs text-[var(--text-muted)]"
    >
      <ImageOff className="h-3.5 w-3.5 shrink-0" strokeWidth={1.75} />
      <span className="truncate font-mono text-[11px]">{filename}</span>
    </div>
  );
}

interface AttachmentEntry {
  attachment: UiUserAttachment;
  displayName: string;
  previewSrc: string | null;
  broken: boolean;
  lightboxItem?: ShowcaseImageItem;
  lightboxIndex: number;
}

export function UserMessageBubble({
  model,
  message,
}: {
  model: ChatModel;
  message: UiMessage;
}) {
  const attachments = message.attachments;
  const hasAttachments = Boolean(attachments && attachments.length > 0);
  const isSingle = attachments?.length === 1;
  const hasTextOrAgent = message.content.trim().length > 0 || Boolean(message.agent);

  const [brokenIds, setBrokenIds] = useState<Record<string, boolean>>({});
  const [lightboxOpen, setLightboxOpen] = useState(false);
  const [lightboxIndex, setLightboxIndex] = useState(0);
  const [pixelated, setPixelated] = useState(false);
  const [dimensionsById, setDimensionsById] = useState<Record<string, ImageDimensions>>({});

  const handleDimensionsLoaded = useCallback((id: string, dims: ImageDimensions) => {
    setDimensionsById((prev) => {
      const existing = prev[id];
      if (existing && existing.width === dims.width && existing.height === dims.height) return prev;
      return { ...prev, [id]: dims };
    });
  }, []);

  const handleMarkBroken = useCallback((id: string) => {
    setBrokenIds((prev) => (prev[id] ? prev : { ...prev, [id]: true }));
  }, []);

  const { entries, lightboxItems, seededDimensions } = useMemo(() => {
    const list: AttachmentEntry[] = [];
    const items: ShowcaseImageItem[] = [];
    const seeded: Record<string, ImageDimensions> = {};

    for (const att of attachments ?? []) {
      const displayName = safeAttachmentBasename(att.filename);
      const previewSrc = toSafeAttachmentPreviewSrc(att.previewSrc);
      const broken = !previewSrc || Boolean(brokenIds[att.id]);
      let item: ShowcaseImageItem | undefined;
      let idx = -1;

      if (previewSrc && !broken) {
        const format = detectImageFormat(att.mimeType, previewSrc, displayName) ?? undefined;
        // Intentionally omit filePath so raw host paths never leak in tooltips or Lightbox UI.
        item = {
          id: att.id,
          src: previewSrc,
          alt: displayName,
          filename: displayName,
          format,
          artifactId: att.artifactId,
        };
        idx = items.length;
        items.push(item);
        if (att.width && att.width > 0 && att.height && att.height > 0) {
          seeded[att.id] = { width: att.width, height: att.height };
        }
      }

      list.push({
        attachment: att,
        displayName,
        previewSrc,
        broken,
        lightboxItem: item,
        lightboxIndex: idx,
      });
    }

    return { entries: list, lightboxItems: items, seededDimensions: seeded };
  }, [attachments, brokenIds]);

  const mergedDimensions = useMemo(
    () => ({ ...seededDimensions, ...dimensionsById }),
    [dimensionsById, seededDimensions],
  );

  const safeLightboxIndex =
    lightboxItems.length > 0
      ? Math.min(Math.max(0, lightboxIndex), lightboxItems.length - 1)
      : 0;

  return (
    <div className="flex justify-end">
      <div className="flex max-w-[82%] flex-col items-end gap-1.5">
        {hasAttachments && (
          <div
            className={
              isSingle
                ? "flex justify-end"
                : "flex max-w-[320px] flex-wrap justify-end gap-1.5"
            }
          >
            {entries.map((entry) => {
              if (entry.broken || !entry.previewSrc) {
                return (
                  <MissingAttachmentChip
                    key={entry.attachment.id}
                    filename={entry.displayName}
                  />
                );
              }
              return (
                <button
                  key={entry.attachment.id}
                  type="button"
                  title={entry.displayName}
                  aria-label={`Open preview for ${entry.displayName}`}
                  onClick={() => {
                    if (entry.lightboxIndex >= 0) {
                      setLightboxIndex(entry.lightboxIndex);
                      setLightboxOpen(true);
                    }
                  }}
                  className={
                    isSingle
                      ? "block max-h-[180px] max-w-[220px] cursor-zoom-in overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--surface-recessed)] outline-offset-2 transition-opacity hover:opacity-95 focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)]"
                      : "block h-20 w-20 cursor-zoom-in overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--surface-recessed)] outline-offset-2 transition-opacity hover:opacity-95 focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)] sm:h-24 sm:w-24"
                  }
                >
                  <img
                    src={entry.previewSrc}
                    alt={entry.displayName}
                    onLoad={(e) => {
                      const { naturalWidth, naturalHeight } = e.currentTarget;
                      if (naturalWidth > 0 && naturalHeight > 0) {
                        handleDimensionsLoaded(entry.attachment.id, {
                          width: naturalWidth,
                          height: naturalHeight,
                        });
                      }
                    }}
                    onError={() => handleMarkBroken(entry.attachment.id)}
                    className={
                      isSingle
                        ? "block h-auto max-h-[180px] min-h-[48px] w-auto min-w-[48px] max-w-[220px] object-cover"
                        : "block h-full w-full object-cover"
                    }
                  />
                </button>
              );
            })}
          </div>
        )}

        {hasTextOrAgent && (
          <div className="max-w-full rounded-xl border border-[var(--border-strong)] bg-[var(--bg-surface-elevated)] px-4 py-3 text-[13px] leading-relaxed text-[var(--text-primary)]">
            {message.agent && (
              <div className="mb-1 font-mono text-[11px] font-medium text-[var(--accent-mint)]">
                @{message.agent}
              </div>
            )}
            {message.content.trim().length > 0 && (
              <p className="whitespace-pre-wrap wrap-anywhere">{message.content}</p>
            )}
          </div>
        )}
      </div>

      {lightboxOpen && lightboxItems.length > 0 && (
        <ImageLightboxModal
          images={lightboxItems}
          activeIndex={safeLightboxIndex}
          onChangeIndex={setLightboxIndex}
          itemKind="attachment"
          pixelated={pixelated}
          onTogglePixelated={() => setPixelated((prev) => !prev)}
          dimensionsById={mergedDimensions}
          onDimensionsLoaded={handleDimensionsLoaded}
          isCopied={false}
          onCopyPath={() => {}}
          onReveal={() => {}}
          onUseAsReference={(item) =>
            model.handleUseImageAsReference({
              imageDataUrl: item.src,
              filename: item.filename,
            })
          }
          onClose={() => setLightboxOpen(false)}
        />
      )}
    </div>
  );
}
