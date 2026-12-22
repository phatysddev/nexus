import { Plus } from "lucide-react";
import { useState } from "react";
import { SkeletonRows } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import { formatAgentDisplayName } from "../../chat/chat";
import type { AgentsModel } from "../hooks/useAgents";
import { AgentCard } from "./AgentCard";
import { AgentInspector } from "./AgentInspector";
import { AgentOverlay } from "./AgentOverlay";
import { AgentTemplates } from "./AgentTemplates";

export function MyAgents({ model }: { model: AgentsModel }) {
  const [inspectedName, setInspectedName] = useState<string | null>(null);
  const { filteredAgents, agentCount, reloading } = model;
  const agent = filteredAgents.find((item) => item.name === inspectedName);

  return (
    <>
      <section aria-label="My agents">
        <ul className="agents-catalog-grid grid gap-4">
          <li className="min-w-0">
            <button type="button" onClick={model.openCreateStudio}
              className="flex h-full min-h-[136px] w-full cursor-pointer flex-col items-start rounded-xl border border-dashed border-border-strong bg-surface p-5 text-left transition-colors hover:border-mint hover:bg-surface-elevated">
              <span className="grid size-9 place-items-center rounded-lg bg-mint-bg text-mint">
                <Plus className="size-5" strokeWidth={1.75} />
              </span>
              <span className="mt-4 text-sm font-semibold text-primary">Create agent</span>
              <span className="mt-1 text-[13px] text-secondary">Describe what tasks you want it to do</span>
            </button>
          </li>
          {filteredAgents.map((item) => (
            <AgentCard key={item.name} agent={item}
              onSelect={() => setInspectedName(item.name)}
              onChat={() => model.onChatWithAgent(item.name)} />
          ))}
        </ul>
        {reloading && !filteredAgents.length ? (
          <div className="mt-4"><SkeletonRows rows={3} /></div>
        ) : agentCount > 0 && !filteredAgents.length ? (
          <p role="status" className="mt-4 text-[13px] text-secondary">No matching agents. Try another name, @id, tag, or type.</p>
        ) : null}
      </section>
      <AgentTemplates onUseTemplate={model.openTemplateStudio} />
      {agent && (
        <AgentOverlay variant="drawer" label={`Agent inspector for ${redactSecrets(agent.displayName || formatAgentDisplayName(agent.name))}`}
          onClose={() => setInspectedName(null)}>
          <AgentInspector model={model} agent={agent} onClose={() => setInspectedName(null)} />
        </AgentOverlay>
      )}
    </>
  );
}
