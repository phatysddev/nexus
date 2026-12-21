import { Bot } from "lucide-react";
import { useRef } from "react";
import { EmptyState, SkeletonRows } from "../../../components/ui";
import type { AgentHistory } from "../hooks/useAgentHistory";
import type { AgentsModel } from "../hooks/useAgents";
import { AgentCard } from "./AgentCard";
import { AgentHistoryPane } from "./AgentHistoryPane";

export function AgentList({ model, history }: { model: AgentsModel; history: AgentHistory }) {
  const { tab, filteredAgents, activeSelection, reloading, setSelectedName, onChatWithAgent, openCreateWizard } = model;
  const pane = useRef<HTMLDivElement>(null);

  function selectAgent(name: string) {
    setSelectedName(name);
    if (pane.current && getComputedStyle(pane.current).overflowY === "visible") {
      document.getElementById("agents-inspector")?.scrollIntoView({ block: "start" });
    }
  }

  return (
    <div ref={pane} className="agents-list-pane min-w-0 p-4">
      {tab !== "My Agents" ? (
        <AgentHistoryPane tab={tab} history={history} />
      ) : reloading && !filteredAgents.length ? (
        <SkeletonRows rows={3} />
      ) : filteredAgents.length ? (
        <ul aria-label="My agents" className="space-y-2.5">
          {filteredAgents.map((agent) => (
            <AgentCard key={agent.name} agent={agent} selected={activeSelection?.name === agent.name}
              onSelect={() => selectAgent(agent.name)} onChat={() => onChatWithAgent(agent.name)} />
          ))}
        </ul>
      ) : (
        <EmptyState icon={Bot} title={model.agentCount ? "No matching agents" : "No agents yet"}
          description={model.agentCount ? "Try another name, @id, tag, or type." : "Create a Native, External, or Generative agent to get started."}
          action={model.agentCount ? undefined : { label: "Create agent", onClick: openCreateWizard }} />
      )}
    </div>
  );
}
