import { Plus, RefreshCw, Search, Sparkles, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { Button, Keycap, SegmentedControl, Select, StatusPill } from "../../../components/ui";
import type { AgentArchetype } from "../../../types";
import { isTauriRuntime } from "../api";
import { TABS } from "../agents";
import { useAgentHistory } from "../hooks/useAgentHistory";
import type { AgentsModel } from "../hooks/useAgents";
import { AgentDisclosure } from "./AgentDisclosure";
import { AgentInspector } from "./AgentInspector";
import { AgentHistoryPane } from "./AgentHistoryPane";
import { MyAgents } from "./MyAgents";
import { RoutingTestForm } from "./RoutingTestForm";
import "../workspace.css";

const types = [
  { value: "all", label: "All types" },
  { value: "native", label: "Native" },
  { value: "external", label: "External" },
  { value: "generative", label: "Generative" },
];

export function AgentsWorkspace({ model }: { model: AgentsModel }) {
  const { tab, setTab, typeFilter, setTypeFilter, search, setSearch, reloading } = model;
  const searchInput = useRef<HTMLInputElement>(null);
  const history = useAgentHistory(tab, model.refreshVersion);
  const counts = {
    "My Agents": model.agentCount,
    Runs: history.runs?.length ?? 0,
    Activity: history.activity?.length ?? 0,
  };

  useEffect(() => {
    if (tab !== "My Agents") return;
    function focusSearch(event: KeyboardEvent) {
      if (event.key !== "/" || event.ctrlKey || event.metaKey || event.altKey || event.defaultPrevented || event.isComposing) return;
      if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable], details[open], dialog[open]")) return;
      event.preventDefault();
      searchInput.current?.focus();
    }
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, [tab]);

  return (
    <div className="agents-workspace flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="relative z-30 shrink-0 border-b border-border-subtle bg-canvas px-4 pb-3 pt-4">
        <header className="flex min-w-0 items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="flex items-center gap-2.5">
              <h1 className="text-2xl font-semibold tracking-tight text-primary">Agents</h1>
              <StatusPill label={`${model.activeCount} active`} className="shrink-0" />
            </div>
            <p className="mt-0.5 truncate text-[13px] text-secondary" title="Orchestrate Native, External, and Generative agents.">
              Orchestrate Native, External, and Generative agents.
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <Button variant="secondary" aria-label="Reload from disk" title="Reload from disk"
              aria-busy={reloading} disabled={reloading || !isTauriRuntime()} onClick={() => void model.reload()}>
              <RefreshCw className={`size-3.5 ${reloading ? "animate-spin" : ""}`} strokeWidth={1.75} />
            </Button>
            <AgentDisclosure label="Test routing" className="agents-routing-preview max-h-[55vh] overflow-y-auto p-3"
              trigger={<><Sparkles className="size-3.5" strokeWidth={1.75} /><span className="agents-routing-label">Test routing</span></>}>
              {() => <RoutingTestForm />}
            </AgentDisclosure>
            <Button variant="primary" onClick={model.openCreateWizard}>
              <Plus className="size-4" strokeWidth={1.75} /> Create agent
            </Button>
          </div>
        </header>

        <div className="agents-toolbar mt-4 flex items-center gap-3">
          <SegmentedControl value={tab} onChange={setTab} ariaLabel="Agent workspace view"
            className="shrink-0 [&_button]:whitespace-nowrap [&_button>span:first-child:not(:last-child)]:order-1"
            options={TABS.map((value) => ({
              value,
              label: value,
              icon: counts[value] > 0 ? <span className="rounded-full bg-surface px-1.5 py-0.5 font-mono text-[10px] tabular-nums">{counts[value]}</span> : undefined,
            }))} />
          {tab === "My Agents" && (
            <div className="agents-filters ml-auto flex min-w-0 flex-1 items-center justify-end gap-2">
              <div className="w-28 shrink-0">
                <Select ariaLabel="Filter by archetype" size="sm" value={typeFilter} options={types}
                  onChange={(value) => setTypeFilter(value as "all" | AgentArchetype)} />
              </div>
              <div className="flex min-h-8 min-w-0 max-w-72 flex-1 items-center gap-2 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 focus-within:border-mint/50">
                <Search className="size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
                <input ref={searchInput} type="text" aria-label="Search agents" aria-keyshortcuts="/"
                  placeholder="Search name, @id, or tag..." value={search} onChange={(event) => setSearch(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Escape" && search) {
                      event.stopPropagation();
                      setSearch("");
                    }
                  }}
                  className="min-w-0 flex-1 bg-transparent py-1 text-xs text-primary outline-none placeholder:text-muted" />
                {search ? (
                  <button type="button" aria-label="Clear search" title="Clear search"
                    className="grid size-5 shrink-0 place-items-center rounded-md text-muted hover:bg-surface-elevated hover:text-primary"
                    onClick={() => { setSearch(""); searchInput.current?.focus(); }}>
                    <X className="size-3.5" strokeWidth={1.75} />
                  </button>
                ) : <Keycap className="shrink-0">/</Keycap>}
              </div>
            </div>
          )}
        </div>
        {model.error && <p role="alert" className="mt-3 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs wrap-anywhere text-danger">
          {model.error}
        </p>}
      </div>
      {tab === "My Agents" ? (
        <MyAgents model={model} />
      ) : (
        <div className="agents-split grid min-h-0 flex-1">
          <div className="agents-list-pane min-w-0 p-4">
            <AgentHistoryPane tab={tab} history={history} />
          </div>
          <AgentInspector model={model} />
        </div>
      )}
    </div>
  );
}
