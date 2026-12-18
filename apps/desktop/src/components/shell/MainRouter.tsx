import type {
  AgentSummary,
  BudgetStatus,
  MemoryEntry,
  ProvidersStatus,
} from "../../lib/nexus";
import type { RouteId, SettingsSection } from "../../routes";
import { AgentsView } from "../../views/AgentsView";
import { ChatView } from "../../views/ChatView";
import { KnowledgeView } from "../../views/KnowledgeView";
import { SettingsView } from "../../views/SettingsView";
import {
  ApprovalsShellView,
  OverviewView,
  ProjectsShellView,
  TasksShellView,
} from "../../views/WorkspaceViews";

interface MainRouterProps {
  route: RouteId;
  settingsSection: SettingsSection;
  temporaryChat: boolean;
  coreVersion?: string | null;
  agents: AgentSummary[];
  selectedAgent: string | null;
  memories: MemoryEntry[];
  budget: BudgetStatus[];
  providersStatus: ProvidersStatus | null;
  onNavigate: (route: RouteId) => void;
  onSelectSettingsSection: (section: SettingsSection) => void;
  onSelectAgent: (name: string | null) => void;
  onChatWithAgent: (name: string) => void;
  onWizardModeChange: (label: string | null) => void;
  onRefreshAgents: () => Promise<void>;
  onRefreshMemories: () => Promise<void>;
  onRefreshTelemetry: () => Promise<void>;
}

export function MainRouter({
  route,
  settingsSection,
  temporaryChat,
  coreVersion,
  agents,
  selectedAgent,
  memories,
  budget,
  providersStatus,
  onNavigate,
  onSelectSettingsSection,
  onSelectAgent,
  onChatWithAgent,
  onWizardModeChange,
  onRefreshAgents,
  onRefreshMemories,
  onRefreshTelemetry,
}: MainRouterProps) {
  return (
    <main className="flex min-h-0 min-w-0 flex-1 overflow-hidden bg-canvas">
      {route === "overview" && (
        <OverviewView
          agentCount={agents.length}
          onOpenChat={() => onNavigate("chat")}
        />
      )}
      {route === "chat" && (
        <ChatView
          agents={agents}
          selectedAgent={selectedAgent}
          onSelectAgent={onSelectAgent}
          models={providersStatus?.models ?? null}
          temporaryChat={temporaryChat}
          onAfterSend={onRefreshTelemetry}
        />
      )}
      {route === "agents" && (
        <AgentsView
          agents={agents}
          memories={memories}
          onRefreshAgents={onRefreshAgents}
          onRefreshTelemetry={onRefreshTelemetry}
          onChatWithAgent={onChatWithAgent}
          onWizardModeChange={onWizardModeChange}
        />
      )}
      {route === "tasks" && <TasksShellView />}
      {route === "approvals" && <ApprovalsShellView />}
      {route === "projects" && <ProjectsShellView />}
      {route === "knowledge" && (
        <KnowledgeView
          memories={memories}
          configDir={providersStatus?.configDir ?? null}
          onRefreshMemories={onRefreshMemories}
        />
      )}
      {route === "settings" && (
        <SettingsView
          activeSection={settingsSection}
          onSelectSection={onSelectSettingsSection}
          coreVersion={coreVersion}
          budget={budget}
          providersStatus={providersStatus}
          onRefreshTelemetry={onRefreshTelemetry}
        />
      )}
    </main>
  );
}
