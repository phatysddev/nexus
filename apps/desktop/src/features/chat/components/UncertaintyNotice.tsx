import { AlertCircle } from "lucide-react";
import "./agentOutput.css";
import { sanitizeDisplayText } from "./structuredOutputUtils";

export function UncertaintyNotice({ notes }: { notes?: string | string[] | null }) {
  if (!notes) return null;

  const rawList = Array.isArray(notes) ? notes : [notes];
  const seen = new Set<string>();
  const items: string[] = [];

  for (const entry of rawList) {
    if (typeof entry !== "string") continue;
    const cleaned = sanitizeDisplayText(entry);
    if (!cleaned || seen.has(cleaned)) continue;
    seen.add(cleaned);
    items.push(cleaned);
  }

  if (items.length === 0) return null;

  return (
    <aside
      role="note"
      aria-label="Uncertainty notice"
      className="uncertainty-notice my-3 flex items-start gap-2 border-l-2 border-[var(--status-amber)] py-0.5 pl-3 text-[0.78125rem] leading-[1.6] text-[var(--text-secondary)]"
    >
      <AlertCircle
        aria-hidden="true"
        size={14}
        strokeWidth={1.75}
        className="mt-[3px] shrink-0 text-[var(--status-amber)]"
      />
      {items.length === 1 ? (
        <p className="min-w-0 flex-1 wrap-anywhere">{items[0]}</p>
      ) : (
        <ul className="min-w-0 flex-1 list-disc space-y-1 pl-4 marker:text-[var(--status-amber)]">
          {items.map((item, idx) => (
            <li key={`${item}-${idx}`} className="wrap-anywhere">
              {item}
            </li>
          ))}
        </ul>
      )}
    </aside>
  );
}
