import { X } from "lucide-react";
import { SearchInput, UnderlineTabs } from "../../../components/ui";
import { agentTypeOptions, TABS, type AgentsTab } from "../agents";
import type { AgentsModel } from "../hooks/useAgents";
import { AgentsOptions } from "./AgentsOptions";

export function agentsTabId(tab: AgentsTab) {
  return `agents-tab-${TABS.indexOf(tab)}`;
}

export function AgentsContentHeader({ model }: { model: AgentsModel }) {
  const filter = agentTypeOptions.find(({ value }) => value === model.typeFilter);

  return (
    <>
      <div className="flex items-center justify-between gap-4 border-b border-border-subtle pb-3">
        <UnderlineTabs label="Agents workspace" tabs={TABS.map((tab) => ({ id: tab, label: tab }))}
          value={model.tab} onChange={model.setTab} tabId={agentsTabId} panelId="agents-tab-panel"
          className="gap-3 sm:gap-6" underlineClassName="after:-bottom-[calc(0.75rem+1px)]" />
        <div className="flex min-w-0 items-center gap-2">
          {model.tab === "My Agents" && (
            <SearchInput label="Search agents" value={model.search} onChange={model.setSearch}
              widthClassName="w-[220px] focus-within:w-[260px]" />
          )}
          <AgentsOptions model={model} />
        </div>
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
