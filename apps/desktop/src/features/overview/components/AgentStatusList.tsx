import { ChevronRight, Plus } from "lucide-react";
import { redactSecrets } from "../../../lib/redact";
import { AgentIcon } from "../../agents/components/AgentIcon";
import { type OverviewModel } from "../hooks/useOverview";

export function AgentStatusList({ model }: { model: OverviewModel }) {
  const { agents, onOpenAgents, onChatWithAgent } = model;

  return (
    <section aria-label="Agents" className="space-y-2.5">
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-[13px] font-medium text-primary">Agents</h2>
        <button
          type="button"
          onClick={onOpenAgents}
          className="inline-flex items-center gap-0.5 text-[12px] text-muted transition-colors hover:text-primary"
        >
          Manage
          <ChevronRight className="size-3" strokeWidth={1.75} />
        </button>
      </div>

      {agents.length === 0 ? (
        <div className="space-y-2.5 border-t border-border-subtle py-4 text-[13px] text-muted">
          <p>No agents configured yet.</p>
          <button
            type="button"
            onClick={onOpenAgents}
            className="inline-flex items-center gap-1 text-xs font-medium text-secondary transition-colors hover:text-primary"
          >
            <Plus className="size-3.5" strokeWidth={1.75} />
            Create agent
          </button>
        </div>
      ) : (
        <div className="divide-y divide-[var(--border-subtle)] border-t border-border-subtle">
          {agents.map((ag) => (
            <button
              key={ag.name}
              type="button"
              onClick={() => onChatWithAgent(ag.name)}
              className="flex w-full items-center gap-2.5 py-2.5 text-left transition-colors hover:bg-surface-elevated/40"
            >
              <AgentIcon archetype={ag.archetype} icon={ag.icon} compact />
              <div className="min-w-0 flex-1">
                <div className="truncate text-[13px] font-medium text-primary">
                  {redactSecrets(ag.displayName || ag.name)}
                </div>
                <div className="truncate font-mono text-[11px] text-muted">
                  @{ag.name}
                </div>
              </div>
              <span className="inline-flex shrink-0 items-center gap-1.5 text-[11px] text-muted">
                <span
                  aria-hidden
                  className={`size-1.5 rounded-full ${ag.enabled ? "bg-mint" : "bg-muted"}`}
                />
                {ag.enabled ? "Idle" : "Paused"}
              </span>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
