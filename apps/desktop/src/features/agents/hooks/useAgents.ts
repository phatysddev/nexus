import { useState } from "react";
import { type AgentArchetype, type AgentSummary } from "../../../types";
import { useToast } from "../../../app/ToastProvider";
import { redactSecrets } from "../../../lib/redact";
import { formatAgentDisplayName } from "../../chat/chat";
import { type AgentsViewProps, type AgentsTab, type AgentTypeFilter } from "../agents";
import { deleteAgent, isTauriRuntime, reindexAgentRouting, saveAgent } from "../api";
import type { AgentTemplate, AgentTemplateDraft } from "../templates";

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
  const [wizardMode, setWizardMode] = useState<
    | { kind: "choose" }
    | { kind: AgentArchetype; agent: AgentSummary | null; templateDraft?: AgentTemplateDraft }
    | null
  >(null);
  const [toggling, setToggling] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [reloading, setReloading] = useState(false);
  const [reindexing, setReindexing] = useState(false);
  const [refreshVersion, setRefreshVersion] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const query = search.trim().toLocaleLowerCase();
  const nameQuery = query.replace(/^@/, "") || query;
  const filteredAgents = agents.filter((a) => {
    if (typeFilter !== "all" && a.archetype !== typeFilter) return false;
    if (!query) return true;
    return (
      a.name.toLocaleLowerCase().includes(nameQuery) ||
      [formatAgentDisplayName(a.name), a.description, ...a.routingTags, ...a.capabilities]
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

  function openCreateWizard() {
    setWizardMode({ kind: "choose" });
  }

  function openTemplateWizard(template: AgentTemplate) {
    const takenNames = new Set(agents.map((agent) => agent.name));
    let name = template.id;
    for (let suffix = 2; takenNames.has(name); suffix += 1) {
      name = `${template.id}-${suffix}`;
    }
    setWizardMode({
      kind: template.archetype,
      agent: null,
      templateDraft: { ...template.preset, name, icon: template.icon, description: template.description },
    });
  }

  function openEditWizard(agent: AgentSummary) {
    if (agent.archetype === "generative" || Boolean(agent.imageModel)) {
      setWizardMode({ kind: "generative", agent });
    } else if (agent.archetype === "external" || Boolean(agent.adapter)) {
      setWizardMode({ kind: "external", agent });
    } else {
      setWizardMode({ kind: "native", agent });
    }
  }

  function closeWizard() {
    setWizardMode(null);
  }

  async function saveAgentFlags(agent: AgentSummary, flags: Pick<AgentSummary, "enabled" | "autoRouteEnabled">) {
    if (!isTauriRuntime() || toggling || deleting) return;
    setError(null);
    setToggling(true);
    try {
      await saveAgent({
        name: agent.name,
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
        enabled: flags.enabled,
        brain: agent.brain,
        systemPrompt: agent.systemPrompt,
        category: agent.category,
        outputType: agent.outputType,
        capabilities: agent.capabilities,
        routingExamples: agent.routingExamples,
        routingTags: agent.routingTags,
        antiRoutingExamples: agent.antiRoutingExamples,
        autoRouteEnabled: flags.autoRouteEnabled,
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
      await onRefreshAgents();
    } catch (e) {
      setError(redactSecrets(String(e)));
    } finally {
      setToggling(false);
    }
  }

  function handleToggleEnabled(agent: AgentSummary, enabled: boolean) {
    return saveAgentFlags(agent, { enabled, autoRouteEnabled: agent.autoRouteEnabled });
  }

  function handleToggleAutoRouting(agent: AgentSummary, autoRouteEnabled: boolean) {
    return saveAgentFlags(agent, { enabled: agent.enabled, autoRouteEnabled });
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
    setWizardMode, wizardMode, toggling, error,
    agents, filteredAgents, openCreateWizard, openEditWizard,
    closeWizard, openTemplateWizard, handleToggleEnabled, handleToggleAutoRouting,
    handleDelete, deleting, reload, reloading, refreshVersion, copy,
    reindex, reindexing,
    agentCount: agents.length,
  };
}

export type AgentsModel = ReturnType<typeof useAgents>;
