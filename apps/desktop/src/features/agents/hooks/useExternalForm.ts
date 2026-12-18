import { useEffect, useState } from "react";
import type {
  AgentSummary,
  ExecutionRuntime,
  ExternalAdapterKind,
  McpServerSummary,
  Project,
  SessionStrategy,
  ToolPermission,
  WorkspaceAccess,
} from "../../../types";
import { isTauriRuntime, listMcpServers } from "../api";
import { EXTERNAL_ADAPTERS, initialExternalPermissions } from "../external";

export function useExternalForm(
  initialAgent: AgentSummary | null,
  projects: Project[],
) {
  const isEditing = Boolean(initialAgent);
  const initialAdapter: ExternalAdapterKind = initialAgent?.adapter ?? "codex";
  const initialMeta =
    EXTERNAL_ADAPTERS.find((a) => a.id === initialAdapter) ??
    EXTERNAL_ADAPTERS[0];

  const [adapter, setAdapter] = useState<ExternalAdapterKind>(initialAdapter);
  const [name, setName] = useState(initialAgent?.name ?? initialMeta.defaultSlug);
  const [category, setCategory] = useState(
    initialAgent?.category ?? "Security Audit",
  );
  const [description, setDescription] = useState(
    initialAgent?.description ?? initialMeta.defaultDescription,
  );
  const [capabilitiesInput, setCapabilitiesInput] = useState(
    initialAgent?.capabilities.join(", ") || "static-analysis, read-only-audit",
  );
  const [executionRuntime, setExecutionRuntime] = useState<ExecutionRuntime>(
    initialAgent?.executionRuntime ?? "local",
  );
  const [executablePath, setExecutablePath] = useState(
    initialAgent?.executablePath ?? "",
  );
  const [projectId, setProjectId] = useState(
    initialAgent?.projectId ?? projects[0]?.id ?? "",
  );
  const [workspacePath, setWorkspacePath] = useState(
    initialAgent?.workspacePath ?? projects[0]?.rootPath ?? "",
  );
  const [workspaceAccess, setWorkspaceAccess] = useState<WorkspaceAccess>(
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
    initialAgent?.systemPrompt ?? initialMeta.defaultInstructions,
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
    initialAgent?.mcpServers ?? ["google-sheets"],
  );
  const [selectedBrain, setSelectedBrain] = useState<string[]>(
    initialAgent?.brain ?? [],
  );

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void listMcpServers().then(setMcpServers).catch(() => {});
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
    executablePath,
    setExecutablePath,
    projectId,
    setProjectId,
    workspacePath,
    setWorkspacePath,
    workspaceAccess,
    setWorkspaceAccess,
    timeoutMins,
    setTimeoutMins,
    maxConcurrentRuns,
    setMaxConcurrentRuns,
    sessionStrategy,
    setSessionStrategy,
    systemPrompt,
    setSystemPrompt,
    toolPermissions,
    setToolPermissions,
    mcpServers,
    selectedMcp,
    setSelectedMcp,
    selectedBrain,
    setSelectedBrain,
  };
}
