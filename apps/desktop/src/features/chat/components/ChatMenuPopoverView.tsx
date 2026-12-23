import {
  ChevronRight,
  Cpu,
  EyeOff,
  History,
  SlidersHorizontal,
  SquarePen,
} from "lucide-react";
import {
  Keycap,
  Select,
  type SelectOption,
  StatusDot,
  Switch,
} from "../../../components/ui";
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
  onOpenHistory,
  onOpenAdvanced,
  onClose,
}: {
  model: ChatModel;
  onOpenHistory: () => void;
  onOpenAdvanced: () => void;
  onClose: () => void;
}) {
  const {
    temporaryChat,
    handleToggleTemporary,
    sending,
    handleNewChat,
    threads,
    selectedAgent,
    activeAgent,
    selectedModel,
    setSelectedModel,
    modelChoices,
    models,
    routing,
    localOnlyActive,
    autoRoute,
    builtinToolsEnabled,
    codingToolsEnabled,
  } = model;

  const autoModel = localOnlyActive ? routing?.localInference : models?.primary;
  const hasAdvancedOverrides =
    !autoRoute ||
    Boolean(selectedAgent) ||
    !builtinToolsEnabled ||
    (codingToolsEnabled && builtinToolsEnabled && !temporaryChat);

  const modelOptions: SelectOption[] = [
    {
      value: "",
      label: "Auto",
      description:
        autoModel && modelChoices.includes(autoModel)
          ? autoModel
          : modelChoices.length
            ? "Uses the configured default"
            : "No models configured",
      badge: localOnlyActive ? "local" : "auto",
      icon: <Cpu className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />,
    },
    ...modelChoices.map((choice) => {
      const parts = splitModelId(choice);
      return {
        value: choice,
        label: parts.label,
        description: parts.description,
        mono: true,
      };
    }),
  ];

  return (
    <div className="flex flex-col">
      <div className="space-y-0.5 p-1.5">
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
              <span className="font-mono text-[11px] tabular-nums">
                {threads.length}
              </span>
            )}
            <ChevronRight className="h-3.5 w-3.5" strokeWidth={1.75} />
          </span>
        </button>
      </div>

      <div className="space-y-0.5 border-t border-border-subtle p-1.5">
        <div
          title="Switching starts a new chat. In Temporary Chat, history and local writes are disabled."
          className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-2"
        >
          <span className="flex min-w-0 items-center gap-2 text-xs font-medium text-primary">
            <EyeOff className="h-4 w-4 shrink-0 text-muted" strokeWidth={1.75} />
            <span className="truncate">Temporary Chat</span>
            {temporaryChat && (
              <StatusDot tone="amber" className="shrink-0" />
            )}
          </span>
          <Switch
            checked={temporaryChat}
            onChange={handleToggleTemporary}
            disabled={sending}
            label="Temporary Chat"
            hideLabel
          />
        </div>

        <div className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5">
          <span className="shrink-0 text-xs font-medium text-muted">Model</span>
          <Select
            id="chat-model-select"
            ariaLabel="Select Model"
            size="sm"
            align="right"
            value={selectedModel}
            disabled={sending || Boolean(activeAgent)}
            title={
              activeAgent
                ? "Agent configuration controls its own model"
                : "Override model for General Chat"
            }
            onChange={setSelectedModel}
            options={modelOptions}
            className="w-[156px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface-elevated/60"
          />
        </div>
      </div>

      <div className="border-t border-border-subtle p-1.5">
        <button
          type="button"
          onClick={onOpenAdvanced}
          className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated"
        >
          <span className="flex items-center gap-2">
            <SlidersHorizontal
              className="h-4 w-4 text-secondary"
              strokeWidth={1.75}
            />
            <span>Advanced</span>
          </span>
          <span className="flex items-center gap-1.5 text-muted">
            {hasAdvancedOverrides && <StatusDot tone="mint" />}
            <ChevronRight className="h-3.5 w-3.5" strokeWidth={1.75} />
          </span>
        </button>
      </div>
    </div>
  );
}
