import { useState } from "react";
import {
  Bot,
  Edit3,
  ImageIcon,
  MessageSquare,
  Plus,
  RefreshCw,
  Search,
  Terminal,
} from "lucide-react";
import {
  type AgentArchetype,
  type AgentSummary,
  type MemoryEntry,
  isTauriRuntime,
  saveAgent,
} from "../lib/nexus";
import { InspectorPanel, StatusPill, ToggleSwitch } from "../components/ui";
import { CreateGenerativeAgentWizard } from "./CreateGenerativeAgentWizard";

interface AgentsViewProps {
  agents: AgentSummary[];
  memories: MemoryEntry[];
  onRefreshAgents: () => Promise<void>;
  onRefreshTelemetry?: () => Promise<void>;
  onChatWithAgent: (name: string) => void;
  onWizardModeChange: (label: string | null) => void;
}

const TABS = ["My Agents", "Runs", "Activity"] as const;

export function AgentsView({
  agents,
  memories,
  onRefreshAgents,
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
  const [wizardAgent, setWizardAgent] = useState<AgentSummary | null | undefined>(
    undefined,
  );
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
    setWizardAgent(null);
    onWizardModeChange("Create agent");
  }

  function openEditWizard(agent: AgentSummary) {
    setWizardAgent(agent);
    onWizardModeChange(`Edit @${agent.name}`);
  }

  function closeWizard() {
    setWizardAgent(undefined);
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
        tier: agent.tier,
        model: agent.model,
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
        background: agent.background,
        imagesPerRun: agent.imagesPerRun,
        outputDestination: agent.outputDestination,
        referenceImagePolicy: agent.referenceImagePolicy,
        generationBudgetCap: agent.generationBudgetCap,
      });
      await onRefreshAgents();
    } catch (e) {
      setError(String(e));
    } finally {
      setToggling(false);
    }
  }

  if (wizardAgent !== undefined) {
    return (
      <CreateGenerativeAgentWizard
        initialAgent={wizardAgent}
        memories={memories}
        onCancel={closeWizard}
        onAfterTest={onRefreshTelemetry}
        onSaved={async (saved) => {
          await onRefreshAgents();
          setSelectedName(saved.name);
          closeWizard();
        }}
      />
    );
  }

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* Center List */}
      <div className="flex min-w-0 flex-1 flex-col overflow-y-auto px-6 py-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Agents
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              File-based agent registry in{" "}
              <code className="font-mono text-primary">
                ~/.config/nexus/agents/*.md
              </code>
            </p>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void onRefreshAgents()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
            >
              <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
              Reload
            </button>
            <button
              type="button"
              onClick={openCreateWizard}
              className="inline-flex items-center gap-1.5 rounded-lg bg-mint px-3.5 py-2 text-[13px] font-semibold text-mint-text transition-opacity hover:opacity-90"
            >
              <Plus className="h-4 w-4" strokeWidth={1.75} />
              <span>Create agent</span>
            </button>
          </div>
        </div>

        {error && (
          <div className="mt-4 rounded-lg border border-danger/30 bg-danger-bg px-3.5 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        {/* Tabs & Filters */}
        <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle pb-3">
          <div className="flex items-center gap-1">
            {TABS.map((t) => (
              <button
                key={t}
                type="button"
                onClick={() => setTab(t)}
                className={`rounded-lg px-3 py-1.5 text-[13px] font-medium transition-colors ${
                  tab === t
                    ? "bg-mint-bg text-primary"
                    : "text-secondary hover:bg-surface-elevated hover:text-primary"
                }`}
              >
                {t}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-2">
            <select
              aria-label="Filter by archetype"
              value={typeFilter}
              onChange={(e) =>
                setTypeFilter(e.target.value as "all" | AgentArchetype)
              }
              className="rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 text-xs text-secondary outline-none focus:border-border-strong"
            >
              <option value="all">All types</option>
              <option value="generative">Generative</option>
              <option value="native">Native</option>
              <option value="external">External</option>
            </select>

            <div className="flex items-center gap-2 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 focus-within:border-border-strong">
              <Search className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search agents..."
                className="w-40 bg-transparent text-[13px] text-primary placeholder:text-muted focus:outline-none"
              />
            </div>
          </div>
        </div>

        {/* Content */}
        {tab !== "My Agents" ? (
          <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
            <p className="text-sm font-medium text-primary">{tab}</p>
            <p className="mt-1 text-[13px] text-secondary">
              Execution run history and live timeline telemetry expand in
              Milestones 2–3.
            </p>
          </div>
        ) : filteredAgents.length === 0 ? (
          <div className="mt-5 rounded-xl border border-border-subtle bg-surface p-6 text-center">
            <Bot className="mx-auto h-6 w-6 text-muted" strokeWidth={1.75} />
            <p className="mt-3 text-sm font-medium text-primary">
              No matching agents
            </p>
            <p className="mt-1 text-[13px] text-secondary">
              Create a Generative Agent with the 4-step wizard or reload your
              agents directory.
            </p>
          </div>
        ) : (
          <div className="mt-4 divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-surface">
            {filteredAgents.map((agent) => {
              const selected = activeSelection?.name === agent.name;
              const Icon =
                agent.archetype === "generative"
                  ? ImageIcon
                  : agent.archetype === "external"
                    ? Terminal
                    : Bot;

              return (
                <button
                  key={agent.name}
                  type="button"
                  onClick={() => setSelectedName(agent.name)}
                  className={`flex w-full items-center justify-between gap-4 border-l-2 px-4 py-3.5 text-left transition-colors ${
                    selected
                      ? "border-l-mint bg-surface-elevated"
                      : "border-l-transparent hover:bg-surface-elevated/60"
                  }`}
                >
                  <div className="flex min-w-0 items-center gap-3">
                    <div
                      className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border ${
                        selected
                          ? "border-mint/40 bg-mint-bg text-mint"
                          : "border-border-subtle bg-canvas text-secondary"
                      }`}
                    >
                      <Icon className="h-4 w-4" strokeWidth={1.75} />
                    </div>
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="truncate font-mono text-[13px] font-medium text-primary">
                          @{agent.name}
                        </span>
                        <span className="rounded-full border border-border-subtle bg-canvas px-2 py-0.5 text-[11px] capitalize text-secondary">
                          {agent.archetype}
                        </span>
                      </div>
                      <p className="mt-0.5 truncate text-xs text-secondary">
                        {agent.description || "No description"}
                      </p>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    {agent.imageModel && (
                      <span className="hidden font-mono text-[11px] text-muted sm:inline">
                        {agent.imageModel}
                      </span>
                    )}
                    <StatusPill
                      tone={agent.enabled ? "mint" : "neutral"}
                      dot
                      label={agent.enabled ? "Enabled" : "Disabled"}
                    />
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </div>

      {/* Right Inspector */}
      <InspectorPanel
        title={activeSelection ? `@${activeSelection.name}` : "Agent Inspector"}
        subtitle={
          activeSelection
            ? `${activeSelection.archetype} agent`
            : "Select an agent"
        }
        headerActions={
          activeSelection && (
            <ToggleSwitch
              checked={activeSelection.enabled}
              disabled={toggling}
              label="Toggle agent enabled"
              onChange={(next) => void handleToggleEnabled(activeSelection, next)}
              className="[&>span:last-child]:sr-only"
            />
          )
        }
        footer={
          activeSelection && (
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => onChatWithAgent(activeSelection.name)}
                className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-mint px-3 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90"
              >
                <MessageSquare className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Test in Chat</span>
              </button>
              <button
                type="button"
                onClick={() => openEditWizard(activeSelection)}
                className="inline-flex items-center justify-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated"
              >
                <Edit3 className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Edit</span>
              </button>
            </div>
          )
        }
      >
        {!activeSelection ? (
          <p className="text-[13px] text-secondary">
            Select an agent row to inspect its configuration, Brain context, and
            system prompt.
          </p>
        ) : (
          <div className="space-y-5 text-[13px]">
            <p className="leading-relaxed text-secondary">
              {activeSelection.description || "No description provided."}
            </p>

            <dl className="space-y-2.5 rounded-xl border border-border-subtle bg-canvas p-3.5 text-xs">
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Type</dt>
                <dd className="capitalize text-primary">
                  {activeSelection.archetype}
                </dd>
              </div>
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Tier</dt>
                <dd className="font-mono text-primary">
                  {activeSelection.tier ?? "primary"}
                </dd>
              </div>
              {activeSelection.promptEnhancerModel && (
                <div className="flex items-center justify-between gap-2">
                  <dt className="text-muted">Enhancer</dt>
                  <dd className="truncate font-mono text-primary">
                    {activeSelection.promptEnhancerModel}
                  </dd>
                </div>
              )}
              {(activeSelection.imageModel || activeSelection.model) && (
                <div className="flex items-center justify-between gap-2">
                  <dt className="text-muted">Model</dt>
                  <dd className="truncate font-mono text-mint">
                    {activeSelection.imageModel ?? activeSelection.model}
                  </dd>
                </div>
              )}
            </dl>

            <div>
              <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">
                Brain Context
              </div>
              {activeSelection.brain.length === 0 ? (
                <p className="text-xs text-muted">No attached Brain docs.</p>
              ) : (
                <div className="flex flex-wrap gap-1.5">
                  {activeSelection.brain.map((doc) => (
                    <span
                      key={doc}
                      className="rounded-full border border-border-subtle bg-canvas px-2.5 py-0.5 font-mono text-[11px] text-secondary"
                    >
                      {doc}
                    </span>
                  ))}
                </div>
              )}
            </div>

            {activeSelection.stylePrompt && (
              <div>
                <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
                  Style Prompt
                </div>
                <p className="rounded-lg border border-border-subtle bg-canvas p-3 text-xs leading-relaxed text-secondary">
                  {activeSelection.stylePrompt}
                </p>
              </div>
            )}

            <div>
              <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
                System Prompt
              </div>
              <pre className="max-h-44 overflow-y-auto whitespace-pre-wrap rounded-lg border border-border-subtle bg-canvas p-3 font-mono text-[11px] leading-relaxed text-secondary">
                {activeSelection.systemPrompt || "(empty)"}
              </pre>
            </div>

            <div className="truncate font-mono text-[11px] text-muted">
              {activeSelection.sourcePath}
            </div>
          </div>
        )}
      </InspectorPanel>
    </div>
  );
}
