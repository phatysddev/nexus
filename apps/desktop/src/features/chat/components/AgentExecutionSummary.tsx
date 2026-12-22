import { redactSecrets } from "../../../lib/redact";
import type { AgentSummary } from "../../../types";
import type { UiMessage } from "../chat";
import { AgentArtifactTrace } from "./AgentArtifactTrace";
import { AgentBrainReferences } from "./AgentBrainReferences";
import { AgentCopyButton } from "./AgentCopyButton";
import { AgentGovernanceTrace } from "./AgentGovernanceTrace";
import { AgentRoutingBreakdown } from "./AgentRoutingBreakdown";
import { TraceItems, TraceRow, traceLinkClass } from "./AgentTraceRow";

const numberFormat = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });
const timestampFormat = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const costFormat = new Intl.NumberFormat("en-US", {
  style: "currency", currency: "USD", minimumFractionDigits: 3, maximumFractionDigits: 8,
});
const cloudProviders = new Set(["openai", "gemini", "anthropic"]);

function ModelName({ model }: { model: string }) {
  return (
    <span className="font-mono text-secondary tabular-nums" title={redactSecrets(model)}>
      {redactSecrets(model.replace(/^[^/]+\//, ""))}
    </span>
  );
}

function tokenCount(value: number | undefined) {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

export function getExecutionDetails(message: UiMessage) {
  const models = [...new Set([message.imageModel, message.model].filter((model): model is string => Boolean(model)))];
  const input = tokenCount(message.inputTokens);
  const cached = tokenCount(message.cachedTokens);
  const output = tokenCount(message.outputTokens);
  const inputLabel = input !== undefined ? `${numberFormat.format(input)} in` : undefined;
  const cachedLabel = cached !== undefined ? `${numberFormat.format(cached)} cached` : undefined;
  const outputLabel = output !== undefined ? `${numberFormat.format(output)} out` : undefined;
  const tokenParts = [inputLabel, cachedLabel, outputLabel].filter(Boolean);
  // Cached tokens are already included in the input count.
  const total = input !== undefined && output !== undefined ? input + output : undefined;
  const tokenLabel = total !== undefined ? `${numberFormat.format(total)} tok`
    : [inputLabel, cached !== 0 && cachedLabel, outputLabel].filter(Boolean).join(" / ");
  const cost = typeof message.costUsd === "number" && Number.isFinite(message.costUsd)
    ? costFormat.format(message.costUsd) : undefined;
  const toolCount = message.toolCalls?.length ?? 0;
  const toolLabel = toolCount > 0 ? `${toolCount} ${toolCount === 1 ? "tool" : "tools"}` : undefined;
  const task = message.goalResult?.task;
  const duration = task?.startedAt != null && task.completedAt != null && task.completedAt >= task.startedAt
    ? `${numberFormat.format(task.completedAt - task.startedAt)}s`
    : typeof message.totalMs === "number" && Number.isFinite(message.totalMs)
      ? (message.totalMs >= 1000
        ? `${(message.totalMs / 1000).toLocaleString(undefined, { maximumFractionDigits: 1 })}s`
        : `${message.totalMs}ms`)
      : undefined;
  const ttft = typeof message.ttftMs === "number" && Number.isFinite(message.ttftMs)
    ? (message.ttftMs >= 1000
      ? `${(message.ttftMs / 1000).toLocaleString(undefined, { maximumFractionDigits: 1 })}s`
      : `${message.ttftMs}ms`)
    : undefined;
  const runIds = [...new Set([
    message.runId,
    ...(message.pendingApprovals ?? []).map((approval) => approval.runId),
    ...(message.goalResult?.runs ?? []).map((run) => run.id),
  ].filter((id): id is string => Boolean(id)))];
  const decision = message.routingDecision;
  const hasDecision = decision && (decision.userIntent || decision.decisionModelUsed || decision.scores?.length ||
    decision.candidates?.length || Number.isFinite(decision.generalChatScore) || Number.isFinite(decision.winnerScore) ||
    (decision.source !== "disabled" && (decision.reason || decision.selectedAgentId || decision.latencyMs > 0)));
  const hasTelemetry = Boolean(models.length || tokenParts.length || cost || duration || ttft || runIds.length || message.tier);
  if (!hasTelemetry && !toolLabel && !hasDecision && !message.statusMessage && !message.pendingApprovals?.length &&
    !message.brainSources?.length && !message.brainCitations?.length && !message.enhancedPrompt) return undefined;

  return { models, tokenParts, tokenLabel, cost, toolLabel, duration, ttft, runIds, hasTelemetry, decision: hasDecision ? decision : undefined };
}

export function AgentExecutionSummary({
  id, expanded, message, details, agents,
}: {
  id: string;
  expanded: boolean;
  message: UiMessage;
  details: NonNullable<ReturnType<typeof getExecutionDetails>>;
  agents: AgentSummary[];
}) {
  const { models, tokenParts, tokenLabel, cost, duration, ttft, runIds, decision, hasTelemetry } = details;
  const timestamp = message.createdAt && Number.isFinite(new Date(message.createdAt).getTime()) ? new Date(message.createdAt) : null;

  return (
    <dl
      id={id}
      hidden={!expanded}
      title={!hasTelemetry ? timestamp?.toLocaleString() : undefined}
      className="agent-execution-trace mt-2 mb-3 space-y-1.5 border-l border-border-subtle pl-3 text-[11.5px] leading-5"
    >
      {hasTelemetry && (
        <TraceRow label={models.length ? "Model" : "Run"}>
          <TraceItems>
            {models.flatMap((model) => {
              const provider = model.split("/")[0];
              const location = provider === "ollama" ? "Local" : cloudProviders.has(provider) ? "Cloud" : null;
              const enhancer = Boolean(message.imageModel && model === message.model && model !== message.imageModel);
              return [enhancer
                ? <span key={model}><span className="text-muted">prompt: </span><ModelName model={model} /></span>
                : <ModelName key={model} model={model} />, location && <span key={`${model}-location`}>{location}</span>];
            })}
            {tokenParts.length > 0 && (
              <span title={tokenParts.join(" / ")} className="font-mono tabular-nums">
                {tokenLabel || "Tokens"}
                <span className="sr-only"> ({tokenParts.join(" / ")})</span>
              </span>
            )}
            {cost && <span className="font-mono tabular-nums" title={`${message.costUsd} USD`}>{cost}</span>}
            {timestamp && (
              <time dateTime={timestamp.toISOString()} title={timestamp.toLocaleString()} className="font-mono tabular-nums">
                {timestampFormat.format(timestamp)}
              </time>
            )}
            {ttft && <span className="font-mono tabular-nums" title={`Time to first token: ${message.ttftMs} ms`}>TTFT {ttft}</span>}
            {duration && <span className="font-mono tabular-nums" title="Execution duration">{duration}</span>}
            {message.tier && <span>{redactSecrets(message.tier)} tier</span>}
            {runIds.map((runId) => (
              <AgentCopyButton key={runId} text={redactSecrets(runId)} label="Copy run ID" inlineLabel={`#${redactSecrets(runId)}`} />
            ))}
          </TraceItems>
        </TraceRow>
      )}
      {decision && <AgentRoutingBreakdown decision={decision} agents={agents} />}
      <AgentArtifactTrace message={message} />
      <AgentBrainReferences msg={message} />
      <AgentGovernanceTrace message={message} />
      {message.statusMessage && <TraceRow label="Status"><span className="wrap-anywhere text-muted">{redactSecrets(message.statusMessage)}</span></TraceRow>}
      {message.enhancedPrompt && (
        <TraceRow label="Prompt">
          <details>
            <summary className={`w-fit cursor-pointer select-none text-muted ${traceLinkClass}`}>Enhanced image prompt</summary>
            <p className="wrap-anywhere text-secondary">{redactSecrets(message.enhancedPrompt)}</p>
          </details>
        </TraceRow>
      )}
    </dl>
  );
}
