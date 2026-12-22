import { Button } from "../../components/ui";
import { type AgentsViewProps } from "./agents";
import { AgentStudioView } from "./AgentStudioView";
import { AgentsWorkspace } from "./components/AgentsWorkspace";
import { useAgents } from "./hooks/useAgents";

export function AgentsView(props: AgentsViewProps) {
  const model = useAgents(props);

  if (!model.studio) return <AgentsWorkspace model={model} />;
  const id = model.studio.id;
  const agent = id ? props.agents.find((entry) => entry.name === id) : undefined;

  if (id && !agent) {
    return <div className="space-y-3 p-6 text-sm text-secondary">
      <Button variant="compact" onClick={model.closeStudio}>← Agents</Button>
      <p role="status">Agent definition unavailable.</p>
    </div>;
  }

  return <AgentStudioView key={id ?? "new"} {...props} agent={agent}
    template={model.studioTemplate} onClose={model.closeStudio} />;
}
