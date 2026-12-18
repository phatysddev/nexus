import { BookOpen, ChevronRight, Wrench } from "lucide-react";
import { formatUsd } from "../../../lib/format";
import { type UiMessage } from "../chat";

export function ExecutionSummary({ msg }: { msg: UiMessage }) {
  const pipelineLabel = msg.imageModel
    ? `${msg.model ?? "-"} → ${msg.imageModel}`
    : (msg.model ?? "-");
  return (
    <details className="group mt-3 border-t border-border-subtle pt-2.5 text-[11px] text-secondary">
      <summary className="flex cursor-pointer list-none items-center gap-1.5 select-none text-muted hover:text-secondary">
        <ChevronRight
          className="h-3.5 w-3.5 transition-transform group-open:rotate-90"
          strokeWidth={1.75}
        />
        <span className="font-medium">
          Agent execution summary
        </span>
        <span className="truncate font-mono text-[10px] text-muted">
          {pipelineLabel}
        </span>
        {msg.costUsd !== undefined && (
          <span className="ml-auto shrink-0 font-mono text-secondary tabular-nums">
            {formatUsd(msg.costUsd, 4)}
          </span>
        )}
      </summary>

      <div className="mt-2.5 space-y-3 rounded-lg border border-border-subtle bg-canvas p-3">
        {/* Model Pipeline, Tier, Tokens & Cost */}
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">
              Model Pipeline
            </div>
            <div className="mt-0.5 break-all font-mono text-primary">
              {pipelineLabel}
            </div>
          </div>
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">
              Tier
            </div>
            <div className="mt-0.5 font-mono text-primary">
              {msg.tier ?? "primary"}
            </div>
          </div>
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">
              Tokens (In / Cached / Out)
            </div>
            <div className="mt-0.5 font-mono text-primary tabular-nums">
              {msg.inputTokens ?? 0} / {msg.cachedTokens ?? 0} /{" "}
              {msg.outputTokens ?? 0}
            </div>
          </div>
          <div>
            <div className="text-[10px] uppercase tracking-wider text-muted">
              Est. Cost (USD)
            </div>
            <div className="mt-0.5 font-mono text-mint tabular-nums">
              {formatUsd((msg.costUsd ?? 0), 5)}
            </div>
          </div>
        </div>

        {/* Referenced Personal Brain Citation Chips */}
        <div className="border-t border-border-subtle pt-2.5">
          <div className="mb-1.5 text-[10px] uppercase tracking-wider text-muted">
            Referenced Personal Brain
          </div>
          {msg.brainSources && msg.brainSources.length > 0 ? (
            <div className="flex flex-wrap gap-1.5">
              {msg.brainSources.map((src) => (
                <span
                  key={src}
                  className="inline-flex items-center gap-1 rounded-full border border-border-subtle bg-surface px-2.5 py-0.5 font-mono text-[11px] text-secondary"
                >
                  <BookOpen
                    className="h-3 w-3 text-mint"
                    strokeWidth={1.75}
                  />
                  {src}
                </span>
              ))}
            </div>
          ) : (
            <span className="text-[11px] text-muted">
              No Personal Brain files referenced
            </span>
          )}
        </div>

        {/* Executed MCP Tool Calls */}
        {msg.toolCalls && msg.toolCalls.length > 0 && (
          <div className="border-t border-border-subtle pt-2.5">
            <div className="mb-1.5 text-[10px] uppercase tracking-wider text-muted">
              MCP Tool Calls
            </div>
            <div className="flex flex-wrap gap-1.5">
              {msg.toolCalls.map((tc, idx) => (
                <span
                  key={`${tc.serverId}-${tc.toolName}-${idx}`}
                  className="inline-flex items-center gap-1.5 rounded-full border border-border-subtle bg-surface px-2.5 py-0.5 font-mono text-[11px] text-secondary"
                >
                  <Wrench
                    className="h-3 w-3 text-mint"
                    strokeWidth={1.75}
                  />
                  <span>
                    {tc.serverId}:{tc.toolName}
                  </span>
                  <span className="text-mint">
                    ({tc.status})
                  </span>
                </span>
              ))}
            </div>
          </div>
        )}

        {/* Enhanced Image Prompt */}
        {msg.enhancedPrompt && (
          <div className="border-t border-border-subtle pt-2.5">
            <div className="mb-1 text-[10px] uppercase tracking-wider text-muted">
              Enhanced Image Prompt
            </div>
            <p className="leading-relaxed text-secondary">
              {msg.enhancedPrompt}
            </p>
          </div>
        )}
      </div>
    </details>
  );
}
