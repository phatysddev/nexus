import { useEffect, useId, useMemo, useRef, useState } from "react";
import {
  BookOpen,
  Calendar,
  Check,
  ChevronRight,
  FileText,
  Folder,
  Mail,
  Table,
} from "lucide-react";
import { isTauriRuntime, openExternalUrl } from "../api";
import type { UiMessage } from "../chat";
import "./agentOutput.css";
import {
  extractCitationGroups,
  type CitationIconKind,
  type CitationRowItem,
} from "./structuredOutputUtils";

const ICONS: Record<CitationIconKind, typeof Mail> = {
  mail: Mail,
  "book-open": BookOpen,
  table: Table,
  folder: Folder,
  calendar: Calendar,
  "file-text": FileText,
};

function CitationRowContent({ item, copied }: { item: CitationRowItem; copied: boolean }) {
  return (
    <>
      <span className={item.isFile ? "font-mono" : undefined}>{item.title}</span>
      {item.count > 1 && (
        <span className="ml-1 font-mono tabular-nums text-[var(--text-muted)]">
          ×{item.count}
        </span>
      )}
      {item.meta && (
        <span className="text-[var(--text-muted)]"> · {item.meta}</span>
      )}
      {copied && (
        <>
          <Check
            aria-hidden="true"
            size={11}
            strokeWidth={1.75}
            className="ml-1.5 inline text-[var(--accent-mint)]"
          />
          <span role="status" className="sr-only">
            Copied reference
          </span>
        </>
      )}
    </>
  );
}

export function SourceCitationBar({
  message,
  showSourceReferences = true,
  onOpenKnowledge,
}: {
  message: UiMessage;
  showSourceReferences?: boolean;
  onOpenKnowledge?: (filePath?: string) => void;
}) {
  const drawerId = useId();
  const [expandedGroupId, setExpandedGroupId] = useState<string | null>(null);
  const [copiedItemId, setCopiedItemId] = useState<string | null>(null);
  const copyTimerRef = useRef<number | undefined>(undefined);

  const groups = useMemo(() => extractCitationGroups(message), [message]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== undefined) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  if (showSourceReferences === false || groups.length === 0) return null;

  const activeGroup = groups.find((group) => group.id === expandedGroupId) ?? null;

  async function handleCopyItem(item: CitationRowItem) {
    try {
      await navigator.clipboard.writeText(item.copyText);
      setCopiedItemId(item.id);
      if (copyTimerRef.current !== undefined) window.clearTimeout(copyTimerRef.current);
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedItemId(null);
        copyTimerRef.current = undefined;
      }, 1500);
    } catch {
      // Clipboard access can be denied in restricted contexts.
    }
  }

  return (
    <div className="source-citation-bar mt-3">
      <div
        role="group"
        aria-label="Source citations"
        className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[0.71875rem] text-[var(--text-muted)]"
      >
        {groups.map((group, idx) => {
          const Icon = ICONS[group.icon];
          const isExpanded = activeGroup?.id === group.id;
          const unit = group.count === 1 ? group.unitSingular : group.unitPlural;

          return (
            <span key={group.id} className="inline-flex items-center gap-2.5">
              {idx > 0 && <span aria-hidden="true">·</span>}
              <button
                type="button"
                aria-expanded={isExpanded}
                aria-controls={drawerId}
                onClick={() => setExpandedGroupId(isExpanded ? null : group.id)}
                className="inline-flex items-center gap-1 rounded-sm outline-offset-2 transition-colors hover:text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)]"
              >
                <Icon aria-hidden="true" size={12} strokeWidth={1.75} className="shrink-0" />
                <span>{group.label}</span>
                <span aria-hidden="true">·</span>
                <span className="font-mono tabular-nums">
                  {group.count} {unit}
                </span>
                <ChevronRight
                  aria-hidden="true"
                  size={11}
                  strokeWidth={1.75}
                  className={`shrink-0 transition-transform ${isExpanded ? "rotate-90" : ""}`}
                />
              </button>
            </span>
          );
        })}
      </div>

      <div
        id={drawerId}
        hidden={!activeGroup}
        className="source-citation-drawer mt-1.5 mb-1 border-l border-[var(--border-subtle)] pl-3 text-[0.71875rem] leading-5"
      >
        {activeGroup && (
          <ul className="space-y-1" aria-label={`${activeGroup.label} references`}>
            {activeGroup.items.map((item) => {
              const copied = copiedItemId === item.id;
              const rowClass =
                "max-w-full rounded-sm text-left wrap-anywhere text-[var(--text-secondary)] outline-offset-2 transition-colors hover:text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)]";

              return (
                <li key={item.id}>
                  {item.isBrainFile && onOpenKnowledge ? (
                    <button
                      type="button"
                      title={item.hoverTitle}
                      onClick={() => onOpenKnowledge(item.path)}
                      className={rowClass}
                    >
                      <CitationRowContent item={item} copied={copied} />
                    </button>
                  ) : item.safeUrl ? (
                    <a
                      href={item.safeUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      title={item.hoverTitle}
                      onClick={(event) => {
                        if (isTauriRuntime()) {
                          event.preventDefault();
                          void openExternalUrl(item.safeUrl!).catch(() => {});
                        }
                      }}
                      className={`inline-block underline decoration-[var(--border-strong)] underline-offset-2 ${rowClass}`}
                    >
                      <CitationRowContent item={item} copied={copied} />
                    </a>
                  ) : (
                    <button
                      type="button"
                      title={copied ? "Copied" : `${item.hoverTitle} (click to copy)`}
                      onClick={() => void handleCopyItem(item)}
                      className={rowClass}
                    >
                      <CitationRowContent item={item} copied={copied} />
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}
