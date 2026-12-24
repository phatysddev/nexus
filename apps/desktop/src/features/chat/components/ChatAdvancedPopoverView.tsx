import { ArrowLeft, Bot, Sparkles } from "lucide-react";
import {
  ControlRow,
  Select,
  type SelectOption,
  StatusDot,
  Switch,
} from "../../../components/ui";
import { formatAgentDisplayName, type ChatViewProps } from "../chat";
import type { ChatModel } from "../hooks/useChat";

export function ChatAdvancedPopoverView({
  model,
  runtimeOnline,
  onBack,
  onOpenSettings,
  onClose,
}: {
  model: ChatModel;
  runtimeOnline: boolean;
  onBack: () => void;
  onOpenSettings: ChatViewProps["onOpenSettings"];
  onClose: () => void;
}) {
  const {
    temporaryChat,
    sending,
    selectedAgent,
    onSelectAgent,
    enabledAgents,
    activeAgent,
    selectedModel,
    modelChoices,
    models,
    routing,
    localOnlyActive,
    headerImageModel,
    autoRoute,
    setAutoRoute,
    builtinToolsEnabled,
    handleToggleBuiltinTools,
    codingToolsEnabled,
    handleToggleCodingTools,
  } = model;

  const autoModel = localOnlyActive ? routing?.localInference : models?.primary;
  const resolvedModel = activeAgent
    ? headerImageModel ?? activeAgent.model ?? autoModel ?? "Auto"
    : selectedModel || (autoModel && modelChoices.includes(autoModel) ? autoModel : "Auto");
  const archetypeLabel = activeAgent?.archetype ?? "General";
  const routeSummary = `Route · ${resolvedModel} · ${archetypeLabel}`;

  const agentOptions: SelectOption[] = [
    {
      value: "",
      label: "Auto (Smart routing)",
      description: "Route by prompt intent",
      icon: (
        <Sparkles
          aria-hidden="true"
          className="h-3.5 w-3.5 text-mint"
          strokeWidth={1.75}
        />
      ),
    },
    ...enabledAgents.map((agent) => ({
      value: agent.name,
      label: agent.displayName?.trim() || formatAgentDisplayName(agent.name),
      description: agent.archetype,
      dot: "mint" as const,
      icon: <Bot aria-hidden="true" className="h-3.5 w-3.5" strokeWidth={1.75} />,
    })),
  ];

  return (
    <div className="flex min-h-0 flex-col">
      <div className="flex items-center border-b border-border-subtle px-2 py-2">
        <button
          type="button"
          onClick={onBack}
          className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-xs font-medium text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
        >
          <ArrowLeft className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>Advanced</span>
        </button>
      </div>

      <div className="space-y-3 overflow-y-auto p-3">
        <div className="space-y-2">
          <ControlRow compact label="Auto-route agents">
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

          <ControlRow compact label="Built-in tools">
            <Switch
              checked={builtinToolsEnabled}
              onChange={(next) => void handleToggleBuiltinTools(next)}
              disabled={sending}
              label="Built-in tools"
              hideLabel
            />
          </ControlRow>

          <ControlRow
            compact
            label="Coding tools"
            description="Approval required"
          >
            <Switch
              checked={codingToolsEnabled && builtinToolsEnabled && !temporaryChat}
              onChange={(next) => void handleToggleCodingTools(next)}
              disabled={sending || !builtinToolsEnabled || temporaryChat}
              label="Coding tools"
              hideLabel
            />
          </ControlRow>
        </div>

        <div className="space-y-1.5 border-t border-border-subtle pt-3">
          <label
            htmlFor="chat-agent-select"
            className="block text-[11px] font-medium text-secondary"
          >
            Agent
          </label>
          <Select
            id="chat-agent-select"
            ariaLabel="Agent override"
            size="sm"
            value={activeAgent?.name ?? ""}
            disabled={sending}
            onChange={(name) => {
              setAutoRoute(!name);
              onSelectAgent(name || null);
            }}
            options={agentOptions}
          />
        </div>
      </div>

      <div className="space-y-1.5 border-t border-border-subtle bg-surface-recessed px-3 py-2.5">
        <div
          className="truncate font-mono text-[11.5px] text-secondary"
          title={routeSummary}
        >
          {routeSummary}
        </div>
        <div className="flex items-center justify-between gap-2 text-[11px]">
          <span className="flex min-w-0 items-center gap-1.5 text-muted">
            <StatusDot
              tone={runtimeOnline ? "mint" : "danger"}
              className="shrink-0"
            />
            <span className="truncate">
              Local Runtime · {localOnlyActive ? "Local-only" : "Cloud + Local"}
            </span>
          </span>
          <span className="flex shrink-0 items-center gap-2.5">
            <button
              type="button"
              onClick={() => {
                onOpenSettings("models");
                onClose();
              }}
              className="font-medium text-secondary transition-colors hover:text-primary"
            >
              Models
            </button>
            <button
              type="button"
              onClick={() => {
                onOpenSettings("privacy");
                onClose();
              }}
              className="font-medium text-secondary transition-colors hover:text-primary"
            >
              Privacy
            </button>
          </span>
        </div>
      </div>
    </div>
  );
}
