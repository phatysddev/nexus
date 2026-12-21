import { useState } from "react";
import { BookOpen, ChevronRight, Wrench } from "lucide-react";
import { formatUsd } from "../../../lib/format";
import { type BrainMatchMode } from "../../../types";
import { type UiMessage } from "../chat";
import { RoutingScores } from "./RoutingDetails";

const MATCH_MODE_LABEL: Record<BrainMatchMode, string> = {
  hybrid: "Hybrid",
  vector: "Vector",
  keyword: "Keyword",
};

export function ExecutionSummary({
  msg,
  defaultOpen = false,
}: {
  msg: UiMessage;
  defaultOpen?: boolean;
}) {
  const [expandedCitationIdx, setExpandedCitationIdx] = useState<number | null>(
    null,
  );
  const pipelineLabel = msg.imageModel
    ? `${msg.model ?? "-"} → ${msg.imageModel}`
    : (msg.model ?? "-");
  return (
    <details
      open={defaultOpen}
      className="group mt-3 border-t border-border-subtle pt-2.5 text-[11px] text-secondary"
    >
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
        {msg.routingDecision && <RoutingScores decision={msg.routingDecision} />}
        {/* Model Pipeline, Tier, Tokens & Cost */}
        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Model Pipeline
            </div>
            <div className="mt-0.5 break-all font-mono text-primary">
              {pipelineLabel}
            </div>
          </div>
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Tier
            </div>
            <div className="mt-0.5 font-mono text-primary">
              {msg.tier ?? "primary"}
            </div>
          </div>
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Tokens (In / Cached / Out)
            </div>
            <div className="mt-0.5 font-mono text-primary tabular-nums">
              {msg.inputTokens ?? 0} / {msg.cachedTokens ?? 0} /{" "}
              {msg.outputTokens ?? 0}
            </div>
          </div>
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Est. Cost (USD)
            </div>
            <div className="mt-0.5 font-mono text-mint tabular-nums">
              {formatUsd((msg.costUsd ?? 0), 5)}
            </div>
          </div>
        </div>

        {/* Referenced Personal Brain Citation Chips */}
        <div className="border-t border-border-subtle pt-2.5">
          <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
            Referenced Personal Brain
          </div>
          {msg.brainCitations && msg.brainCitations.length > 0 ? (
            <div className="space-y-1.5">
              <div className="flex flex-wrap gap-1.5">
                {msg.brainCitations.map((cit, idx) => {
                  const isOpen = expandedCitationIdx === idx;
                  const modeLabel = MATCH_MODE_LABEL[cit.matchMode];
                  return (
                    <button
                      key={`${cit.filePath}-${cit.heading}-${idx}`}
                      type="button"
                      title={`${cit.heading || cit.filePath} (${modeLabel} · ${cit.score.toFixed(2)}): ${cit.snippet}`}
                      onClick={() =>
                        setExpandedCitationIdx(isOpen ? null : idx)
                      }
                      className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] transition-colors ${
                        isOpen
                          ? "border-mint/40 bg-mint-bg text-primary"
                          : "border-border-subtle bg-surface text-secondary hover:border-border-strong hover:text-primary"
                      }`}
                    >
                      <BookOpen
                        className="h-3 w-3 text-mint"
                        strokeWidth={1.75}
                      />
                      <span className="font-mono">{cit.filePath}</span>
                      {cit.heading && (
                        <span className="text-muted">· {cit.heading}</span>
                      )}
                      <span className="rounded-full border border-border-subtle bg-canvas px-1.5 py-0 text-[9px] font-medium text-mint">
                        {modeLabel}
                      </span>
                    </button>
                  );
                })}
              </div>

              {expandedCitationIdx !== null &&
                msg.brainCitations[expandedCitationIdx] && (
                  <div className="rounded-lg border border-border-subtle bg-surface p-2.5 text-[11px]">
                    <div className="flex items-center justify-between gap-2 text-muted">
                      <span className="font-mono text-primary">
                        {msg.brainCitations[expandedCitationIdx].filePath}
                        {msg.brainCitations[expandedCitationIdx].heading
                          ? ` › ${msg.brainCitations[expandedCitationIdx].heading}`
                          : ""}
                      </span>
                      <span className="font-mono tabular-nums">
                        {MATCH_MODE_LABEL[
                          msg.brainCitations[expandedCitationIdx].matchMode
                        ]}{" "}
                        ·{" "}
                        {msg.brainCitations[expandedCitationIdx].score.toFixed(
                          2,
                        )}
                      </span>
                    </div>
                    <p className="mt-1 leading-relaxed text-secondary">
                      {msg.brainCitations[expandedCitationIdx].snippet}
                    </p>
                  </div>
                )}
            </div>
          ) : msg.brainSources && msg.brainSources.length > 0 ? (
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
            <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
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
            <div className="mb-1 text-[11px] font-semibold uppercase tracking-wider text-muted">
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
