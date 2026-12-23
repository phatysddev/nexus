import { Database, Menu, Plus, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Select, StatusPill } from "../../../components/ui";
import { agentTypeOptions, type AgentTypeFilter } from "../agents";
import { isTauriRuntime } from "../api";
import type { AgentsModel } from "../hooks/useAgents";

const action = "flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50";

export function AgentsOptions({ model }: { model: AgentsModel }) {
  const [open, setOpen] = useState(false);
  const container = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      if (!(event.target instanceof Element) || event.target.closest("[data-nexus-portal]")) return;
      if (!container.current?.contains(event.target)) setOpen(false);
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      setOpen(false);
      trigger.current?.focus();
    }
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  function run(callback: () => void) {
    setOpen(false);
    trigger.current?.focus();
    callback();
  }

  return (
    <div ref={container} className="relative shrink-0">
      <button ref={trigger} type="button" aria-label={model.typeFilter === "all" ? "Agents options" : "Agents options, type filter active"}
        aria-haspopup="dialog" aria-controls="agents-options" aria-expanded={open} onClick={() => setOpen(!open)}
        className={`relative flex h-8 w-8 items-center justify-center rounded-lg transition-colors ${open
          ? "bg-surface-elevated text-primary" : "text-secondary hover:bg-surface-elevated hover:text-primary"}`}>
        <Menu className="size-4" strokeWidth={1.75} />
        {model.typeFilter !== "all" && <span aria-hidden="true" className="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-mint" />}
      </button>
      {open && (
        <div id="agents-options" role="dialog" aria-label="Agents options"
          className="popover-surface absolute top-full right-0 z-10 mt-2 max-h-[calc(100vh-64px)] w-[296px] max-w-[calc(100vw-32px)] overflow-y-auto rounded-2xl border border-border-subtle">
          <div className="space-y-1.5 border-b border-border-subtle p-3.5">
            <label htmlFor="agents-type-filter" className="block text-[11px] font-medium text-secondary">Type filter</label>
            <Select id="agents-type-filter" ariaLabel="Filter by archetype" size="sm" value={model.typeFilter}
              options={[...agentTypeOptions]} onChange={(value) => {
                model.setTypeFilter(value as AgentTypeFilter);
                model.setTab("My Agents");
              }} />
          </div>
          <div className="space-y-0.5 p-2.5">
            <button type="button" className={action} onClick={() => run(model.openCreateStudio)}>
              <Plus className="size-4 text-mint" strokeWidth={1.75} /> New agent
            </button>
            <button type="button" className={action} disabled={!isTauriRuntime() || model.reloading || model.reindexing}
              onClick={() => run(() => void model.reload())}>
              <RefreshCw className="size-4 text-secondary" strokeWidth={1.75} /> {model.reloading ? "Reloading…" : "Reload agents from disk"}
            </button>
            <button type="button" className={action} disabled={!isTauriRuntime() || model.reindexing || model.reloading}
              onClick={() => run(() => void model.reindex())}>
              <Database className="size-4 text-secondary" strokeWidth={1.75} /> {model.reindexing ? "Reindexing…" : "Reindex routing vectors"}
            </button>
          </div>
          <div className="space-y-2 border-t border-border-subtle bg-surface-recessed px-3.5 py-3">
            <div className="flex items-center justify-between gap-2 text-[11px]">
              <span className="flex items-center gap-2 font-medium text-primary">
                <span aria-hidden="true" className={`size-2 shrink-0 rounded-full ${model.runtimeOnline ? "bg-mint" : "bg-danger"}`} />
                Local Runtime · {model.runtimeOnline ? "Running" : "Offline"}
              </span>
              <StatusPill tone={model.localOnlyActive ? "mint" : "neutral"} label={model.localOnlyActive ? "Local-only" : "Cloud + Local"} />
            </div>
            <button type="button" onClick={() => run(() => model.onOpenSettings("runtime"))}
              className="rounded-sm text-[11px] font-medium text-secondary underline-offset-2 hover:text-primary hover:underline">
              Runtime settings
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
