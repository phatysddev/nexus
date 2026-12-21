import { Search, X } from "lucide-react";
import { useEffect, useRef, type KeyboardEvent } from "react";
import { Keycap } from "../../../components/ui";
import { agentTypeOptions, TABS, type AgentsTab } from "../agents";
import type { AgentsModel } from "../hooks/useAgents";

export function agentsTabId(tab: AgentsTab) {
  return `agents-tab-${TABS.indexOf(tab)}`;
}

export function AgentsContentHeader({ model }: { model: AgentsModel }) {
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
    model.setTab(TABS[next]);
    document.getElementById(agentsTabId(TABS[next]))?.focus();
  }

  const filter = agentTypeOptions.find(({ value }) => value === model.typeFilter);

  return (
    <>
      <div className="flex items-center justify-between gap-4 border-b border-border-subtle pb-3">
        <div role="tablist" aria-label="Agents workspace" className="flex min-h-8 shrink-0 items-stretch gap-3 sm:gap-6">
          {TABS.map((tab, index) => (
            <button key={tab} type="button" role="tab" id={agentsTabId(tab)}
              aria-controls="agents-tab-panel" aria-selected={model.tab === tab} tabIndex={model.tab === tab ? 0 : -1}
              onKeyDown={(event) => navigateTabs(event, index)} onClick={() => model.setTab(tab)}
              className={`relative rounded-sm text-[13px] font-medium whitespace-nowrap transition-colors ${model.tab === tab
                ? "text-primary after:absolute after:inset-x-0 after:-bottom-[calc(0.75rem+1px)] after:h-0.5 after:bg-mint"
                : "text-muted hover:text-primary"}`}>
              {tab}
            </button>
          ))}
        </div>
        {model.tab === "My Agents" && <AgentsSearch search={model.search} setSearch={model.setSearch} />}
      </div>
      {model.tab === "My Agents" && filter && filter.value !== "all" && (
        <button type="button" aria-label="Clear agent type filter" onClick={() => model.setTypeFilter("all")}
          className="mt-4 inline-flex items-center gap-1.5 rounded-full border border-border-subtle bg-surface-recessed px-2 py-0.5 text-[11px] text-secondary hover:text-primary">
          Filtered: {filter.label}
          <X className="size-3 shrink-0" strokeWidth={1.75} />
        </button>
      )}
    </>
  );
}

function AgentsSearch({ search, setSearch }: Pick<AgentsModel, "search" | "setSearch">) {
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    function focusSearch(event: globalThis.KeyboardEvent) {
      if (event.key !== "/" || event.ctrlKey || event.metaKey || event.altKey || event.defaultPrevented || event.isComposing) return;
      if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable], details[open], dialog, [role='dialog']")) return;
      event.preventDefault();
      input.current?.focus();
    }
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, []);

  function clearSearch() {
    setSearch("");
    input.current?.focus();
  }

  return (
    <div className="flex h-8 w-[220px] min-w-0 items-center gap-1.5 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 transition-[width] duration-150 focus-within:w-[260px] focus-within:border-mint/50"
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        clearSearch();
      }}>
      <Search className="size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
      <input ref={input} aria-label="Search agents" aria-keyshortcuts="/" placeholder="Search agents…"
        className="min-w-0 flex-1 bg-transparent text-xs text-primary outline-none placeholder:text-muted"
        value={search} onChange={(event) => setSearch(event.target.value)} />
      {search ? (
        <button type="button" aria-label="Clear search" className="grid size-5 shrink-0 place-items-center rounded-md text-muted hover:text-primary"
          onClick={clearSearch}>
          <X className="size-3.5" strokeWidth={1.75} />
        </button>
      ) : <Keycap className="shrink-0">/</Keycap>}
    </div>
  );
}
