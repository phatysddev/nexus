import { Database } from "lucide-react";
import { Button, Section, StatusPill, Switch } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import { formatAgentDisplayName } from "../../chat/chat";
import { isTauriRuntime } from "../api";
import type { AgentsModel } from "../hooks/useAgents";
import { AgentIcon } from "./AgentIcon";
import { chipClass } from "./AgentIdentity";
import { RoutingPlayground } from "./RoutingPlayground";

export function RoutingStudio({ model }: { model: AgentsModel }) {
  return (
    <div className="space-y-6">
      <RoutingPlayground localOnly={model.localOnlyActive} />
      <Section eyebrow="Auto-routing roster" variant="bare">
        {model.agents.length ? (
          <ul className="divide-y divide-border-subtle rounded-xl bg-surface-recessed">
            {model.agents.map((agent) => {
              const name = formatAgentDisplayName(agent.name);
              const included = agent.enabled && agent.autoRouteEnabled;
              return (
                <li key={agent.name} className="flex flex-wrap items-center justify-between gap-3 p-4">
                  <div className="flex min-w-0 flex-1 items-start gap-3">
                    <AgentIcon archetype={agent.archetype} icon={agent.icon} />
                    <div className="min-w-0 space-y-1">
                      <p className="text-sm font-semibold wrap-anywhere text-primary">{name}</p>
                      {agent.routingTags.length ? (
                        <ul aria-label="Routing tags" className="flex flex-wrap gap-1">
                          {agent.routingTags.map((tag) => (
                            <li className={`${chipClass} wrap-anywhere`} key={tag}>{redactSecrets(tag)}</li>
                          ))}
                        </ul>
                      ) : <p className="text-xs text-muted">No routing tags</p>}
                    </div>
                  </div>
                  <div className="ml-auto flex items-center gap-2">
                    <StatusPill tone={included ? "mint" : "neutral"} dot
                      label={included ? "Included" : agent.enabled ? "Excluded" : "Agent disabled"} />
                    <Switch checked={agent.autoRouteEnabled} label={`Auto-Routing for ${name}`} hideLabel
                      disabled={!isTauriRuntime() || model.toggling || model.deleting}
                      onChange={(next) => void model.handleToggleAutoRouting(agent, next)} />
                    <Button variant="compact" aria-label={`Edit tags for ${name}`} disabled={model.toggling}
                      onClick={() => model.openEditStudio(agent)}>
                      Edit tags
                    </Button>
                  </div>
                </li>
              );
            })}
          </ul>
        ) : <p className="px-0.5 text-[13px] text-secondary">Create an agent to add it to the routing roster.</p>}
      </Section>
      <footer className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t border-border-subtle pt-4 text-xs">
        <span className="flex items-center gap-2 text-secondary">
          <Database className="size-4 text-muted" strokeWidth={1.75} /> Local vector &amp; FTS5 index
        </span>
        <div className="flex flex-wrap items-center gap-3">
          <button type="button" onClick={() => model.onOpenSettings("models")}
            className="rounded-sm text-secondary underline-offset-2 hover:text-primary hover:underline">
            Models &amp; Providers
          </button>
          <Button variant="compact" disabled={!isTauriRuntime() || model.reindexing || model.reloading}
            onClick={() => void model.reindex()}>
            {model.reindexing ? "Reindexing…" : "Reindex"}
          </Button>
        </div>
      </footer>
    </div>
  );
}
