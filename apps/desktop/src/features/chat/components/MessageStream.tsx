import { EyeOff, Sparkles } from "lucide-react";
import { formatAgentDisplayName } from "../chat";
import { type ChatModel } from "../hooks/useChat";
import { ApprovalNotice } from "./ApprovalNotice";
import { CitationChips } from "./CitationChips";
import { ExecutionSummary } from "./ExecutionSummary";
import { GoalExecutionCard } from "./GoalExecutionCard";
import { ImageArtifactCard } from "./ImageArtifactCard";
import { MarkdownMessage } from "./MarkdownMessage";

export function MessageStream({ model }: { model: ChatModel }) {
  const {
    temporaryChat, expandSummaryByDefault, messages, sending, endRef,
    activeAgent, headerImageModel, starterPrompt, submitPrompt,
  } = model;
  return (
    <div className="flex-1 overflow-y-auto px-6 py-6">
      <div className="mx-auto max-w-3xl space-y-5">
        {messages.length === 0 ? (
          <div className="flex min-h-[360px] flex-col items-center justify-center">
            <div className="w-full max-w-lg rounded-xl border border-border-subtle bg-surface p-6 text-center">
              <div className="mx-auto flex h-10 w-10 items-center justify-center rounded-full border border-mint/40 bg-mint-bg">
                {temporaryChat ? (
                  <EyeOff className="h-4 w-4 text-mint" strokeWidth={1.75} />
                ) : (
                  <Sparkles className="h-4 w-4 text-mint" strokeWidth={1.75} />
                )}
              </div>

              <h1 className="mt-4 text-lg font-semibold tracking-tight text-primary">
                {activeAgent
                  ? `Ready to run @${activeAgent.name}`
                  : "Ask NEXUS anything"}
              </h1>
              <p className="mx-auto mt-1.5 max-w-md text-[13px] leading-relaxed text-secondary">
                {temporaryChat
                  ? "Temporary Chat is active. Messages in this thread will not be persisted to SQLite or Personal Brain."
                  : headerImageModel
                    ? "Enhances prompts with your Art Bible, generates assets via your configured image model, and saves PNG artifacts locally."
                    : "Routes across OpenAI & Gemini with Personal Brain context, prompt caching, and monthly budget enforcement."}
              </p>

              <button
                type="button"
                onClick={() => void submitPrompt(starterPrompt)}
                disabled={sending}
                className="mt-5 inline-flex items-center gap-2 rounded-lg border border-mint/30 bg-mint-bg px-3.5 py-2 text-xs font-medium text-mint transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                <Sparkles className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Try: “{starterPrompt}”</span>
              </button>
            </div>
          </div>
        ) : (
          messages.map((msg) => {
            const isUser = msg.role === "user";

            if (isUser) {
              return (
                <div key={msg.id} className="flex flex-col items-end">
                  <div className="max-w-[82%] rounded-xl border border-border-strong bg-surface-elevated px-4 py-3 text-[13px] leading-relaxed text-primary">
                    {msg.agent && (
                      <div className="mb-1 font-mono text-[11px] font-medium text-mint">
                        @{msg.agent}
                      </div>
                    )}
                    <p className="whitespace-pre-wrap">{msg.content}</p>
                  </div>
                </div>
              );
            }

            return (
              <div key={msg.id} className="space-y-2.5">
                {/* Agent Routing Banner */}
                {(msg.agent || msg.model) && (
                  <div className="inline-flex flex-wrap items-center gap-2 rounded-full border border-border-subtle bg-surface px-3 py-1 text-[11px] text-secondary">
                    <Sparkles className="h-3 w-3 text-mint" strokeWidth={1.75} />
                    <span>
                      {msg.agent
                        ? `${formatAgentDisplayName(msg.agent)} agent selected`
                        : "NEXUS Router"}
                    </span>
                    {msg.statusMessage && (
                      <>
                        <span className="text-muted">·</span>
                        <span className="text-mint">{msg.statusMessage}</span>
                      </>
                    )}
                    {msg.model && (
                      <>
                        <span className="text-muted">·</span>
                        <span className="font-mono text-primary">
                          {msg.model}
                        </span>
                      </>
                    )}
                    {msg.imageModel && (
                      <>
                        <span className="text-muted">→</span>
                        <span className="font-mono text-mint">
                          {msg.imageModel}
                        </span>
                      </>
                    )}
                    {msg.fellBack && (
                      <span className="rounded-full bg-amber-bg px-1.5 py-0.5 text-[10px] font-medium text-amber">
                        fallback
                      </span>
                    )}
                  </div>
                )}

                {/* Assistant Body */}
                <div className="rounded-xl border border-border-subtle bg-surface px-4 py-3.5 text-[13px] leading-relaxed text-primary">
                  <MarkdownMessage content={msg.content} />

                  {/* Multi-Agent Goal Execution Plan Card */}
                  <GoalExecutionCard model={model} msg={msg} />

                  {/* Awaiting Approval Card */}
                  <ApprovalNotice model={model} msg={msg} />

                  {/* Source Citation Chips */}
                  <CitationChips msg={msg} />

                  {/* Generated Image Artifact Card */}
                  <ImageArtifactCard model={model} msg={msg} />

                  {/* Collapsible Agent execution summary */}
                  <ExecutionSummary msg={msg} defaultOpen={expandSummaryByDefault} />
                </div>
              </div>
            );
          })
        )}

        {sending && (
          <div className="inline-flex items-center gap-2 rounded-xl border border-border-subtle bg-surface px-4 py-2.5 text-xs text-secondary">
            <span className="h-2 w-2 animate-pulse rounded-full bg-mint" />
            <span>
              {headerImageModel
                ? `Running @${activeAgent?.name} via ${headerImageModel}…`
                : activeAgent?.name === "my-subscription"
                  ? "My Subscription agent selected · Analyzing authorized Gmail receipts…"
                  : activeAgent
                    ? `${formatAgentDisplayName(activeAgent.name)} agent selected · Processing request…`
                    : "Routing request…"}
            </span>
          </div>
        )}

        <div ref={endRef} />
      </div>
    </div>
  );
}
