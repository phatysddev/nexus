import { MasterDetailLayout } from "../../components/ui";
import { type AgentsViewProps } from "./agents";
import { AgentInspector } from "./components/AgentInspector";
import { AgentList } from "./components/AgentList";
import { AgentTypeSelector } from "./components/AgentTypeSelector";
import { useAgents } from "./hooks/useAgents";
import { ExternalAgentWizard } from "./wizards/ExternalAgentWizard";
import { GenerativeAgentWizard } from "./wizards/GenerativeAgentWizard";
import { NativeAgentWizard } from "./wizards/NativeAgentWizard";

export function AgentsView(props: AgentsViewProps) {
  const model = useAgents(props);
  const {
    memories, projects, onRefreshAgents, onRefreshProjects, onRefreshTelemetry,
    setSelectedName, wizardMode, closeWizard,
  } = model;

  if (wizardMode?.kind === "choose") {
    return (
      <AgentTypeSelector model={model} />
    );
  }

  if (wizardMode?.kind === "native") {
    return (
      <NativeAgentWizard
        initialAgent={wizardMode.agent}
        memories={memories}
        onCancel={closeWizard}
        onSaved={async (saved) => {
          await onRefreshAgents();
          setSelectedName(saved.name);
          closeWizard();
        }}
      />
    );
  }

  if (wizardMode?.kind === "external") {
    return (
      <ExternalAgentWizard
        initialAgent={wizardMode.agent}
        memories={memories}
        projects={projects}
        onCancel={closeWizard}
        onSaved={async (saved) => {
          await onRefreshAgents();
          if (onRefreshProjects) {
            await onRefreshProjects();
          }
          setSelectedName(saved.name);
          closeWizard();
        }}
      />
    );
  }

  if (wizardMode?.kind === "generative") {
    return (
      <GenerativeAgentWizard
        initialAgent={wizardMode.agent}
        memories={memories}
        onCancel={closeWizard}
        onAfterTest={onRefreshTelemetry}
        onSaved={async (saved) => {
          await onRefreshAgents();
          setSelectedName(saved.name);
          closeWizard();
        }}
      />
    );
  }

  return (
    <MasterDetailLayout>
      {/* Center List */}
      <AgentList model={model} />

      {/* Right Inspector */}
      <AgentInspector model={model} />
    </MasterDetailLayout>
  );
}
