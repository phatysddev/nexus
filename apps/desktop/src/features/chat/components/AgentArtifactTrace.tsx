import { formatArtifactPath } from "../../../lib/format";
import { useEffect, useMemo, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { UiMessage } from "../chat";
import { AgentCopyButton } from "./AgentCopyButton";
import { TraceRow } from "./AgentTraceRow";
import { normalizeMessageImages, type ImageDimensions } from "./imageShowcaseUtils";

function useImageDimensions(src?: string) {
  const [dims, setDims] = useState<ImageDimensions>();
  useEffect(() => {
    setDims(undefined);
    if (!src) return;
    let alive = true;
    const image = new Image();
    image.onload = () => {
      if (alive && image.naturalWidth > 0) setDims({ width: image.naturalWidth, height: image.naturalHeight });
    };
    image.src = src;
    return () => { alive = false; };
  }, [src]);
  return dims;
}

/** Quiet `Artifact` row for the ⓘ Micro-Trace drawer: dimensions · format · path · EXIF. */
export function AgentArtifactTrace({ message }: { message: UiMessage }) {
  const images = useMemo(() => normalizeMessageImages(message), [message]);
  const active = images[0];
  const dims = useImageDimensions(active?.src);
  if (!active) return null;

  const parts = [
    images.length > 1 ? `${images.length} variants` : undefined,
    dims ? `${dims.width}×${dims.height}` : undefined,
    active.format,
  ].filter((part): part is string => Boolean(part));
  const path = active.filePath ? redactSecrets(active.filePath) : undefined;
  const shortPath = active.filePath ? formatArtifactPath(active.filePath) : undefined;

  return (
    <TraceRow label="Artifact">
      <span className="inline-flex min-w-0 flex-wrap items-baseline gap-x-1.5 font-mono tabular-nums text-secondary">
        {parts.map((part, index) => (
          <span key={part}>{index > 0 && <span aria-hidden="true" className="text-muted">· </span>}{part}</span>
        ))}
        {path && shortPath && (
          <span title={shortPath} className="min-w-0">
            {parts.length > 0 && <span aria-hidden="true" className="text-muted">· </span>}
            <AgentCopyButton text={path} label="Copy artifact path" inlineLabel={shortPath} />
          </span>
        )}
        {active.exifStripped && (
          <span className="font-sans text-muted">{(parts.length > 0 || path) && "· "}EXIF stripped</span>
        )}
      </span>
    </TraceRow>
  );
}
