import { useEffect, useState } from "react";
import type {
  AgentSummary,
  ExecutionRuntime,
  ExternalAdapterKind,
  McpServerSummary,
  Project,
  RemoteRuntimeSummary,
  SandboxNetworkMode,
  SessionStrategy,
  ToolPermission,
  WorkspaceAccess,
} from "../../../types";
import { isTauriRuntime, listMcpServers, listRemoteRuntimes } from "../api";
import { EXTERNAL_ADAPTERS, initialExternalPermissions } from "../external";

import type { AgentTemplateDraft } from "../templates";

export function useExternalForm(
  initialAgent: AgentSummary | null,
  projects: Project[],
  templateDraft?: AgentTemplateDraft,
) {
  const isEditing = Boolean(initialAgent);
  const initialAdapter: ExternalAdapterKind = initialAgent?.adapter ?? "codex";
  const initialMeta =
    EXTERNAL_ADAPTERS.find((a) => a.id === initialAdapter) ??
    EXTERNAL_ADAPTERS[0];

  const [adapter, setAdapter] = useState<ExternalAdapterKind>(initialAdapter);
  const [name, setName] = useState(initialAgent?.name ?? templateDraft?.name ?? initialMeta.defaultSlug);
  const [category, setCategory] = useState(
    initialAgent?.category ?? templateDraft?.category ?? "Security Audit",
  );
  const [description, setDescription] = useState(
    initialAgent?.description ?? templateDraft?.description ?? initialMeta.defaultDescription,
  );
  const [capabilitiesInput, setCapabilitiesInput] = useState(
    (initialAgent?.capabilities ?? templateDraft?.capabilities)?.join(", ") || "static-analysis, read-only-audit",
  );
  const initialRuntime = initialAgent?.executionRuntime;
  const normalizedRuntime: ExecutionRuntime =
    (initialRuntime as string | null) === "cloud"
      ? "remote"
      : initialRuntime ?? "local";
  const [executionRuntime, setExecutionRuntime] =
    useState<ExecutionRuntime>(normalizedRuntime);
  const [remoteServerId, setRemoteServerId] = useState(
    initialAgent?.remoteServerId ?? "",
  );
  const [sandboxImage, setSandboxImage] = useState(
    initialAgent?.sandboxImage ?? "",
  );
  const [sandboxNetworkMode, setSandboxNetworkMode] = useState<
    SandboxNetworkMode | ""
  >(initialAgent?.sandboxNetworkMode ?? "");
  const [remoteServers, setRemoteServers] = useState<RemoteRuntimeSummary[]>(
    [],
  );
  const [executablePath, setExecutablePath] = useState(
    initialAgent?.executablePath ?? "",
  );
  const [projectId, setProjectId] = useState(
    initialAgent?.projectId ?? (templateDraft ? "" : projects[0]?.id ?? ""),
  );
  const [workspacePath, setWorkspacePath] = useState(
    initialAgent?.workspacePath ?? (templateDraft ? "" : projects[0]?.rootPath ?? ""),
  );
  const [workspaceAccess, changeWorkspaceAccess] = useState<WorkspaceAccess>(
    initialAgent?.workspaceAccess ?? "read_only",
  );
  const [timeoutMins, setTimeoutMins] = useState(
    String(initialAgent?.timeoutMins ?? 30),
  );
  const [maxConcurrentRuns, setMaxConcurrentRuns] = useState(
    String(initialAgent?.maxConcurrentRuns ?? 1),
  );
  const [sessionStrategy, setSessionStrategy] = useState<SessionStrategy>(
    initialAgent?.sessionStrategy ?? "new_per_run",
  );
  const [systemPrompt, setSystemPrompt] = useState(
    initialAgent?.systemPrompt ?? templateDraft?.systemPrompt ?? initialMeta.defaultInstructions,
  );
  const [toolPermissions, setToolPermissions] = useState<
    Record<string, ToolPermission>
  >(() =>
    initialAgent && Object.keys(initialAgent.toolPermissions).length > 0
      ? { ...initialExternalPermissions(), ...initialAgent.toolPermissions }
      : initialExternalPermissions(),
  );
  const [mcpServers, setMcpServers] = useState<McpServerSummary[]>([]);
  const [selectedMcp, setSelectedMcp] = useState<string[]>(
    initialAgent?.mcpServers ?? (templateDraft ? [] : ["google-sheets"]),
  );
  const [selectedBrain, setSelectedBrain] = useState<string[]>(
    initialAgent?.brain ?? [],
  );

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void listMcpServers().then(setMcpServers).catch(() => {});
    void listRemoteRuntimes().then(setRemoteServers).catch(() => {});
  }, []);

  return {
    isEditing,
    adapter,
    setAdapter,
    name,
    setName,
    category,
    setCategory,
    description,
    setDescription,
    capabilitiesInput,
    setCapabilitiesInput,
    executionRuntime,
    setExecutionRuntime,
    remoteServerId,
    setRemoteServerId,
    sandboxImage,
    setSandboxImage,
    sandboxNetworkMode,
    setSandboxNetworkMode,
    remoteServers,
    executablePath,
    setExecutablePath,
    projectId,
    setProjectId,
    workspacePath,
    setWorkspacePath,
    workspaceAccess,
    setWorkspaceAccess: (mode: WorkspaceAccess) => {
      changeWorkspaceAccess(mode);
      const defaults = EXTERNAL_ADAPTERS.find(a => a.id === adapter);
      const writePrompt = "Make the requested changes only in the isolated worktree. Never delete files, commit, or push.";
      if (defaults && (systemPrompt === defaults.defaultInstructions || systemPrompt === writePrompt)) {
        setSystemPrompt(mode === "worktree" ? writePrompt : defaults.defaultInstructions);
      }
    },
    timeoutMins,
    setTimeoutMins,
    maxConcurrentRuns,
    setMaxConcurrentRuns,
    sessionStrategy,
    setSessionStrategy,
    systemPrompt,
    setSystemPrompt,
    toolPermissions: workspaceAccess === "worktree"
      ? { ...toolPermissions, "filesystem:delete": "deny" as const, "git:push": "ask" as const }
      : toolPermissions,
    setToolPermissions,
    mcpServers,
    selectedMcp,
    setSelectedMcp,
    selectedBrain,
    setSelectedBrain,
  };
}
