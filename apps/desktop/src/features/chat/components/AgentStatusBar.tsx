import { ImageIcon, RotateCcw } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import { type ChatModel } from "../hooks/useChat";

export function AgentStatusBar({ model }: { model: ChatModel }) {
  const {
    models, temporaryChat, messages, selectedModel,
    sending, activeAgent, headerImageModel, handleNewChat,
  } = model;
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle bg-sidebar/60 px-6 py-2.5">
      <div className="flex min-w-0 items-center gap-2.5">
        <StatusPill
          tone={activeAgent ? "mint" : "neutral"}
          dot
          label={activeAgent ? `@${activeAgent.name}` : "General Chat"}
        />
        {activeAgent && (
          <span className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 text-[11px] font-medium capitalize text-secondary">
            {activeAgent.archetype}
          </span>
        )}
        {headerImageModel && (
          <span className="inline-flex items-center gap-1 rounded-full bg-mint-bg px-2 py-0.5 font-mono text-[11px] font-medium text-mint">
            <ImageIcon className="h-3 w-3" strokeWidth={1.75} />
            {headerImageModel}
          </span>
        )}
        <span className="hidden truncate text-xs text-muted sm:inline">
          {activeAgent
            ? activeAgent.description
            : `Routing via ${selectedModel || models?.primary || "primary tier"}`}
        </span>
      </div>

      <div className="flex items-center gap-2">
        {temporaryChat && (
          <StatusPill tone="amber" dot label="Temporary · Memory off" />
        )}
        {messages.length > 0 && (
          <button
            type="button"
            onClick={handleNewChat}
            disabled={sending}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-2.5 py-1 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
          >
            <RotateCcw className="h-3.5 w-3.5" strokeWidth={1.75} />
            New Chat
          </button>
        )}
      </div>
    </div>
  );
}
