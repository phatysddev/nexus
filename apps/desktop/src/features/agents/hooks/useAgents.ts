import { useEffect, useMemo, useRef, useState } from "react";
import { type AgentSummary } from "../../../types";
import { useToast } from "../../../app/ToastProvider";
import { redactSecrets } from "../../../lib/redact";
import { formatAgentDisplayName } from "../../chat/chat";
import { type AgentsViewProps, type AgentsTab, type AgentTypeFilter } from "../agents";
import { deleteAgent, isTauriRuntime, reindexAgentRouting, saveAgent } from "../api";
import type { AgentTemplate } from "../templates";
import { studioPath, studioRoute } from "../../../app/routes";

export function useAgents({
  agents,
  memories,
  projects,
  onRefreshAgents,
  onRefreshProjects,
  onRefreshTelemetry,
  onChatWithAgent,
  sidebarOpen, onToggleSidebar, runtimeOnline, localOnlyActive, onOpenSettings,
}: AgentsViewProps) {
  const toast = useToast();
  const [tab, setTab] = useState<AgentsTab>("My Agents");
  const [search, setSearch] = useState("");
  const [typeFilter, setTypeFilter] = useState<AgentTypeFilter>("all");
  const [studio, setStudio] = useState(studioRoute);
  const [studioTemplate, setStudioTemplate] = useState<AgentTemplate>();
  useEffect(() => {
    const sync = () => {
      setStudioTemplate(undefined);
      setStudio(studioRoute());
    };
    window.addEventListener("popstate", sync);
    return () => window.removeEventListener("popstate", sync);
  }, []);
  const [toggling, setToggling] = useState(false);
  const [optimisticFlags, setOptimisticFlags] = useState<
    Record<string, Partial<Pick<AgentSummary, "enabled" | "autoRouteEnabled">>>
  >({});
  const optimisticFlagsRef = useRef<
    Record<string, Partial<Pick<AgentSummary, "enabled" | "autoRouteEnabled">>>
  >({});
  const flagRevRef = useRef<Record<string, number>>({});
  const flagQueueRef = useRef<Record<string, Promise<void>>>({});
  const [deleting, setDeleting] = useState(false);
  const [reloading, setReloading] = useState(false);
  const [reindexing, setReindexing] = useState(false);
  const [refreshVersion, setRefreshVersion] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const mergedAgents = useMemo(
    () =>
      agents.map((agent) => {
        const override = optimisticFlags[agent.name];
        return override ? { ...agent, ...override } : agent;
      }),
    [agents, optimisticFlags],
  );

  const query = search.trim().toLocaleLowerCase();
  const nameQuery = query.replace(/^@/, "") || query;
  const filteredAgents = mergedAgents.filter((a) => {
    if (typeFilter !== "all" && a.archetype !== typeFilter) return false;
    if (!query) return true;
    return (
      a.name.toLocaleLowerCase().includes(nameQuery) ||
      [a.displayName ?? formatAgentDisplayName(a.name), a.description, ...a.routingTags, ...a.capabilities]
        .some((field) => field.toLocaleLowerCase().includes(query))
    );
  });

  async function reload() {
    setReloading(true);
    setError(null);
    try {
      await onRefreshAgents();
      setRefreshVersion((version) => version + 1);
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setReloading(false);
    }
  }

  async function reindex() {
    setReindexing(true);
    setError(null);
    try {
      const { vectorsAdded } = await reindexAgentRouting();
      toast.success(`Routing index updated · ${vectorsAdded} vectors added`);
      await onRefreshAgents();
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setReindexing(false);
    }
  }

  async function copy(text: string, label: string) {
    try {
      await navigator.clipboard.writeText(text);
      toast.success(`${label} copied`);
    } catch {
      toast.error(`Could not copy ${label.toLowerCase()}`);
    }
  }

  function openStudio(id: string | null, template?: AgentTemplate) {
    window.history.pushState(null, "", studioPath(id));
    setStudio({ id });
    setStudioTemplate(template);
  }

  function closeStudio() {
    window.history.replaceState(null, "", "/agents");
    setStudio(null);
    setStudioTemplate(undefined);
  }

  function saveAgentFlags(
    agent: AgentSummary,
    patch: Partial<Pick<AgentSummary, "enabled" | "autoRouteEnabled">>,
  ) {
    if (!isTauriRuntime() || deleting) return;
    const prevOverride = optimisticFlagsRef.current[agent.name];
    const currentEnabled = prevOverride?.enabled ?? agent.enabled;
    const currentAutoRoute = prevOverride?.autoRouteEnabled ?? agent.autoRouteEnabled;
    const nextFlags = {
      enabled: patch.enabled ?? currentEnabled,
      autoRouteEnabled: patch.autoRouteEnabled ?? currentAutoRoute,
    };

    const nextOverrides = {
      ...optimisticFlagsRef.current,
      [agent.name]: nextFlags,
    };
    optimisticFlagsRef.current = nextOverrides;
    setOptimisticFlags(nextOverrides);
    setError(null);

    const rev = (flagRevRef.current[agent.name] ?? 0) + 1;
    flagRevRef.current[agent.name] = rev;
    setToggling(true);

    const prevQueue = flagQueueRef.current[agent.name] ?? Promise.resolve();
    flagQueueRef.current[agent.name] = prevQueue.then(async () => {
      try {
        await saveAgent({
          name: agent.name,
          displayName: agent.displayName,
          description: agent.description,
          icon: agent.icon,
          archetype: agent.archetype,
          provider: agent.provider,
          tier: agent.tier,
          model: agent.model,
          triageModel: agent.triageModel,
          temperature: agent.temperature,
          promptEnhancerModel: agent.promptEnhancerModel,
          imageModel: agent.imageModel,
          stylePrompt: agent.stylePrompt,
          styleReferences: agent.styleReferences,
          enabled: nextFlags.enabled,
          brain: agent.brain,
          systemPrompt: agent.systemPrompt,
          category: agent.category,
          outputType: agent.outputType,
          capabilities: agent.capabilities,
          routingExamples: agent.routingExamples,
          routingTags: agent.routingTags,
          antiRoutingExamples: agent.antiRoutingExamples,
          autoRouteEnabled: nextFlags.autoRouteEnabled,
          aspectRatio: agent.aspectRatio,
          outputFormat: agent.outputFormat,
          preferredCurrency: agent.preferredCurrency,
          includeSourceReferences: agent.includeSourceReferences,
          reportUncertainty: agent.reportUncertainty,
          autonomy: agent.autonomy,
          maxToolCalls: agent.maxToolCalls,
          maxDurationMins: agent.maxDurationMins,
          executionBudgetUsd: agent.executionBudgetUsd,
          mcpServers: agent.mcpServers,
          toolPermissions: agent.toolPermissions,
          background: agent.background,
          imagesPerRun: agent.imagesPerRun,
          outputDestination: agent.outputDestination,
          referenceImagePolicy: agent.referenceImagePolicy,
          generationBudgetCap: agent.generationBudgetCap,
          referenceImages: agent.referenceImages,
          variantDefaults: agent.variantDefaults,
          referenceTransferPolicy: agent.referenceTransferPolicy,
          adapter: agent.adapter,
          executionRuntime: agent.executionRuntime,
          remoteServerId: agent.remoteServerId,
          sandboxImage: agent.sandboxImage,
          sandboxNetworkMode: agent.sandboxNetworkMode,
          projectId: agent.projectId,
          workspacePath: agent.workspacePath,
          workspaceAccess: agent.workspaceAccess,
          executablePath: agent.executablePath,
          timeoutMins: agent.timeoutMins,
          maxConcurrentRuns: agent.maxConcurrentRuns,
          sessionStrategy: agent.sessionStrategy,
        });
        if (rev === flagRevRef.current[agent.name]) {
          await onRefreshAgents();
          const cleaned = { ...optimisticFlagsRef.current };
          delete cleaned[agent.name];
          optimisticFlagsRef.current = cleaned;
          setOptimisticFlags(cleaned);
        }
      } catch (e) {
        if (rev === flagRevRef.current[agent.name]) {
          const reverted = { ...optimisticFlagsRef.current };
          if (prevOverride) {
            reverted[agent.name] = prevOverride;
          } else {
            delete reverted[agent.name];
          }
          optimisticFlagsRef.current = reverted;
          setOptimisticFlags(reverted);
        }
        toast.error(redactSecrets(String(e)));
      } finally {
        if (rev === flagRevRef.current[agent.name]) {
          setToggling(false);
        }
      }
    });
  }

  function handleToggleEnabled(agent: AgentSummary, enabled: boolean) {
    saveAgentFlags(agent, { enabled });
  }

  function handleToggleAutoRouting(agent: AgentSummary, autoRouteEnabled: boolean) {
    saveAgentFlags(agent, { autoRouteEnabled });
  }

  async function handleDelete(agent: AgentSummary) {
    if (!isTauriRuntime() || deleting || toggling) return false;
    setError(null);
    setDeleting(true);
    try {
      await deleteAgent(agent.name);
      await onRefreshAgents();
      return true;
    } catch (reason) {
      setError(redactSecrets(String(reason)));
      return false;
    } finally {
      setDeleting(false);
    }
  }

  return {
    memories, projects, onRefreshAgents, onRefreshProjects, onRefreshTelemetry,
    onChatWithAgent, sidebarOpen, onToggleSidebar, runtimeOnline, localOnlyActive, onOpenSettings, setTab, tab, search,
    setSearch, typeFilter, setTypeFilter,
    studio, studioTemplate, closeStudio, toggling, error,
    agents: mergedAgents, filteredAgents,
    openCreateStudio: () => openStudio(null),
    openEditStudio: (agent: AgentSummary) => openStudio(agent.name),
    openTemplateStudio: (template: AgentTemplate) => openStudio(null, template),
    handleToggleEnabled, handleToggleAutoRouting,
    handleDelete, deleting, reload, reloading, refreshVersion, copy,
    reindex, reindexing,
    agentCount: agents.length,
  };
}

export type AgentsModel = ReturnType<typeof useAgents>;
