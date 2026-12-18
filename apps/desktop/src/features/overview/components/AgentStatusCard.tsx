import { Bot } from "lucide-react";
import { Card, StatusPill } from "../../../components/ui";
import { type OverviewModel } from "../hooks/useOverview";

export function AgentStatusCard({ model }: { model: OverviewModel }) {
  const { agents, onOpenAgents } = model;
  return (
    <Card as="section" variant="compact">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Bot className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <h2 className="text-sm font-medium text-primary">
            Agent status
          </h2>
        </div>
        <button
          type="button"
          onClick={onOpenAgents}
          className="text-[11px] font-medium text-mint hover:underline"
        >
          Manage
        </button>
      </div>

      {agents.length === 0 ? (
        <p className="text-[13px] text-secondary">
          No agents registered yet.
        </p>
      ) : (
        <div className="space-y-2">
          {agents.map((ag) => (
            <div
              key={ag.name}
              className="flex items-center justify-between gap-2 rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs"
            >
              <div className="min-w-0">
                <div className="truncate font-mono font-medium text-primary">
                  @{ag.name}
                </div>
                <div className="text-[11px] capitalize text-muted">
                  {ag.archetype}
                </div>
              </div>
              <StatusPill
                tone={ag.enabled ? "mint" : "neutral"}
                dot
                label={ag.enabled ? "Ready" : "Paused"}
              />
            </div>
          ))}
        </div>
      )}
    </Card>
  );
}
