import { BookOpen, Plus } from "lucide-react";
import { type KnowledgeModel } from "../hooks/useKnowledge";
import {
  displayMemoryTitle,
  formatShortRelativeTime,
  SCOPE_LABEL,
  stripMarkdownExcerpt,
} from "../knowledge";

function modeLabel(mode: string): string {
  if (mode === "hybrid") return "Hybrid";
  if (mode === "vector") return "Semantic";
  return "Keyword";
}

export function MemoryList({ model }: { model: KnowledgeModel }) {
  const {
    tab,
    search,
    filtered,
    searchHits,
    searching,
    inTauri,
    selectedPath,
    error,
    openMemory,
    openCreateDrawer,
    brainDirDisplay,
  } = model;

  const isSearching = search.trim().length > 0;
  const scopeName = tab === "all" ? null : SCOPE_LABEL[tab];

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-[960px] px-6 pb-12 sm:px-8">
        {error && (
          <div
            role="alert"
            className="mb-4 rounded-xl border border-danger/30 bg-danger-bg px-4 py-2.5 text-xs text-danger"
          >
            {error}
          </div>
        )}

        {isSearching && inTauri ? (
          searching && searchHits.length === 0 ? (
            <div className="border-t border-border-subtle py-12 text-center text-[13px] text-muted">
              Searching Personal Brain…
            </div>
          ) : searchHits.length === 0 ? (
            <EmptyMemories
              title="No matching memories"
              subtitle={`No semantic or keyword matches for “${search.trim()}”.`}
              onAdd={openCreateDrawer}
            />
          ) : (
            <div className="divide-y divide-[var(--border-subtle)] border-y border-border-subtle">
              {searchHits.map((hit, idx) => {
                const selected = selectedPath === hit.filePath;
                const title = displayMemoryTitle({ title: "", path: hit.filePath });
                return (
                  <button
                    key={`${hit.filePath}-${idx}`}
                    type="button"
                    onClick={() => openMemory(hit.filePath)}
                    className={`relative block w-full px-3 py-3 text-left transition-colors ${
                      selected
                        ? "bg-surface before:absolute before:inset-y-2 before:left-0 before:w-0.5 before:rounded-r before:bg-mint"
                        : "hover:bg-surface"
                    }`}
                  >
                    <div className="flex items-baseline justify-between gap-4">
                      <div className="flex min-w-0 items-baseline gap-2">
                        <span className="truncate text-[13.5px] font-medium text-primary">
                          {title}
                        </span>
                        {hit.heading && (
                          <span className="truncate font-mono text-[11px] text-muted">
                            {hit.heading}
                          </span>
                        )}
                      </div>
                      <div className="flex shrink-0 items-center gap-2.5 font-mono text-[11px] tabular-nums text-muted">
                        <span>{SCOPE_LABEL[hit.scope]}</span>
                        <span className={hit.matchMode === "hybrid" ? "text-mint" : "text-secondary"}>
                          {modeLabel(hit.matchMode)} · {hit.score.toFixed(2)}
                        </span>
                      </div>
                    </div>
                    <p className="mt-1 line-clamp-2 text-[12.5px] leading-relaxed text-secondary">
                      {hit.snippet}
                    </p>
                  </button>
                );
              })}
            </div>
          )
        ) : filtered.length === 0 ? (
          <EmptyMemories
            title={
              isSearching
                ? "No matching memories"
                : scopeName
                  ? `No memories in ${scopeName}`
                  : "No memories yet"
            }
            subtitle={
              isSearching
                ? `Try another search term or add a new note in ${brainDirDisplay}`
                : `Store Markdown notes in ${brainDirDisplay} to give agents persistent, local-first context.`
            }
            onAdd={openCreateDrawer}
          />
        ) : (
          <div className="divide-y divide-[var(--border-subtle)] border-y border-border-subtle">
            {filtered.map((entry) => {
              const selected = selectedPath === entry.path;
              return (
                <button
                  key={entry.path}
                  type="button"
                  onClick={() => openMemory(entry.path)}
                  className={`relative block w-full px-3 py-3 text-left transition-colors ${
                    selected
                      ? "bg-surface before:absolute before:inset-y-2 before:left-0 before:w-0.5 before:rounded-r before:bg-mint"
                      : "hover:bg-surface"
                  }`}
                >
                  <div className="flex items-baseline justify-between gap-4">
                    <div className="flex min-w-0 items-baseline gap-2.5">
                      <span className="truncate text-[13.5px] font-medium text-primary">
                        {displayMemoryTitle(entry)}
                      </span>
                      <span className="hidden truncate font-mono text-[11px] text-muted sm:inline">
                        {entry.path}
                      </span>
                    </div>
                    <div className="flex shrink-0 items-center gap-3 text-[11px] text-muted">
                      <span>{SCOPE_LABEL[entry.scope]}</span>
                      <time
                        className="font-mono tabular-nums"
                        title={new Date(entry.updatedAtUnix * 1000).toLocaleString()}
                      >
                        {formatShortRelativeTime(entry.updatedAtUnix)}
                      </time>
                    </div>
                  </div>
                  <p className="mt-1 line-clamp-1 text-[12.5px] text-secondary">
                    {stripMarkdownExcerpt(entry.content)}
                  </p>
                </button>
              );
            })}
          </div>
        )}

        <p className="mt-6 text-center text-[11.5px] text-muted">
          Temporary chats do not create long-term memories.
        </p>
      </div>
    </div>
  );
}

function EmptyMemories({
  title,
  subtitle,
  onAdd,
}: {
  title: string;
  subtitle: string;
  onAdd: () => void;
}) {
  return (
    <div className="mx-auto flex max-w-md flex-col items-center justify-center px-4 py-20 text-center">
      <div className="mb-4 flex h-11 w-11 items-center justify-center rounded-xl border border-border-subtle bg-surface text-muted highlight-top">
        <BookOpen className="size-5" strokeWidth={1.75} />
      </div>
      <h2 className="text-base font-semibold tracking-tight text-primary">{title}</h2>
      <p className="mt-1.5 text-[13px] leading-relaxed text-secondary">{subtitle}</p>
      <button
        type="button"
        onClick={onAdd}
        className="mt-5 inline-flex h-8 items-center gap-1.5 rounded-lg bg-mint px-3.5 text-[13px] font-medium text-mint-text transition-opacity hover:opacity-90"
      >
        <Plus className="size-3.5" strokeWidth={2} />
        <span>Add memory</span>
      </button>
    </div>
  );
}
