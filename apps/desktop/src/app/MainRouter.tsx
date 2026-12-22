import { lazy, Suspense } from "react";
import { SkeletonCards, SkeletonRows } from "../components/ui";
import { ChatView } from "../features/chat/ChatView";
import { KnowledgeView } from "../features/knowledge/KnowledgeView";
import { OverviewView } from "../features/overview/OverviewView";
import type {
  AgentSummary,
  BudgetStatus,
  MemoryEntry,
  PreferencesConfig,
  Project,
  ProvidersStatus,
} from "../types";
import type { RouteId, SettingsSection } from "./routes";

const AgentsView = lazy(() => import("../features/agents/AgentsView").then(m => ({ default: m.AgentsView })));
const ApprovalsView = lazy(() => import("../features/approvals/ApprovalsView").then(m => ({ default: m.ApprovalsView })));
const ProjectsView = lazy(() => import("../features/projects/ProjectsView").then(m => ({ default: m.ProjectsView })));
const SettingsLayout = lazy(() => import("../features/settings/SettingsLayout").then(m => ({ default: m.SettingsLayout })));
const TasksView = lazy(() => import("../features/tasks/TasksView").then(m => ({ default: m.TasksView })));

interface MainRouterProps {
  route: RouteId;
  settingsSection: SettingsSection;
  temporaryChat: boolean;
  onToggleTemporaryChat: (next: boolean) => void;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  preferences?: PreferencesConfig;
  newChatNonce?: number;
  onPreferencesUpdated?: (next: PreferencesConfig) => void;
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
  onToggleTemporaryChat,
  sidebarOpen,
  onToggleSidebar,
  preferences,
  newChatNonce,
  onPreferencesUpdated,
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
  onRefreshAgents,
  onRefreshMemories,
  onRefreshProjects,
  onRefreshTelemetry,
  onRefreshApprovals,
}: MainRouterProps) {
  return (
    <main className="flex min-h-0 min-w-0 flex-1 overflow-hidden bg-canvas">
      <Suspense
        fallback={
          <div className="flex-1 space-y-4 overflow-y-auto p-6">
            <SkeletonCards count={4} />
            <SkeletonRows rows={4} />
          </div>
        }
      >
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
          onToggleTemporaryChat={onToggleTemporaryChat}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={onToggleSidebar}
          runtimeOnline={Boolean(coreVersion)}
          onOpenSettings={(section) => {
            onSelectSettingsSection(section);
            onNavigate("settings");
          }}
          enterToSend={preferences?.chatEnterToSend ?? true}
          expandSummaryByDefault={preferences?.chatExpandSummaryByDefault ?? false}
          newChatNonce={newChatNonce ?? 0}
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
          providersStatus={providersStatus}
          memories={memories}
          projects={projects}
          onRefreshAgents={onRefreshAgents}
          onRefreshProjects={onRefreshProjects}
          onRefreshTelemetry={onRefreshTelemetry}
          onChatWithAgent={onChatWithAgent}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={onToggleSidebar}
          runtimeOnline={Boolean(coreVersion)}
          localOnlyActive={Boolean(providersStatus?.privacy?.localOnlyRequests ||
            providersStatus?.privacy?.cloudModelUsage === false)}
          onOpenSettings={(section) => {
            onSelectSettingsSection(section);
            onNavigate("settings");
          }}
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
        <ApprovalsView
          onResolved={onRefreshApprovals}
          onOpenOverview={() => onNavigate("overview")}
        />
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
          preferences={preferences}
          onPreferencesUpdated={onPreferencesUpdated}
        />
      )}
      </Suspense>
    </main>
  );
}
