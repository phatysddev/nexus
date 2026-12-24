import { lazy, Suspense } from "react";
import { SkeletonCards, SkeletonRows } from "../components/ui";
import { OverviewView } from "../features/overview/OverviewView";
import type {
  AgentSummary,
  BudgetStatus,
  MemoryEntry,
  PreferencesConfig,
  ProfileConfig,
  Project,
  ProvidersStatus,
} from "../types";
import type { RouteId, SettingsSection } from "./routes";

const ChatView = lazy(() => import("../features/chat/ChatView").then(m => ({ default: m.ChatView })));
const AgentsView = lazy(() => import("../features/agents/AgentsView").then(m => ({ default: m.AgentsView })));
const ProjectChatView = lazy(() => import("../features/projects/ProjectChatView").then(m => ({ default: m.ProjectChatView })));
const SettingsLayout = lazy(() => import("../features/settings/SettingsLayout").then(m => ({ default: m.SettingsLayout })));
const KnowledgeView = lazy(() => import("../features/knowledge/KnowledgeView").then(m => ({ default: m.KnowledgeView })));
const TasksView = lazy(() => import("../features/tasks/TasksView").then(m => ({ default: m.TasksView })));

interface MainRouterProps {
  route: RouteId;
  activeProjectId: string | null;
  settingsSection: SettingsSection;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  onBackToApp: () => void;
  preferences?: PreferencesConfig;
  profile: ProfileConfig;
  onProfileUpdated: (profile: ProfileConfig) => void;
  onPreferencesUpdated?: (next: PreferencesConfig) => void;
  coreVersion?: string | null;
  agents: AgentSummary[];
  memories: MemoryEntry[];
  projects: Project[];
  budget: BudgetStatus[];
  providersStatus: ProvidersStatus | null;
  pendingApprovals: number;
  onOpenNotifications: (approvalId?: number) => void;
  onOpenCommandPalette: () => void;
  onQuickAskSend: (prompt: string) => void;
  onOpenQuickAsk?: (prompt?: string) => void;
  onNavigate: (route: RouteId) => void;
  onSelectSettingsSection: (section: SettingsSection) => void;
  onChatWithAgent: (name: string) => void;
  onRefreshAgents: () => Promise<void>;
  onRefreshMemories: () => Promise<void>;
  onRefreshProjects: () => Promise<void>;
  onProjectDeleted: (deletedId: string) => void;
  onRefreshTelemetry: (savedProviders?: ProvidersStatus) => Promise<void>;
  onRefreshApprovals: () => Promise<void>;
}

export function MainRouter({
  route,
  activeProjectId,
  settingsSection,
  sidebarOpen,
  onToggleSidebar,
  onBackToApp,
  preferences,
  profile,
  onProfileUpdated,
  onPreferencesUpdated,
  coreVersion,
  agents,
  memories,
  projects,
  budget,
  providersStatus,
  pendingApprovals,
  onOpenNotifications,
  onOpenCommandPalette,
  onQuickAskSend,
  onOpenQuickAsk,
  onNavigate,
  onSelectSettingsSection,
  onChatWithAgent,
  onRefreshAgents,
  onRefreshMemories,
  onRefreshProjects,
  onProjectDeleted,
  onRefreshTelemetry,
  onRefreshApprovals,
}: MainRouterProps) {
  const activeProject = activeProjectId
    ? projects.find((p) => p.id === activeProjectId) ?? null
    : null;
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
          displayName={profile.displayName}
          timezone={profile.timezone}
          agents={agents}
          budget={budget}
          pendingApprovals={pendingApprovals}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={onToggleSidebar}
          runtimeOnline={Boolean(coreVersion)}
          localOnlyActive={Boolean(
            providersStatus?.privacy?.localOnlyRequests ||
              providersStatus?.privacy?.cloudModelUsage === false,
          )}
          onOpenChat={(prompt) =>
            onOpenQuickAsk ? onOpenQuickAsk(prompt) : onNavigate("chat")
          }
          onQuickAskSend={onQuickAskSend}
          onOpenCommandPalette={onOpenCommandPalette}
          onOpenApprovals={onOpenNotifications}
          onOpenAgents={() => onNavigate("agents")}
          onOpenTasks={() => onNavigate("tasks")}
          onChatWithAgent={onChatWithAgent}
          onOpenSettings={(section) => {
            if (section) onSelectSettingsSection(section);
            onNavigate("settings");
          }}
          onRefreshApprovals={onRefreshApprovals}
        />
      )}
      {route === "chat" && (
        <ChatView
          agents={agents}
          onRefreshAgents={onRefreshAgents}
          providers={providersStatus?.providers ?? []}
          models={providersStatus?.models ?? null}
          routing={providersStatus?.routing ?? null}
          privacy={providersStatus?.privacy ?? null}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={onToggleSidebar}
          runtimeOnline={Boolean(coreVersion)}
          onOpenSettings={(section) => {
            if (section) onSelectSettingsSection(section);
            onNavigate("settings");
          }}
          enterToSend={preferences?.chatEnterToSend ?? true}
          chatExpandSummaryByDefault={preferences?.chatExpandSummaryByDefault === true}
          onOpenApprovals={onOpenNotifications}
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
            if (section) onSelectSettingsSection(section);
            onNavigate("settings");
          }}
        />
      )}
      {route === "tasks" && (
        <TasksView
          projects={projects}
          agents={agents}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={onToggleSidebar}
          runtimeOnline={Boolean(coreVersion)}
          localOnlyActive={Boolean(
            providersStatus?.privacy?.localOnlyRequests ||
              providersStatus?.privacy?.cloudModelUsage === false,
          )}
          onOpenSettings={(section) => {
            if (section) onSelectSettingsSection(section);
            onNavigate("settings");
          }}
          onOpenChat={(prompt) =>
            onOpenQuickAsk ? onOpenQuickAsk(prompt) : onNavigate("chat")
          }
          onOpenApprovals={onOpenNotifications}
          onRefreshApprovals={onRefreshApprovals}
        />
      )}
      {route === "project" && activeProject && (
        <ProjectChatView
          project={activeProject}
          projects={projects}
          agents={agents}
          providers={providersStatus?.providers ?? []}
          models={providersStatus?.models ?? null}
          routing={providersStatus?.routing ?? null}
          privacy={providersStatus?.privacy ?? null}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={onToggleSidebar}
          runtimeOnline={Boolean(coreVersion)}
          enterToSend={preferences?.chatEnterToSend ?? true}
          chatExpandSummaryByDefault={preferences?.chatExpandSummaryByDefault === true}
          onOpenSettings={(section) => {
            onSelectSettingsSection(section);
            onNavigate("settings");
          }}
          onOpenApprovals={onOpenNotifications}
          onOpenTasks={() => onNavigate("tasks")}
          onAfterSend={onRefreshTelemetry}
          onApprovalSync={onRefreshApprovals}
          onRefreshProjects={onRefreshProjects}
          onProjectDeleted={onProjectDeleted}
        />
      )}
      {route === "knowledge" && (
        <KnowledgeView
          memories={memories}
          configDir={providersStatus?.configDir ?? null}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={onToggleSidebar}
          onRefreshMemories={onRefreshMemories}
          onOpenSearchSettings={() => {
            onSelectSettingsSection("models");
            onNavigate("settings");
          }}
        />
      )}
      {route === "settings" && (
        <SettingsLayout
          profile={profile}
          onProfileUpdated={onProfileUpdated}
          activeSection={settingsSection}
          onSelectSection={onSelectSettingsSection}
          onBackToApp={onBackToApp}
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
