import { LoaderCircle, Plus, RefreshCw, Search, X } from "lucide-react";
import type { KeyboardEvent } from "react";
import { Keycap } from "../../../components/ui";
import { type KnowledgeModel } from "../hooks/useKnowledge";
import { formatIndexMode, TABS, type MemoryTab } from "../knowledge";

function tabId(tab: MemoryTab) {
  return `knowledge-tab-${tab}`;
}

export function KnowledgeSubHeader({ model }: { model: KnowledgeModel }) {
  const {
    tab,
    setTab,
    scopeCounts,
    search,
    setSearch,
    searchInputRef,
    searching,
    openCreateDrawer,
    indexStatus,
    reindexing,
    handleReindex,
    onOpenSearchSettings,
  } = model;

  const mode = formatIndexMode(indexStatus);

  function navigateTabs(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    const last = TABS.length - 1;
    const next = {
      ArrowRight: (index + 1) % TABS.length,
      ArrowLeft: (index + last) % TABS.length,
      Home: 0,
      End: last,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    setTab(TABS[next].id);
    document.getElementById(tabId(TABS[next].id))?.focus();
  }

  return (
    <div className="shrink-0 bg-canvas">
      <div className="mx-auto w-full max-w-[960px] px-6 sm:px-8">
        {/* Single Sub-Header Bar */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle py-2.5">
          <div
            role="tablist"
            aria-label="Memory scope"
            className="flex min-h-8 shrink-0 items-stretch gap-4 sm:gap-6"
          >
            {TABS.map((item, index) => {
              const active = tab === item.id;
              return (
                <button
                  key={item.id}
                  id={tabId(item.id)}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  tabIndex={active ? 0 : -1}
                  onKeyDown={(e) => navigateTabs(e, index)}
                  onClick={() => setTab(item.id)}
                  className={`relative inline-flex items-center gap-1.5 whitespace-nowrap rounded-sm text-[13px] font-medium transition-colors ${
                    active
                      ? "text-primary after:absolute after:inset-x-0 after:-bottom-[calc(0.625rem+1px)] after:h-0.5 after:bg-mint"
                      : "text-muted hover:text-primary"
                  }`}
                >
                  <span>{item.label}</span>
                  <span className="font-mono text-[11px] tabular-nums text-muted">
                    {scopeCounts[item.id]}
                  </span>
                </button>
              );
            })}
          </div>

          <div className="flex min-w-0 items-center gap-2">
            <div
              className="flex h-8 w-[200px] min-w-0 items-center gap-1.5 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 transition-[width] duration-150 focus-within:w-[248px] focus-within:border-mint/50"
              onKeyDown={(e) => {
                if (e.key !== "Escape") return;
                e.preventDefault();
                e.stopPropagation();
                setSearch("");
                searchInputRef.current?.blur();
              }}
            >
              {searching ? (
                <LoaderCircle
                  className="size-3.5 shrink-0 animate-spin text-mint motion-reduce:animate-none"
                  strokeWidth={1.75}
                />
              ) : (
                <Search className="size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
              )}
              <input
                ref={searchInputRef}
                aria-label="Search memories"
                aria-keyshortcuts="/"
                placeholder="Search memories…"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                className="min-w-0 flex-1 bg-transparent text-xs text-primary outline-none placeholder:text-muted"
              />
              {search ? (
                <button
                  type="button"
                  aria-label="Clear search"
                  onClick={() => {
                    setSearch("");
                    searchInputRef.current?.focus();
                  }}
                  className="grid size-5 shrink-0 place-items-center rounded-md text-muted hover:text-primary"
                >
                  <X className="size-3.5" strokeWidth={1.75} />
                </button>
              ) : (
                <Keycap className="shrink-0">/</Keycap>
              )}
            </div>

            <button
              type="button"
              title="Add memory (N)"
              onClick={openCreateDrawer}
              className="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-mint px-3 text-[13px] font-medium text-mint-text transition-opacity hover:opacity-90"
            >
              <Plus className="size-3.5" strokeWidth={2} />
              <span className="whitespace-nowrap">Add memory</span>
            </button>
          </div>
        </div>

        {/* Whisper-quiet 1-line index status */}
        <div className="flex flex-wrap items-center justify-between gap-2 py-2.5 text-[12px] text-muted">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className="inline-flex items-center gap-1.5">
              <span
                aria-hidden
                className={`size-1.5 rounded-full ${
                  mode.tone === "mint"
                    ? "bg-mint"
                    : mode.tone === "amber"
                      ? "bg-amber"
                      : "bg-muted"
                }`}
              />
              <span className={mode.tone === "amber" ? "text-amber" : "text-secondary"}>
                {mode.shortLabel}
              </span>
            </span>
            <span>·</span>
            <span className="font-mono tabular-nums">
              {indexStatus?.indexedFiles ?? 0} files · {indexStatus?.indexedChunks ?? 0} chunks
            </span>
            <span>·</span>
            <span>
              {indexStatus?.watcherRunning ? "Watcher active" : "Watcher idle"}
            </span>
          </div>

          <div className="flex items-center gap-3">
            <button
              type="button"
              disabled={reindexing}
              onClick={() => void handleReindex()}
              className="inline-flex items-center gap-1 transition-colors hover:text-primary disabled:opacity-50"
            >
              <RefreshCw
                className={`size-3 ${reindexing ? "animate-spin text-mint motion-reduce:animate-none" : ""}`}
                strokeWidth={1.75}
              />
              <span>{reindexing ? "Re-indexing…" : "Re-index"}</span>
            </button>
            {onOpenSearchSettings && (
              <button
                type="button"
                onClick={onOpenSearchSettings}
                className="transition-colors hover:text-primary"
              >
                Search settings
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
