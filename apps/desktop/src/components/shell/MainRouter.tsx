import type { RouteId, SettingsSection } from "../../routes";
import { SettingsView } from "../../views/SettingsView";
import {
  AgentsShellView,
  ApprovalsShellView,
  ChatShellView,
  KnowledgeShellView,
  OverviewView,
  ProjectsShellView,
  TasksShellView,
} from "../../views/WorkspaceViews";

interface MainRouterProps {
  route: RouteId;
  settingsSection: SettingsSection;
  temporaryChat: boolean;
  coreVersion?: string | null;
  onNavigate: (route: RouteId) => void;
  onSelectSettingsSection: (section: SettingsSection) => void;
}

export function MainRouter({
  route,
  settingsSection,
  temporaryChat,
  coreVersion,
  onNavigate,
  onSelectSettingsSection,
}: MainRouterProps) {
  return (
    <main className="flex min-h-0 min-w-0 flex-1 overflow-hidden bg-canvas">
      {route === "overview" && (
        <OverviewView onOpenChat={() => onNavigate("chat")} />
      )}
      {route === "chat" && <ChatShellView temporaryChat={temporaryChat} />}
      {route === "agents" && <AgentsShellView />}
      {route === "tasks" && <TasksShellView />}
      {route === "approvals" && <ApprovalsShellView />}
      {route === "projects" && <ProjectsShellView />}
      {route === "knowledge" && <KnowledgeShellView />}
      {route === "settings" && (
        <SettingsView
          activeSection={settingsSection}
          onSelectSection={onSelectSettingsSection}
          coreVersion={coreVersion}
        />
      )}
    </main>
  );
}
