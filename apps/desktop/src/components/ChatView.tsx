import { useEffect, useRef, useState } from "react";
import type { AgentSummary } from "../lib/nexus";

export interface UiMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  agent?: string;
  model?: string;
  imageModel?: string | null;
  enhancedPrompt?: string | null;
  imageDataUrl?: string | null;
  artifactPath?: string | null;
  costUsd?: number;
  fellBack?: boolean;
}

interface ChatViewProps {
  agents: AgentSummary[];
  selectedAgent: string | null;
  onSelectAgent: (name: string | null) => void;
  messages: UiMessage[];
  sending: boolean;
  onSend: (prompt: string) => Promise<void>;
  onRevealArtifact: (path: string) => void;
  onClearChat: () => void;
}

export function ChatView({
  agents,
  selectedAgent,
  onSelectAgent,
  messages,
  sending,
  onSend,
  onRevealArtifact,
  onClearChat,
}: ChatViewProps) {
  const [draft, setDraft] = useState("");
  const endRef = useRef<HTMLDivElement | null>(null);

  const activeAgent = agents.find((a) => a.name === selectedAgent) ?? null;

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages.length, sending]);

  async function submit(text: string) {
    const trimmed = text.trim();
    if (!trimmed || sending) return;
    setDraft("");
    await onSend(trimmed);
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void submit(draft);
    }
  }

  const starterPrompt =
    activeAgent?.name === "pixel-gen-style"
      ? "Create a Pixel Art mage character for my game"
      : "Summarize what you know about me from my Personal Brain.";

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col">
      {/* Header */}
      <header className="flex items-center justify-between gap-4 border-b border-neutral-800/80 px-6 py-3.5">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <h1 className="truncate text-sm font-semibold text-neutral-100">
              {activeAgent ? `@${activeAgent.name}` : "NEXUS General Chat"}
            </h1>
            {activeAgent?.imageModel && (
              <span className="rounded-md border border-violet-500/30 bg-violet-500/10 px-1.5 py-0.5 text-[10px] font-medium text-violet-300">
                Image Gen
              </span>
            )}
            {activeAgent?.tier && (
              <span className="rounded-md border border-neutral-700 bg-neutral-800/80 px-1.5 py-0.5 text-[10px] text-neutral-300">
                tier: {activeAgent.tier}
              </span>
            )}
          </div>
          <p className="mt-0.5 truncate text-xs text-neutral-400">
            {activeAgent
              ? activeAgent.description || "Specialized file-based NEXUS agent"
              : "Provider-independent assistant backed by your Personal Brain & Budget Guard."}
          </p>
        </div>

        {messages.length > 0 && (
          <button
            type="button"
            onClick={onClearChat}
            disabled={sending}
            className="shrink-0 rounded-lg border border-neutral-800 bg-neutral-900 px-2.5 py-1.5 text-xs text-neutral-300 transition hover:border-neutral-700 hover:bg-neutral-800 disabled:opacity-50"
          >
            New Chat
          </button>
        )}
      </header>

      {/* Messages */}
      <div className="flex-1 space-y-4 overflow-y-auto px-6 py-5">
        {messages.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-center">
            <div className="max-w-md space-y-3 rounded-2xl border border-neutral-800 bg-neutral-900/50 p-6">
              <p className="text-sm font-medium text-neutral-200">
                {activeAgent
                  ? `Ready to run @${activeAgent.name}`
                  : "Start a conversation with NEXUS"}
              </p>
              <p className="text-xs leading-relaxed text-neutral-400">
                {activeAgent?.imageModel
                  ? "Prompts are enhanced against your Game Art Bible, generated via your configured image model, and saved to ~/.config/nexus/artifacts."
                  : "Messages automatically route across OpenAI & Gemini with budget-aware auto-downgrade and failover."}
              </p>
              <button
                type="button"
                onClick={() => void submit(starterPrompt)}
                disabled={sending}
                className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-500/30 bg-indigo-500/15 px-3 py-1.5 text-xs font-medium text-indigo-200 transition hover:bg-indigo-500/25 disabled:opacity-50"
              >
                Try: “{starterPrompt}”
              </button>
            </div>
          </div>
        ) : (
          messages.map((msg) => {
            const isUser = msg.role === "user";
            return (
              <div
                key={msg.id}
                className={`flex flex-col ${isUser ? "items-end" : "items-start"}`}
              >
                <div
                  className={`max-w-[82%] rounded-2xl px-4 py-3 text-sm leading-relaxed ${
                    isUser
                      ? "bg-indigo-600 text-white"
                      : "border border-neutral-800 bg-neutral-900 text-neutral-100"
                  }`}
                >
                  {msg.agent && (
                    <div className="mb-1 text-[11px] font-medium text-indigo-300">
                      @{msg.agent}
                    </div>
                  )}

                  <p className="whitespace-pre-wrap">{msg.content}</p>

                  {msg.imageDataUrl && (
                    <div className="mt-3 overflow-hidden rounded-xl border border-neutral-800 bg-neutral-950">
                      <img
                        src={msg.imageDataUrl}
                        alt={msg.enhancedPrompt ?? "Generated asset"}
                        className="max-h-96 w-full object-contain bg-[radial-gradient(#262626_1px,transparent_1px)] [background-size:12px_12px]"
                      />
                      <div className="space-y-2 border-t border-neutral-800 p-3 text-xs">
                        {msg.enhancedPrompt && (
                          <details className="text-neutral-400">
                            <summary className="cursor-pointer select-none font-medium text-neutral-300 hover:text-neutral-100">
                              Enhanced Prompt
                            </summary>
                            <p className="mt-1.5 leading-relaxed text-neutral-400">
                              {msg.enhancedPrompt}
                            </p>
                          </details>
                        )}
                        {msg.artifactPath && (
                          <div className="flex items-center justify-between gap-2 pt-0.5">
                            <span
                              className="truncate font-mono text-[11px] text-neutral-400"
                              title={msg.artifactPath}
                            >
                              {msg.artifactPath}
                            </span>
                            <button
                              type="button"
                              onClick={() => onRevealArtifact(msg.artifactPath!)}
                              className="shrink-0 rounded-md border border-neutral-700 bg-neutral-800 px-2 py-1 text-[11px] font-medium text-neutral-200 transition hover:bg-neutral-700"
                            >
                              Reveal
                            </button>
                          </div>
                        )}
                      </div>
                    </div>
                  )}
                </div>

                {!isUser && (msg.model || msg.costUsd !== undefined) && (
                  <div className="mt-1 flex flex-wrap items-center gap-2 px-1 text-[11px] text-neutral-500">
                    {msg.model && <span className="font-mono">{msg.model}</span>}
                    {msg.imageModel && (
                      <span className="font-mono">+ {msg.imageModel}</span>
                    )}
                    {msg.costUsd !== undefined && (
                      <span className="tabular-nums">
                        ${msg.costUsd.toFixed(4)}
                      </span>
                    )}
                    {msg.fellBack && (
                      <span className="rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] text-amber-300">
                        fallback
                      </span>
                    )}
                  </div>
                )}
              </div>
            );
          })
        )}

        {sending && (
          <div className="flex items-start">
            <div className="rounded-2xl border border-neutral-800 bg-neutral-900 px-4 py-3 text-xs text-neutral-400">
              {activeAgent?.imageModel
                ? `Running @${activeAgent.name} (enhancing prompt & generating image)…`
                : "Thinking…"}
            </div>
          </div>
        )}
        <div ref={endRef} />
      </div>

      {/* Composer */}
      <div className="border-t border-neutral-800/80 bg-neutral-950/90 px-6 py-4">
        <div className="rounded-2xl border border-neutral-800 bg-neutral-900/90 p-2.5 focus-within:border-indigo-500/60">
          <div className="mb-2 flex items-center justify-between gap-2 px-1">
            <label className="flex items-center gap-2 text-xs text-neutral-400">
              <span>Agent:</span>
              <select
                value={selectedAgent ?? ""}
                onChange={(e) => onSelectAgent(e.target.value || null)}
                disabled={sending}
                className="rounded-lg border border-neutral-700 bg-neutral-800 px-2 py-1 text-xs font-medium text-neutral-100 outline-none focus:border-indigo-500"
              >
                <option value="">General Chat (NEXUS)</option>
                {agents.map((a) => (
                  <option key={a.name} value={a.name}>
                    @{a.name}
                    {a.imageModel ? " • Image" : ""}
                  </option>
                ))}
              </select>
            </label>
            <span className="text-[11px] text-neutral-500">
              Enter to send · Shift+Enter for newline
            </span>
          </div>

          <div className="flex items-end gap-2">
            <textarea
              rows={2}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={handleKeyDown}
              disabled={sending}
              placeholder={
                activeAgent
                  ? `Message @${activeAgent.name}…`
                  : "Ask NEXUS anything…"
              }
              className="max-h-40 min-h-[44px] flex-1 resize-none bg-transparent px-2 py-1.5 text-sm text-neutral-100 placeholder-neutral-500 outline-none disabled:opacity-60"
            />
            <button
              type="button"
              onClick={() => void submit(draft)}
              disabled={sending || !draft.trim()}
              className="shrink-0 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white transition hover:bg-indigo-500 disabled:cursor-not-allowed disabled:opacity-40"
            >
              {sending ? "Running…" : "Send"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
