import {
  Bot,
  ChevronRight,
  Cpu,
  History,
  Shield,
  SlidersHorizontal,
  Sparkles,
  SquarePen,
} from "lucide-react";
import {
  ControlRow,
  Keycap,
  Select,
  type SelectOption,
  Switch,
} from "../../../components/ui";
import type { ChatViewProps } from "../chat";
import type { ChatModel } from "../hooks/useChat";

function splitModelId(id: string): { label: string; description?: string } {
  const slash = id.indexOf("/");
  if (slash > 0 && slash < id.length - 1) {
    return { label: id.slice(slash + 1), description: id };
  }
  return { label: id };
}

export function ChatMenuPopoverView({
  model,
  runtimeOnline,
  onOpenHistory,
  onOpenSettings,
  onClose,
}: {
  model: ChatModel;
  runtimeOnline: boolean;
  onOpenHistory: () => void;
  onOpenSettings: ChatViewProps["onOpenSettings"];
  onClose: () => void;
}) {
  const {
    temporaryChat,
    handleToggleTemporary,
    sending,
    handleNewChat,
    threads,
    selectedAgent,
    onSelectAgent,
    enabledAgents,
    activeAgent,
    selectedModel,
    setSelectedModel,
    modelChoices,
    models,
    routing,
    localOnlyActive,
    headerImageModel,
    autoRoute,
    setAutoRoute,
    builtinToolsEnabled,
    builtinToolsSaving,
    handleToggleBuiltinTools,
    codingToolsEnabled,
    handleToggleCodingTools,
  } = model;

  const autoModel = localOnlyActive
    ? routing?.localInference
    : models?.primary;
  const resolvedModel = activeAgent
    ? headerImageModel ?? activeAgent.model ?? autoModel
    : selectedModel || (autoModel && modelChoices.includes(autoModel) ? autoModel : "Auto");

  const agentOptions: SelectOption[] = [
    {
      value: "",
      label: "Auto (Smart routing)",
      description: "Route by prompt intent",
      icon: <Sparkles className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />,
    },
    ...enabledAgents.map((agent) => ({
      value: agent.name,
      label: agent.name,
      description: agent.archetype,
      dot: "mint" as const,
      icon: <Bot className="h-3.5 w-3.5" strokeWidth={1.75} />,
    })),
  ];

  const modelOptions: SelectOption[] = [
    {
      value: "",
      label: "Auto",
      description: autoModel && modelChoices.includes(autoModel) ? autoModel :
        modelChoices.length ? "Uses the configured default" : "No models configured",
      badge: localOnlyActive ? "local" : "auto",
      icon: <Cpu className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />,
    },
    ...modelChoices.map((choice) => {
      const parts = splitModelId(choice);
      return { value: choice, label: parts.label, description: parts.description, mono: true };
    }),
  ];

  return (
    <>
      {/* Zone 1: Conversations */}
      <div className="space-y-0.5 border-b border-border-subtle p-2">
        <button
          type="button"
          disabled={sending}
          onClick={() => {
            handleNewChat();
            onClose();
          }}
          className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
        >
          <span className="flex items-center gap-2">
            <SquarePen className="h-4 w-4 text-mint" strokeWidth={1.75} />
            <span>New conversation</span>
          </span>
          <Keycap>⌘N</Keycap>
        </button>

        <button
          type="button"
          onClick={onOpenHistory}
          className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated"
        >
          <span className="flex items-center gap-2">
            <History className="h-4 w-4 text-secondary" strokeWidth={1.75} />
            <span>History</span>
          </span>
          <span className="flex items-center gap-1.5 text-muted">
            {threads.length > 0 && (
              <span className="font-mono text-[11px] tabular-nums">{threads.length}</span>
            )}
            <ChevronRight className="h-3.5 w-3.5" strokeWidth={1.75} />
          </span>
        </button>
      </div>

      {/* Zone 2: Session & Routing */}
      <div className="space-y-3.5 overflow-y-auto p-3.5">
        <div className="px-0.5 text-[10.5px] font-semibold uppercase tracking-[0.08em] text-muted">
          Session &amp; Routing
        </div>

        <div className="space-y-2.5">
          <ControlRow
            compact
            label="Temporary Chat"
            description="Starts a new chat; memory and history off"
            indicator={
              temporaryChat ? (
                <span aria-hidden="true" className="h-1.5 w-1.5 shrink-0 rounded-full bg-amber" />
              ) : undefined
            }
          >
            <Switch
              checked={temporaryChat}
              onChange={handleToggleTemporary}
              disabled={sending}
              label="Temporary Chat"
              hideLabel
            />
          </ControlRow>

          <ControlRow
            compact
            label="Auto-route agents"
            description="Select best agent automatically"
          >
            <Switch
              checked={autoRoute}
              onChange={(next) => {
                setAutoRoute(next);
                if (next && selectedAgent) onSelectAgent(null);
              }}
              disabled={sending}
              label="Auto-route agents"
              hideLabel
            />
          </ControlRow>

          <ControlRow
            compact
            label="Built-in tools"
            description="Brain, tasks, projects & status in General Chat"
          >
            <Switch
              checked={builtinToolsEnabled}
              onChange={(next) => void handleToggleBuiltinTools(next)}
              disabled={sending || builtinToolsSaving}
              label="Built-in tools"
              hideLabel
            />
          </ControlRow>

          <ControlRow compact label="Coding tools (write & run)" description="Approval required">
            <Switch
              checked={codingToolsEnabled && builtinToolsEnabled && !temporaryChat}
              onChange={(next) => void handleToggleCodingTools(next)}
              disabled={sending || builtinToolsSaving || !builtinToolsEnabled || temporaryChat}
              label="Coding tools (write & run)"
              hideLabel
            />
          </ControlRow>
        </div>

        <div className="space-y-2.5 border-t border-border-subtle pt-3">
          {!autoRoute && (
            <div className="space-y-1">
              <label htmlFor="chat-agent-select" className="block text-[11px] font-medium text-secondary">
                Agent
              </label>
              <Select
                id="chat-agent-select"
                ariaLabel="Select Agent"
                size="sm"
                value={selectedAgent ?? ""}
                disabled={sending}
                onChange={(val) => onSelectAgent(val || null)}
                options={agentOptions}
              />
            </div>
          )}

          <div className="space-y-1">
            <label htmlFor="chat-model-select" className="block text-[11px] font-medium text-secondary">
              Model
            </label>
            <Select
              id="chat-model-select"
              ariaLabel="Select Model"
              size="sm"
              value={selectedModel}
              disabled={sending || Boolean(activeAgent)}
              title={
                activeAgent
                  ? "Agent configuration controls its own model"
                  : "Override model for General Chat"
              }
              onChange={setSelectedModel}
              options={modelOptions}
            />
          </div>
        </div>

        <div className="min-w-0 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 py-2">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[10px] font-semibold uppercase tracking-[0.06em] text-muted">
              Active route
            </span>
            <span className="rounded bg-surface-elevated px-1.5 py-0.5 text-[10px] capitalize text-secondary">
              {activeAgent?.archetype ?? "General"}
            </span>
          </div>
          <div
            className="mt-1 truncate text-xs font-medium text-primary"
            title={`${activeAgent?.name ?? "Default / Auto"} · ${activeAgent?.archetype ?? "General"}`}
          >
            {activeAgent?.name ?? "Default / Auto"}
          </div>
          <div className="mt-0.5 truncate font-mono text-[10.5px] text-muted" title={resolvedModel ?? undefined}>
            {resolvedModel}
          </div>
        </div>
      </div>

      {/* Zone 3: Recessed Runtime Footer */}
      <div className="space-y-2.5 border-t border-border-subtle bg-surface-recessed px-3.5 py-3">
        <div className="flex items-center justify-between gap-2 text-[11px]">
          <span className="flex min-w-0 items-center gap-2 text-secondary">
            <span
              className={`h-2 w-2 shrink-0 rounded-full ${
                runtimeOnline ? "nexus-orb-glow bg-mint" : "bg-danger"
              }`}
            />
            <span className="truncate font-medium text-primary">
              Local Runtime · {runtimeOnline ? "Running" : "Offline"}
            </span>
          </span>
          <span
            className={`shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-medium ${
              localOnlyActive
                ? "border-mint/30 bg-mint-bg text-mint"
                : "border-border-subtle bg-surface text-secondary"
            }`}
          >
            {localOnlyActive ? "Local-only" : "Cloud + Local"}
          </span>
        </div>

        <div className="flex gap-2">
          <button
            type="button"
            onClick={() => {
              onOpenSettings("models");
              onClose();
            }}
            className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-subtle bg-surface/60 px-2.5 py-1.5 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:bg-surface-elevated hover:text-primary"
          >
            <SlidersHorizontal className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Models</span>
          </button>
          <button
            type="button"
            onClick={() => {
              onOpenSettings("privacy");
              onClose();
            }}
            className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-subtle bg-surface/60 px-2.5 py-1.5 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:bg-surface-elevated hover:text-primary"
          >
            <Shield className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Privacy</span>
          </button>
        </div>
      </div>
    </>
  );
}
