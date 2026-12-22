import { redactSecrets } from "../../../lib/redact";
import type { VariantArtifactOutput } from "../../../types";
import type { UiMessage } from "../chat";

export interface ImageDimensions {
  width: number;
  height: number;
}

export interface ShowcaseImageItem {
  id: string;
  src: string;
  alt: string;
  filePath?: string;
  filename?: string;
  format?: string;
  exifStripped?: boolean;
  artifactId?: string;
  variantIndex?: number;
  variant?: VariantArtifactOutput;
}

const SAFE_DATA_IMAGE_RE = /^data:image\/(?:png|jpeg|jpg|webp|gif|bmp|avif);base64,[A-Za-z0-9+/=\s]+$/i;
const SAFE_ASSET_ORIGIN_RE = /^https?:\/\/asset\.localhost\//i;
const DATA_MIME_RE = /^data:image\/([a-z0-9+.-]+);/i;
const EXTENSION_RE = /\.([a-z0-9]+)$/i;

const FORMAT_MAP: Record<string, string> = {
  png: "PNG",
  jpg: "JPEG",
  jpeg: "JPEG",
  webp: "WEBP",
  gif: "GIF",
  bmp: "BMP",
  avif: "AVIF",
};

export function toSafeImageSrc(url?: string | null): string | null {
  if (!url) return null;
  const trimmed = url.trim();
  if (!trimmed) return null;
  if (SAFE_DATA_IMAGE_RE.test(trimmed)) return trimmed;
  if (trimmed.startsWith("blob:")) return trimmed;
  if (trimmed.startsWith("asset:")) return trimmed;
  if (SAFE_ASSET_ORIGIN_RE.test(trimmed)) return trimmed;
  if (trimmed.startsWith("/") && !trimmed.startsWith("//")) return trimmed;
  return null;
}

export function extractFilename(path?: string | null): string | null {
  if (!path) return null;
  const redacted = redactSecrets(path.trim());
  if (!redacted) return null;
  const name = redacted.split(/[/\\]/).pop();
  return name && name.length > 0 ? name : null;
}

export function collapseHomePath(rawPath: string): string {
  const redacted = redactSecrets(rawPath.trim());
  if (!redacted) return "";

  let collapsed = redacted;
  if (/^\/Users\/[^/]+\//.test(redacted)) {
    collapsed = redacted.replace(/^\/Users\/[^/]+\//, "~/");
  } else if (/^\/home\/[^/]+\//.test(redacted)) {
    collapsed = redacted.replace(/^\/home\/[^/]+\//, "~/");
  } else if (/^[A-Za-z]:\\Users\\[^\\]+\\/.test(redacted)) {
    collapsed = redacted
      .replace(/^[A-Za-z]:\\Users\\[^\\]+\\/, "~/")
      .replace(/\\/g, "/");
  } else if (/^[A-Za-z]:\/Users\/[^/]+\//.test(redacted)) {
    collapsed = redacted.replace(/^[A-Za-z]:\/Users\/[^/]+\//, "~/");
  }

  if (collapsed.startsWith("~/")) {
    const rest = collapsed.slice(2);
    const segments = rest.split("/").filter(Boolean);
    if (segments.length > 4) {
      return `~/.../${segments.slice(-3).join("/")}`;
    }
  }

  return collapsed;
}

export function detectImageFormat(
  mimeType?: string | null,
  src?: string | null,
  filePath?: string | null,
): string | null {
  if (mimeType) {
    const sub = mimeType.toLowerCase().trim().replace(/^image\//, "");
    if (FORMAT_MAP[sub]) return FORMAT_MAP[sub];
  }
  if (src) {
    const match = DATA_MIME_RE.exec(src.trim());
    if (match) {
      const sub = match[1].toLowerCase();
      if (FORMAT_MAP[sub]) return FORMAT_MAP[sub];
    }
  }
  if (filePath) {
    const filename = extractFilename(filePath);
    if (filename) {
      const extMatch = EXTENSION_RE.exec(filename);
      if (extMatch) {
        const ext = extMatch[1].toLowerCase();
        if (FORMAT_MAP[ext]) return FORMAT_MAP[ext];
      }
    }
  }
  return null;
}

export function normalizeMessageImages(msg: UiMessage): ShowcaseImageItem[] {
  if (msg.variants && msg.variants.length > 0) {
    const items: ShowcaseImageItem[] = [];
    for (const v of msg.variants) {
      const src = toSafeImageSrc(v.imageDataUrl);
      if (!src) continue;
      const filename = extractFilename(v.filePath) ?? undefined;
      const format = detectImageFormat(null, src, v.filePath) ?? undefined;
      items.push({
        id: v.artifactId,
        src,
        alt: redactSecrets(v.revisedPrompt ?? msg.enhancedPrompt ?? `Variant ${v.variantIndex + 1}`),
        filePath: v.filePath || undefined,
        filename,
        format,
        exifStripped: msg.exifStripped === true ? true : undefined,
        artifactId: v.artifactId,
        variantIndex: v.variantIndex,
        variant: v,
      });
    }
    return items;
  }

  const singleSrc = toSafeImageSrc(msg.imageDataUrl);
  if (!singleSrc) return [];

  const filePath = msg.artifactPath || undefined;
  const filename = extractFilename(filePath) ?? undefined;
  const format = detectImageFormat(msg.imageMimeType, singleSrc, filePath) ?? undefined;

  return [
    {
      id: msg.artifactId ?? `${msg.id}-hero`,
      artifactId: msg.artifactId ?? undefined,
      src: singleSrc,
      alt: redactSecrets(msg.enhancedPrompt ?? "Generated artifact"),
      filePath,
      filename,
      format,
      exifStripped: msg.exifStripped === true ? true : undefined,
    },
  ];
}

export function buildCaptionParts(
  item: ShowcaseImageItem,
  index: number,
  total: number,
  dims?: ImageDimensions,
): string[] {
  const parts: string[] = [];
  if (total > 1) {
    parts.push(`V${index + 1} / ${total}`);
  }
  if (dims && dims.width > 0 && dims.height > 0) {
    parts.push(`${dims.width}×${dims.height}`);
  }
  if (item.format) {
    parts.push(item.format);
  }
  if (item.exifStripped === true) {
    parts.push("EXIF stripped");
  }
  if (item.filePath) {
    const collapsed = collapseHomePath(item.filePath);
    if (collapsed) parts.push(collapsed);
  }
  return parts;
}

export function parseAspectRatioCss(ratio?: string | null): string | undefined {
  if (!ratio) return undefined;
  const match = /^\s*(\d+(?:\.\d+)?)\s*[:x×/]\s*(\d+(?:\.\d+)?)\s*$/i.exec(ratio);
  if (!match) return undefined;
  const w = Number(match[1]);
  const h = Number(match[2]);
  if (!Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) return undefined;
  const value = w / h;
  if (value < 0.4 || value > 2.5) return undefined;
  return `${w} / ${h}`;
}
