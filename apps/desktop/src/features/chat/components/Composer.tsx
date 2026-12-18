import { ArrowUp, AtSign, ChevronDown, Lock, Paperclip } from "lucide-react";
import { type ChatModel } from "../hooks/useChat";

export function Composer({ model }: { model: ChatModel }) {
  const {
    selectedAgent, onSelectAgent, models, routing, localOnlyActive, setDraft,
    draft, selectedModel, setSelectedModel, sending,
    activeAgent, enabledAgents, modelChoices, submitPrompt,
    handleKeyDown,
  } = model;
  return (
    <div className="border-t border-border-subtle bg-canvas px-6 py-4">
      <div className="mx-auto max-w-3xl rounded-xl border border-border-subtle bg-surface p-3 focus-within:border-border-strong">
        <textarea
          rows={2}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={handleKeyDown}
          disabled={sending}
          placeholder={
            activeAgent
              ? `Message @${activeAgent.name}…`
              : "Ask NEXUS anything..."
          }
          className="max-h-40 min-h-[44px] w-full resize-none bg-transparent px-1.5 py-1 text-[13px] text-primary placeholder:text-muted focus:outline-none disabled:opacity-60"
        />

        <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-2.5">
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              title="Attachments (coming soon)"
              className="inline-flex h-8 w-8 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-secondary transition-colors hover:border-border-strong hover:text-primary"
            >
              <Paperclip className="h-4 w-4" strokeWidth={1.75} />
            </button>

            {/* @ Agent Selector */}
            <div className="relative flex items-center rounded-lg border border-border-subtle bg-canvas px-2">
              <AtSign
                className="h-3.5 w-3.5 shrink-0 text-mint"
                strokeWidth={1.75}
              />
              <select
                aria-label="Select Agent"
                value={selectedAgent ?? ""}
                onChange={(e) => onSelectAgent(e.target.value || null)}
                disabled={sending}
                className="h-8 appearance-none bg-transparent pl-1.5 pr-5 text-xs font-medium text-primary outline-none"
              >
                <option value="" className="bg-surface text-primary">
                  General Chat
                </option>
                {enabledAgents.map((a) => (
                  <option
                    key={a.name}
                    value={a.name}
                    className="bg-surface text-primary"
                  >
                    {a.name}
                    {a.imageModel ? " (Image)" : ""}
                  </option>
                ))}
              </select>
              <ChevronDown
                className="pointer-events-none -ml-4 h-3.5 w-3.5 text-muted"
                strokeWidth={1.75}
              />
            </div>

            {/* Model Selector (General Chat) */}
            <div className="relative flex items-center rounded-lg border border-border-subtle bg-canvas px-2.5">
              <select
                aria-label="Select Model"
                value={selectedModel}
                onChange={(e) => setSelectedModel(e.target.value)}
                disabled={sending || Boolean(activeAgent)}
                title={
                  activeAgent
                    ? "Agent configuration controls its own model"
                    : "Override model for General Chat"
                }
                className="h-8 appearance-none bg-transparent pr-5 font-mono text-[11px] text-secondary outline-none disabled:opacity-50"
              >
                <option value="" className="bg-surface text-primary">
                  Auto (
                  {localOnlyActive
                    ? routing?.localInference ?? "ollama/llama3.2"
                    : models?.primary ?? "primary"}
                  )
                </option>
                {modelChoices.map((m) => (
                  <option
                    key={m}
                    value={m}
                    className="bg-surface text-primary"
                  >
                    {m}
                  </option>
                ))}
              </select>
              <ChevronDown
                className="pointer-events-none -ml-4 h-3.5 w-3.5 text-muted"
                strokeWidth={1.75}
              />
            </div>

            {localOnlyActive && (
              <span className="inline-flex items-center gap-1 rounded-full border border-mint/30 bg-mint-bg px-2 py-0.5 text-[11px] font-medium text-mint">
                <Lock className="h-3 w-3" strokeWidth={1.75} />
                <span>Local-only</span>
              </span>
            )}
          </div>

          <button
            type="button"
            onClick={() => void submitPrompt(draft)}
            disabled={sending || !draft.trim()}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg bg-mint px-3 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <ArrowUp className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>{sending ? "Running…" : "Send"}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
