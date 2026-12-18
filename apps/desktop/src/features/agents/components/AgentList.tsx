import { Bot, ImageIcon, Plus, RefreshCw, Search, Terminal } from "lucide-react";
import { Button, StatusPill, Tabs } from "../../../components/ui";
import { type AgentArchetype } from "../../../types";
import { TABS } from "../agents";
import { type AgentsModel } from "../hooks/useAgents";

export function AgentList({ model }: { model: AgentsModel }) {
  const {
    onRefreshAgents, setTab, tab, search,
    setSearch, typeFilter, setTypeFilter, setSelectedName,
    error, activeSelection, filteredAgents, openCreateWizard,
  } = model;
  return (
    <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-6 py-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-primary">
            Agents
          </h1>
          <p className="mt-1 text-[13px] text-secondary">
            File-based agent registry in{" "}
            <code className="font-mono text-primary">
              ~/.config/nexus/agents/*.md
            </code>
          </p>
        </div>

        <div className="flex items-center gap-2">
          <Button
            onClick={() => void onRefreshAgents()}
            variant="secondary"
         >
            <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
            Reload
          </Button>
          <Button
            onClick={openCreateWizard}
            variant="primary"
         >
            <Plus className="h-4 w-4" strokeWidth={1.75} />
            <span>Create agent</span>
          </Button>
        </div>
      </div>

      {error && (
        <div className="mt-4 rounded-lg border border-danger/30 bg-danger-bg px-3.5 py-2 text-xs text-danger">
          {error}
        </div>
      )}

      {/* Tabs & Filters */}
      <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle pb-3">
        <Tabs items={TABS} value={tab} onChange={setTab}>{(item) => item}</Tabs>

        <div className="flex items-center gap-2">
          <select
            aria-label="Filter by archetype"
            value={typeFilter}
            onChange={(e) =>
              setTypeFilter(e.target.value as "all" | AgentArchetype)
            }
            className="rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 text-xs text-secondary outline-none focus:border-border-strong"
          >
            <option value="all">All types</option>
            <option value="generative">Generative</option>
            <option value="native">Native</option>
            <option value="external">External</option>
          </select>

          <div className="flex items-center gap-2 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 focus-within:border-border-strong">
            <Search className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Search agents..."
              className="w-40 bg-transparent text-[13px] text-primary placeholder:text-muted focus:outline-none"
            />
          </div>
        </div>
      </div>

      {/* Content */}
      {tab !== "My Agents" ? (
        <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
          <p className="text-sm font-medium text-primary">{tab}</p>
          <p className="mt-1 text-[13px] text-secondary">
            Execution run history and live timeline telemetry expand in
            Milestones 2–3.
          </p>
        </div>
      ) : filteredAgents.length === 0 ? (
        <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
          <Bot className="mx-auto h-6 w-6 text-muted" strokeWidth={1.75} />
          <p className="mt-3 text-sm font-medium text-primary">
            No matching agents
          </p>
          <p className="mt-1 text-[13px] text-secondary">
            Create a Generative Agent with the 4-step wizard or reload your
            agents directory.
          </p>
        </div>
      ) : (
        <div className="mt-4 divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-surface">
          {filteredAgents.map((agent) => {
            const selected = activeSelection?.name === agent.name;
            const Icon =
              agent.archetype === "generative"
                ? ImageIcon
                : agent.archetype === "external"
                  ? Terminal
                  : Bot;

            return (
              <button
                key={agent.name}
                type="button"
                onClick={() => setSelectedName(agent.name)}
                className={`flex w-full items-center justify-between gap-4 border-l-2 px-4 py-3.5 text-left transition-colors ${
                  selected
                    ? "border-l-mint bg-surface-elevated"
                    : "border-l-transparent hover:bg-surface-elevated/60"
                }`}
              >
                <div className="flex min-w-0 items-center gap-3">
                  <div
                    className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border ${
                      selected
                        ? "border-mint/40 bg-mint-bg text-mint"
                        : "border-border-subtle bg-canvas text-secondary"
                    }`}
                  >
                    <Icon className="h-4 w-4" strokeWidth={1.75} />
                  </div>
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="truncate font-mono text-[13px] font-medium text-primary">
                        @{agent.name}
                      </span>
                      <span className="rounded-full border border-border-subtle bg-canvas px-2 py-0.5 text-[11px] capitalize text-secondary">
                        {agent.archetype}
                      </span>
                    </div>
                    <p className="mt-0.5 truncate text-xs text-secondary">
                      {agent.description || "No description"}
                    </p>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-2">
                  {agent.imageModel && (
                    <span className="hidden font-mono text-[11px] text-muted sm:inline">
                      {agent.imageModel}
                    </span>
                  )}
                  <StatusPill
                    tone={agent.enabled ? "mint" : "neutral"}
                    dot
                    label={agent.enabled ? "Enabled" : "Disabled"}
                  />
                </div>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
