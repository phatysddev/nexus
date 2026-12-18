import { AgentsView } from "../features/agents/AgentsView";
import { ApprovalsView } from "../features/approvals/ApprovalsView";
import { ChatView } from "../features/chat/ChatView";
import { KnowledgeView } from "../features/knowledge/KnowledgeView";
import { OverviewView } from "../features/overview/OverviewView";
import { ProjectsView } from "../features/projects/ProjectsView";
import { SettingsLayout } from "../features/settings/SettingsLayout";
import { TasksView } from "../features/tasks/TasksView";
import type {
  AgentSummary,
  BudgetStatus,
  MemoryEntry,
  Project,
  ProvidersStatus,
} from "../types";
import type { RouteId, SettingsSection } from "./routes";

interface MainRouterProps {
  route: RouteId;
  settingsSection: SettingsSection;
  temporaryChat: boolean;
  coreVersion?: string | null;
  agents: AgentSummary[];
  selectedAgent: string | null;
  memories: MemoryEntry[];
  projects: Project[];
  budget: BudgetStatus[];
  providersStatus: ProvidersStatus | null;
  pendingApprovals: number;
  quickAskDraft?: string | null;
  onClearQuickAskDraft?: () => void;
  onOpenQuickAsk?: (prompt?: string) => void;
  onNavigate: (route: RouteId) => void;
  onSelectSettingsSection: (section: SettingsSection) => void;
  onSelectAgent: (name: string | null) => void;
  onChatWithAgent: (name: string) => void;
  onWizardModeChange: (label: string | null) => void;
  onRefreshAgents: () => Promise<void>;
  onRefreshMemories: () => Promise<void>;
  onRefreshProjects: () => Promise<void>;
  onRefreshTelemetry: () => Promise<void>;
  onRefreshApprovals: () => Promise<void>;
}

export function MainRouter({
  route,
  settingsSection,
  temporaryChat,
  coreVersion,
  agents,
  selectedAgent,
  memories,
  projects,
  budget,
  providersStatus,
  pendingApprovals,
  quickAskDraft,
  onClearQuickAskDraft,
  onOpenQuickAsk,
  onNavigate,
  onSelectSettingsSection,
  onSelectAgent,
  onChatWithAgent,
  onWizardModeChange,
  onRefreshAgents,
  onRefreshMemories,
  onRefreshProjects,
  onRefreshTelemetry,
  onRefreshApprovals,
}: MainRouterProps) {
  return (
    <main className="flex min-h-0 min-w-0 flex-1 overflow-hidden bg-canvas">
      {route === "overview" && (
        <OverviewView
          agents={agents}
          pendingApprovals={pendingApprovals}
          onOpenChat={(prompt) =>
            onOpenQuickAsk ? onOpenQuickAsk(prompt) : onNavigate("chat")
          }
          onOpenApprovals={() => onNavigate("approvals")}
          onOpenAgents={() => onNavigate("agents")}
          onRefreshApprovals={onRefreshApprovals}
        />
      )}
      {route === "chat" && (
        <ChatView
          agents={agents}
          selectedAgent={selectedAgent}
          onSelectAgent={onSelectAgent}
          models={providersStatus?.models ?? null}
          routing={providersStatus?.routing ?? null}
          privacy={providersStatus?.privacy ?? null}
          temporaryChat={temporaryChat}
          initialDraft={quickAskDraft}
          onConsumeInitialDraft={onClearQuickAskDraft}
          onAfterSend={onRefreshTelemetry}
          onOpenApprovals={() => onNavigate("approvals")}
          onOpenTasks={() => onNavigate("tasks")}
          projects={projects}
        />
      )}
      {route === "agents" && (
        <AgentsView
          agents={agents}
          memories={memories}
          projects={projects}
          onRefreshAgents={onRefreshAgents}
          onRefreshProjects={onRefreshProjects}
          onRefreshTelemetry={onRefreshTelemetry}
          onChatWithAgent={onChatWithAgent}
          onWizardModeChange={onWizardModeChange}
        />
      )}
      {route === "tasks" && (
        <TasksView
          projects={projects}
          onOpenApprovals={() => onNavigate("approvals")}
          onRefreshApprovals={onRefreshApprovals}
        />
      )}
      {route === "approvals" && (
        <ApprovalsView onResolved={onRefreshApprovals} />
      )}
      {route === "projects" && (
        <ProjectsView
          projects={projects}
          memories={memories}
          onRefreshProjects={onRefreshProjects}
          onRefreshMemories={onRefreshMemories}
        />
      )}
      {route === "knowledge" && (
        <KnowledgeView
          memories={memories}
          configDir={providersStatus?.configDir ?? null}
          onRefreshMemories={onRefreshMemories}
          onOpenSearchSettings={() => {
            onSelectSettingsSection("models");
            onNavigate("settings");
          }}
        />
      )}
      {route === "settings" && (
        <SettingsLayout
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
