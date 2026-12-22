import { parseAspectRatioCss } from "./imageShowcaseUtils";
import "./agentOutput.css";

export function ChatImageSkeleton({
  count = 1,
  aspectRatio,
}: {
  count?: number;
  aspectRatio?: string | null;
}) {
  const cssRatio = parseAspectRatioCss(aspectRatio);
  const thumbCount = count > 1 ? Math.min(count, 6) : 0;

  return (
    <div
      className="mt-2 max-w-[560px]"
      role="status"
      aria-label={thumbCount > 0 ? `Generating ${thumbCount} image variants` : "Generating image"}
    >
      <div
        className={`chat-image-skeleton-shimmer w-[340px] max-w-full rounded-xl border border-border-subtle sm:w-[420px] ${
          cssRatio ? "max-h-[420px]" : "aspect-square"
        }`}
        style={cssRatio ? { aspectRatio: cssRatio } : undefined}
      />

      {thumbCount > 0 && (
        <div className="mt-2.5 flex items-center gap-2 overflow-x-auto pb-0.5" aria-hidden="true">
          {Array.from({ length: thumbCount }, (_, idx) => (
            <div
              key={idx}
              className="chat-image-skeleton-shimmer h-14 w-14 shrink-0 rounded-lg border border-border-subtle sm:h-16 sm:w-16"
            />
          ))}
        </div>
      )}
    </div>
  );
}
