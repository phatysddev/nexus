import { StatusDot } from "../../../components/ui";
import { MessageSquare } from "lucide-react";
import { redactSecrets } from "../../../lib/redact";
import type { AgentSummary } from "../../../types";
import { formatAgentDisplayName } from "../../chat/chat";
import { AgentIcon } from "./AgentIcon";
import { archetypeLabels } from "./AgentIdentity";

export function AgentCard({ agent, onSelect, onChat }: {
  agent: Pick<AgentSummary, "name" | "displayName" | "description" | "archetype" | "icon" | "enabled">;
  onSelect?: () => void;
  onChat?: () => void;
}) {
  const title = redactSecrets(agent.displayName || formatAgentDisplayName(agent.name));
  const description = redactSecrets(agent.description);

  return (
    <li className="agents-catalog-card group relative flex min-h-[136px] min-w-0 flex-col justify-between gap-3 p-5">
      <div className="flex items-center justify-between gap-2">
        <AgentIcon archetype={agent.archetype} icon={agent.icon} />
        <span className="flex items-center gap-1.5 text-xs text-secondary">
          <StatusDot tone={agent.enabled ? "mint" : "muted"} label={agent.enabled ? "Enabled" : "Disabled"} className="shrink-0" />
          {archetypeLabels[agent.archetype]}
        </span>
      </div>
      <div className="min-w-0 grow">
        <h3 className="truncate text-sm font-semibold text-primary" title={title}>
          {onSelect ? <button type="button" aria-haspopup="dialog" aria-label={`Inspect ${title}`}
            className="block max-w-full cursor-pointer truncate text-left after:absolute after:inset-0 after:rounded-xl focus-visible:after:outline-2 focus-visible:after:outline-mint"
            onClick={onSelect}>
            {title}
          </button> : title}
        </h3>
        <p className="mt-1.5 line-clamp-2 pr-7 text-[13px] leading-relaxed wrap-anywhere text-secondary" title={description || undefined}>
          {description || "No description"}
        </p>
      </div>
      {onChat && <button type="button" title={`Chat with ${title}`} aria-label="Open in Chat"
        className="agents-card-chat absolute right-3 bottom-3 grid size-7 place-items-center rounded-md text-secondary transition-opacity hover:bg-surface-recessed hover:text-mint focus-visible:opacity-100"
        onClick={(event) => { event.stopPropagation(); onChat(); }}>
        <MessageSquare className="size-3.5" strokeWidth={1.75} />
      </button>}
    </li>
  );
}
