import { Sparkles } from "lucide-react";
import { Select } from "../../../components/ui";
import { formatAgentDisplayName } from "../chat";
import { type ChatModel } from "../hooks/useChat";
import { ApprovalNotice } from "./ApprovalNotice";
import { CitationChips } from "./CitationChips";
import { CompanionBriefing } from "./CompanionBriefing";
import { ExecutionSummary } from "./ExecutionSummary";
import { GoalExecutionCard } from "./GoalExecutionCard";
import { ImageArtifactCard } from "./ImageArtifactCard";
import { MarkdownMessage } from "./MarkdownMessage";
import { RoutingBanner } from "./RoutingDetails";
import { TimelineTime } from "./TimelineTime";

export function MessageStream({ model, runtimeOnline }: { model: ChatModel; runtimeOnline: boolean }) {
  const {
    expandSummaryByDefault, messages, sending, endRef, activeAgent, headerImageModel,
  } = model;
  return (
    <div className="flex-1 overflow-y-auto px-6 py-6">
      <div className="mx-auto max-w-[700px] space-y-6">
        {messages.length === 0 && !sending && <CompanionBriefing model={model} runtimeOnline={runtimeOnline} />}
        {messages.map((msg, index) => {
            const isUser = msg.role === "user";
            const previousTime = messages[index - 1]?.createdAt;
            const showTime = msg.createdAt && (!previousTime || msg.createdAt - previousTime >= 5 * 60 * 1000);

            if (isUser) {
              return (
                <div key={msg.id} className="space-y-5">
                  {showTime && <TimelineTime timestamp={msg.createdAt!} />}
                  <div className="flex flex-col items-end">
                  <div className="max-w-[82%] rounded-xl border border-border-strong bg-surface-elevated px-4 py-3 text-[13px] leading-relaxed text-primary">
                    {msg.agent && (
                      <div className="mb-1 font-mono text-[11px] font-medium text-mint">
                        @{msg.agent}
                      </div>
                    )}
                    <p className="whitespace-pre-wrap">{msg.content}</p>
                  </div>
                  </div>
                </div>
              );
            }

            return (
              <div key={msg.id} className="space-y-2.5">
                {showTime && <TimelineTime timestamp={msg.createdAt!} />}
                {/* Agent Routing Banner */}
                {msg.routingDecision && (
                  <RoutingBanner decision={msg.routingDecision}
                    onGeneral={!sending && msg.sourcePrompt &&
                      ["decision_model", "local_vector"].includes(msg.routingDecision.source)
                      ? () => void model.submitPrompt(msg.sourcePrompt ?? "", { general: true })
                      : undefined} />
                )}
                {!msg.routingDecision && (msg.agent || msg.model) && (
                  <div className="inline-flex flex-wrap items-center gap-2 px-1 text-[11px] text-muted">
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
                      <span className="text-amber">
                        fallback
                      </span>
                    )}
                  </div>
                )}

                {/* Assistant Body */}
                <div className="px-1 py-2 text-[13px] leading-relaxed text-primary">
                  <MarkdownMessage content={msg.content} />
                  {msg.needsProject && model.projects.length > 0 && (
                    <div className="mt-2.5 flex max-w-xs items-center gap-2 text-xs text-secondary">
                      <span className="shrink-0">Project workspace</span>
                      <Select
                        ariaLabel="Project workspace"
                        size="sm"
                        value=""
                        placeholder="Choose a project"
                        disabled={sending}
                        onChange={(projectId) =>
                          void model.submitPrompt(msg.sourcePrompt ?? "", {
                            agent: msg.agent,
                            projectId,
                          })
                        }
                        options={model.projects.map((project) => ({
                          value: project.id,
                          label: project.name,
                        }))}
                      />
                    </div>
                  )}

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
          })}

        {sending && model.pendingRoute?.selectedAgentId && (
          <RoutingBanner decision={model.pendingRoute} running />
        )}
        {sending && !model.pendingRoute?.selectedAgentId && (
          <div className="inline-flex items-center gap-2 px-1 py-2 text-xs text-secondary">
            <span className="h-2 w-2 animate-pulse rounded-full bg-mint" />
            <span>
              {headerImageModel
                ? `Running @${activeAgent?.name} via ${headerImageModel}…`
                : activeAgent
                    ? `${formatAgentDisplayName(activeAgent.name)} agent selected · Processing request…`
                    : model.pendingRoute ? "Preparing general reply…" : "Routing request…"}
            </span>
          </div>
        )}

        <div ref={endRef} />
      </div>
    </div>
  );
}
