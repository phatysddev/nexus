import { useState } from "react";
import { type AgentArchetype, type AgentSummary } from "../../../types";
import { useToast } from "../../../app/ToastProvider";
import { redactSecrets } from "../../../lib/redact";
import { formatAgentDisplayName } from "../../chat/chat";
import { type AgentsViewProps, TABS } from "../agents";
import { deleteAgent, isTauriRuntime, saveAgent } from "../api";
import type { AgentTemplate, AgentTemplateDraft } from "../templates";

export function useAgents({
  agents,
  memories,
  projects,
  onRefreshAgents,
  onRefreshProjects,
  onRefreshTelemetry,
  onChatWithAgent,
  onWizardModeChange,
}: AgentsViewProps) {
  const toast = useToast();
  const [tab, setTab] = useState<(typeof TABS)[number]>("My Agents");
  const [search, setSearch] = useState("");
  const [typeFilter, setTypeFilter] = useState<"all" | AgentArchetype>("all");
  const [selectedName, setSelectedName] = useState<string | null>(
    () => agents[0]?.name ?? null,
  );
  const [wizardMode, setWizardMode] = useState<
    | { kind: "choose" }
    | { kind: AgentArchetype; agent: AgentSummary | null; templateDraft?: AgentTemplateDraft }
    | null
  >(null);
  const [toggling, setToggling] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [reloading, setReloading] = useState(false);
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
  const selectionPool = tab === "My Agents" ? filteredAgents : agents;
  const activeSelection =
    selectionPool.find((agent) => agent.name === selectedName) ?? selectionPool[0] ?? null;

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
    onWizardModeChange("Create agent");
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
    onWizardModeChange("Create agent");
  }

  function openEditWizard(agent: AgentSummary) {
    if (agent.archetype === "generative" || Boolean(agent.imageModel)) {
      setWizardMode({ kind: "generative", agent });
    } else if (agent.archetype === "external" || Boolean(agent.adapter)) {
      setWizardMode({ kind: "external", agent });
    } else {
      setWizardMode({ kind: "native", agent });
    }
    onWizardModeChange(`Edit @${agent.name}`);
  }

  function closeWizard() {
    setWizardMode(null);
    onWizardModeChange(null);
  }

  async function handleToggleEnabled(agent: AgentSummary, next: boolean) {
    if (!isTauriRuntime()) return;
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
        enabled: next,
        brain: agent.brain,
        systemPrompt: agent.systemPrompt,
        category: agent.category,
        outputType: agent.outputType,
        capabilities: agent.capabilities,
        routingExamples: agent.routingExamples,
        routingTags: agent.routingTags,
        antiRoutingExamples: agent.antiRoutingExamples,
        autoRouteEnabled: agent.autoRouteEnabled,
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
    onChatWithAgent, onWizardModeChange, setTab, tab, search,
    setSearch, typeFilter, setTypeFilter, setSelectedName,
    setWizardMode, wizardMode, toggling, error,
    activeSelection, filteredAgents, openCreateWizard, openEditWizard,
    closeWizard, openTemplateWizard, handleToggleEnabled, handleDelete, deleting, reload, reloading, refreshVersion, copy,
    agentCount: agents.length,
    activeCount: agents.filter((agent) => agent.enabled).length,
  };
}

export type AgentsModel = ReturnType<typeof useAgents>;
