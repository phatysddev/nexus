import { useState } from "react";
import { type AgentArchetype, type AgentSummary } from "../../../types";
import { type AgentsViewProps, TABS } from "../agents";
import { isTauriRuntime, saveAgent } from "../api";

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
  const [tab, setTab] = useState<(typeof TABS)[number]>("My Agents");
  const [search, setSearch] = useState("");
  const [typeFilter, setTypeFilter] = useState<"all" | AgentArchetype>("all");
  const [selectedName, setSelectedName] = useState<string | null>(
    () => agents[0]?.name ?? null,
  );
  const [wizardMode, setWizardMode] = useState<
    | { kind: "choose" }
    | { kind: "native"; agent: AgentSummary | null }
    | { kind: "external"; agent: AgentSummary | null }
    | { kind: "generative"; agent: AgentSummary | null }
    | null
  >(null);
  const [toggling, setToggling] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const activeSelection =
    agents.find((a) => a.name === selectedName) ?? agents[0] ?? null;

  const filteredAgents = agents.filter((a) => {
    if (typeFilter !== "all" && a.archetype !== typeFilter) return false;
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return (
      a.name.toLowerCase().includes(q) ||
      a.description.toLowerCase().includes(q)
    );
  });

  function openCreateWizard() {
    setWizardMode({ kind: "choose" });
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
        adapter: agent.adapter,
        executionRuntime: agent.executionRuntime,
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
      setError(String(e));
    } finally {
      setToggling(false);
    }
  }

  return {
    memories, projects, onRefreshAgents, onRefreshProjects, onRefreshTelemetry,
    onChatWithAgent, onWizardModeChange, setTab, tab, search,
    setSearch, typeFilter, setTypeFilter, setSelectedName,
    setWizardMode, wizardMode, toggling, error,
    activeSelection, filteredAgents, openCreateWizard, openEditWizard,
    closeWizard, handleToggleEnabled,
  };
}

export type AgentsModel = ReturnType<typeof useAgents>;
