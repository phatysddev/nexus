import { type AgentsViewProps } from "./agents";
import { AgentsWorkspace } from "./components/AgentsWorkspace";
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
        templateDraft={wizardMode.templateDraft}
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
        templateDraft={wizardMode.templateDraft}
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
        templateDraft={wizardMode.templateDraft}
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

  return <AgentsWorkspace model={model} />;
}
