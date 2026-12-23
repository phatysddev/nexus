import { useState } from "react";
import { useToast } from "../../app/ToastProvider";
import { Button } from "../../components/ui";
import { redactSecrets } from "../../lib/redact";
import type {
  AgentSummary,
  ModelTiers,
  PrivacyConfig,
  Project,
  ProjectPermissionMode,
  ProviderStatus,
  RoutingConfig,
} from "../../types";
import { ChatSessionProvider } from "../chat/context/ChatSessionContext";
import { Composer } from "../chat/components/Composer";
import { MessageStream } from "../chat/components/MessageStream";
import { useChat } from "../chat/hooks/useChat";
import { deleteProject, updateProjectPermission } from "./api";
import { ProjectEmptyState } from "./components/ProjectEmptyState";
import { ProjectHeader } from "./components/ProjectHeader";
import { PERMISSION_META } from "./permissionMeta";

export interface ProjectChatViewProps {
  project: Project;
  projects: Project[];
  agents: AgentSummary[];
  providers: ProviderStatus[];
  models: ModelTiers | null;
  routing?: RoutingConfig | null;
  privacy?: PrivacyConfig | null;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  runtimeOnline: boolean;
  enterToSend?: boolean;
  chatExpandSummaryByDefault?: boolean;
  onOpenSettings: (section: "models" | "privacy") => void;
  onOpenApprovals?: (approvalId?: number) => void;
  onOpenTasks?: () => void;
  onAfterSend: () => Promise<void>;
  onApprovalSync: () => Promise<void>;
  onRefreshProjects: () => Promise<void>;
  onProjectDeleted: (deletedId: string) => void;
}

function ProjectChatInner({
  project,
  projects,
  agents,
  providers,
  models,
  routing,
  privacy,
  sidebarOpen,
  onToggleSidebar,
  runtimeOnline,
  enterToSend,
  chatExpandSummaryByDefault,
  onOpenSettings,
  onOpenApprovals,
  onOpenTasks,
  onRefreshProjects,
  onProjectDeleted,
}: ProjectChatViewProps) {
  const chatModel = useChat({
    agents,
    providers,
    models,
    routing,
    privacy,
    sidebarOpen,
    onToggleSidebar,
    runtimeOnline,
    onOpenSettings,
    enterToSend,
    chatExpandSummaryByDefault,
    onOpenApprovals,
    onOpenTasks,
    projects,
  });
  const toast = useToast();
  const [updatingPermission, setUpdatingPermission] = useState(false);
  const [removingProject, setRemovingProject] = useState(false);

  async function handleChangePermission(mode: ProjectPermissionMode) {
    if (updatingPermission || mode === project.permissionMode) return;
    setUpdatingPermission(true);
    try {
      await updateProjectPermission(project.id, mode);
      await onRefreshProjects();
      toast.success(`Permission set to ${PERMISSION_META[mode].label}`);
    } catch (err) {
      chatModel.setError(redactSecrets(String(err)));
    } finally {
      setUpdatingPermission(false);
    }
  }

  async function handleRemoveProject() {
    if (removingProject) return;
    setRemovingProject(true);
    try {
      await deleteProject(project.id);
      await onRefreshProjects();
      toast.success(`Removed ${project.name}`);
      onProjectDeleted(project.id);
    } catch (err) {
      chatModel.setError(redactSecrets(String(err)));
      setRemovingProject(false);
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-canvas">
      <ProjectHeader
        project={project}
        model={chatModel}
        sidebarOpen={sidebarOpen}
        onToggleSidebar={onToggleSidebar}
        updatingPermission={updatingPermission}
        removingProject={removingProject}
        onChangePermission={handleChangePermission}
        onRemoveProject={handleRemoveProject}
      />

      {chatModel.error && (
        <div className="flex items-start justify-between gap-3 border-b border-danger/30 bg-danger-bg px-6 py-2 text-xs text-danger">
          <span className="min-w-0 break-words">{redactSecrets(chatModel.error)}</span>
          <Button onClick={() => chatModel.setError(null)} variant="dismiss">
            Dismiss
          </Button>
        </div>
      )}

      <MessageStream
        model={chatModel}
        runtimeOnline={runtimeOnline}
        emptyState={
          <ProjectEmptyState
            project={project}
            runtimeOnline={runtimeOnline}
            onSelectPrompt={(prompt) => chatModel.setDraft(prompt)}
          />
        }
      />

      <Composer
        model={chatModel}
        placeholder={`Ask or work inside ${project.name}...`}
      />
    </div>
  );
}

export function ProjectChatView(props: ProjectChatViewProps) {
  return (
    <ChatSessionProvider
      key={props.project.id}
      activeRoute="project"
      projectId={props.project.id}
      defaultAutoRoute={false}
      preferencesReady
      defaultTemporaryChat={false}
      privacy={props.privacy ?? null}
      onAfterSend={props.onAfterSend}
      onApprovalSync={props.onApprovalSync}
    >
      <ProjectChatInner {...props} />
    </ChatSessionProvider>
  );
}
