import { FileText, Search, Sparkles } from "lucide-react";
import { type BrainMatchMode } from "../../../types";
import { type KnowledgeModel } from "../hooks/useKnowledge";

const MODE_BADGE: Record<BrainMatchMode, { label: string; cls: string }> = {
  hybrid: {
    label: "Hybrid",
    cls: "border-mint/30 bg-mint-bg text-mint",
  },
  vector: {
    label: "Vector",
    cls: "border-border-strong bg-surface-elevated text-primary",
  },
  keyword: {
    label: "Keyword",
    cls: "border-amber/30 bg-amber-bg text-amber",
  },
};

export function BrainSearchResults({ model }: { model: KnowledgeModel }) {
  const { search, searching, searchHits, activeEntry, setSelectedPath } = model;

  if (searching && searchHits.length === 0) {
    return (
      <div className="mt-4 rounded-xl border border-border-subtle bg-surface p-6 text-center text-xs text-secondary">
        <Search className="mx-auto h-5 w-5 animate-pulse text-mint" strokeWidth={1.75} />
        <p className="mt-2">Searching Personal Brain for &ldquo;{search.trim()}&rdquo;…</p>
      </div>
    );
  }

  if (searchHits.length === 0) {
    return (
      <div className="mt-4 rounded-xl border border-border-subtle bg-surface p-6 text-center">
        <Sparkles className="mx-auto h-5 w-5 text-muted" strokeWidth={1.75} />
        <p className="mt-2.5 text-sm font-medium text-primary">
          No matching chunks found
        </p>
        <p className="mt-1 text-xs text-secondary">
          Try broader keywords or click Re-index if you recently added files.
        </p>
      </div>
    );
  }

  return (
    <div className="mt-4 divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-surface">
      {searchHits.map((hit, idx) => {
        const selected = activeEntry?.path === hit.filePath;
        const badge = MODE_BADGE[hit.matchMode];
        return (
          <button
            key={`${hit.filePath}-${hit.heading}-${idx}`}
            type="button"
            onClick={() => setSelectedPath(hit.filePath)}
            className={`flex w-full flex-col gap-1.5 border-l-2 px-4 py-3 text-left transition-colors ${
              selected
                ? "border-l-mint bg-surface-elevated"
                : "border-l-transparent hover:bg-surface-elevated/60"
            }`}
          >
            <div className="flex w-full items-center justify-between gap-3">
              <div className="flex min-w-0 items-center gap-2">
                <FileText
                  className={`h-3.5 w-3.5 shrink-0 ${selected ? "text-mint" : "text-secondary"}`}
                  strokeWidth={1.75}
                />
                <span className="truncate font-mono text-xs font-medium text-primary">
                  {hit.filePath}
                </span>
                {hit.heading && (
                  <span className="truncate text-[11px] text-muted">
                    · {hit.heading}
                  </span>
                )}
              </div>

              <div className="flex shrink-0 items-center gap-1.5">
                <span
                  className={`rounded-full border px-2 py-0.5 text-[10px] font-medium ${badge.cls}`}
                >
                  {badge.label}
                </span>
                <span className="rounded-full border border-border-subtle bg-canvas px-2 py-0.5 font-mono text-[10px] tabular-nums text-secondary">
                  {hit.score.toFixed(2)}
                </span>
                <span className="rounded-full border border-border-subtle bg-canvas px-2 py-0.5 text-[10px] capitalize text-muted">
                  {hit.scope}
                </span>
              </div>
            </div>

            <p className="line-clamp-2 text-xs leading-relaxed text-secondary">
              {hit.snippet}
            </p>
          </button>
        );
      })}
    </div>
  );
}
