import { type AgentsViewProps } from "./agents";
import { AgentsSidebarToggle } from "./components/AgentsHeader";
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
    wizardMode, closeWizard,
  } = model;

  const wizardHeader = (
    <header className="flex h-[48px] shrink-0 items-center px-4">
      <AgentsSidebarToggle model={model} />
    </header>
  );

  if (wizardMode?.kind === "choose") {
    return (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {wizardHeader}
        <AgentTypeSelector model={model} />
      </div>
    );
  }

  if (wizardMode?.kind === "native") {
    return (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {wizardHeader}
        <NativeAgentWizard
          initialAgent={wizardMode.agent}
          templateDraft={wizardMode.templateDraft}
          memories={memories}
          onCancel={closeWizard}
          onSaved={async () => {
            await onRefreshAgents();
            closeWizard();
          }}
        />
      </div>
    );
  }

  if (wizardMode?.kind === "external") {
    return (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {wizardHeader}
        <ExternalAgentWizard
          initialAgent={wizardMode.agent}
          templateDraft={wizardMode.templateDraft}
          memories={memories}
          projects={projects}
          onCancel={closeWizard}
          onSaved={async () => {
            await onRefreshAgents();
            if (onRefreshProjects) {
              await onRefreshProjects();
            }
            closeWizard();
          }}
        />
      </div>
    );
  }

  if (wizardMode?.kind === "generative") {
    return (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {wizardHeader}
        <GenerativeAgentWizard
          initialAgent={wizardMode.agent}
          templateDraft={wizardMode.templateDraft}
          memories={memories}
          onCancel={closeWizard}
          onAfterTest={onRefreshTelemetry}
          onSaved={async () => {
            await onRefreshAgents();
            closeWizard();
          }}
        />
      </div>
    );
  }

  return <AgentsWorkspace model={model} />;
}
