import { MessageSquare, Sparkles } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import type { AgentSummary } from "../../../types";
import { formatAgentDisplayName } from "../../chat/chat";
import { AgentIcon, agentModelOrRuntime, archetypeLabels, chipClass } from "./AgentIdentity";

export function AgentCard({ agent, selected, onSelect, onChat }: {
  agent: AgentSummary;
  selected: boolean;
  onSelect: () => void;
  onChat: () => void;
}) {
  const title = formatAgentDisplayName(agent.name);
  const description = redactSecrets(agent.description);
  const model = agentModelOrRuntime(agent);
  const tags = [...new Set([...agent.capabilities, ...agent.routingTags])];

  return (
    <li onClick={onSelect} className={`group relative grid cursor-pointer grid-cols-[minmax(0,1fr)] gap-3 rounded-xl border p-4 highlight-top transition-colors duration-150 hover:bg-surface-elevated focus-within:bg-surface-elevated ${selected ? "border-mint/30 bg-surface-elevated" : "border-border-subtle bg-surface"}`}>
      {selected && <span aria-hidden="true" className="absolute inset-y-3 left-0 w-[2px] rounded-r-full bg-mint" />}
      <div className="flex items-start gap-3">
        <AgentIcon archetype={agent.archetype} />
        <div className="flex min-h-[36px] min-w-0 flex-1 flex-wrap content-center items-baseline gap-x-2.5 gap-y-0.5">
          <h2 className="min-w-0 text-sm font-semibold wrap-anywhere text-primary">
            <button type="button" aria-controls="agents-inspector" aria-pressed={selected}
              aria-label={`Inspect ${title} (@${agent.name})`} className="cursor-pointer rounded-sm text-left">
              {title}
            </button>
          </h2>
          <span title={`@${agent.name}`} className="min-w-0 truncate font-mono text-xs text-muted">@{agent.name}</span>
        </div>
        <StatusPill label={agent.enabled ? "Enabled" : "Disabled"} tone={agent.enabled ? "mint" : "neutral"}
          dot className="mt-1 w-[82px] shrink-0 justify-center" />
      </div>
      <p title={description || undefined} className="truncate text-[13px] text-secondary">
        {description || "No description"}
      </p>
      <div className="flex items-end justify-between gap-x-3">
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
          <span className={chipClass}>{archetypeLabels[agent.archetype]}</span>
          {model && <span className={`${chipClass} max-w-full font-mono`} title={model.title}>
            <span className="truncate">{model.label}</span>
          </span>}
          {tags.slice(0, 3).map((tag) => (
            <span key={tag} className={chipClass} title={redactSecrets(tag)}><span className="truncate">{redactSecrets(tag)}</span></span>
          ))}
          {tags.length > 3 && <span className={chipClass} title={redactSecrets(tags.slice(3).join(", "))}>+{tags.length - 3}</span>}
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-2">
          {agent.autoRouteEnabled && (
            <span className="inline-flex items-center gap-1 text-[11px] text-secondary" title="Included in automatic routing when enabled">
              <Sparkles className="size-3 text-mint" strokeWidth={1.75} /> Auto-route
            </span>
          )}
          <button type="button" title={`Chat with ${title}`} aria-label={`Chat with ${title}`}
            onClick={(event) => { event.stopPropagation(); onChat(); }}
            className="grid size-7 place-items-center rounded-md text-secondary transition-[opacity,color,background-color] hover:bg-surface-recessed hover:text-mint [@media(hover:hover)]:opacity-0 group-hover:opacity-100 group-focus-within:opacity-100">
            <MessageSquare className="size-3.5" strokeWidth={1.75} />
          </button>
        </div>
      </div>
    </li>
  );
}
