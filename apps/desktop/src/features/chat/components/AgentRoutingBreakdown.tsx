import { useId, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { AgentSummary, RoutingDecision } from "../../../types";
import { formatAgentDisplayName } from "../chat";
import { TraceItems, TraceRow, traceLinkClass } from "./AgentTraceRow";

function finiteScore(score: number | null | undefined) {
  return typeof score === "number" && Number.isFinite(score) ? score : undefined;
}

export function AgentRoutingBreakdown({
  decision, agents,
}: {
  decision: RoutingDecision;
  agents: AgentSummary[];
}) {
  const id = useId();
  const [expanded, setExpanded] = useState(false);
  const selectedId = decision.selectedAgentId;
  const scoreEntries = (decision.scores ?? []).filter(({ score }) => Number.isFinite(score));
  const generalScore = finiteScore(decision.generalChatScore);
  const nameFor = (agentId: string) => redactSecrets(
    (selectedId === agentId && decision.selectedAgentName) ||
    agents.find((agent) => agent.name === agentId)?.displayName || formatAgentDisplayName(agentId),
  );
  const winnerEntry = scoreEntries.find(({ agent_id }) => selectedId === agent_id);
  const winnerName = selectedId ? nameFor(selectedId) : decision.selectedAgentName
    ? redactSecrets(decision.selectedAgentName)
    : decision.source === "general_fallback" || generalScore !== undefined ? "General chat" : undefined;
  const winnerScore = selectedId || decision.selectedAgentName
    ? finiteScore(decision.winnerScore) ?? winnerEntry?.score : generalScore;

  const alternatives = scoreEntries
    .filter(({ agent_id }) => selectedId !== agent_id)
    .map((entry) => ({ id: entry.agent_id, name: nameFor(entry.agent_id), score: entry.score, reason: entry.reason }));
  if (selectedId && generalScore !== undefined) {
    alternatives.push({ id: "", name: "General chat", score: generalScore, reason: "" });
  }
  alternatives.sort((left, right) => right.score - left.score);
  const visible = alternatives.filter(({ score }) => score.toFixed(2) !== "0.00");
  const zeroScores = alternatives.length - visible.length;
  const candidateById = new Map((decision.candidates ?? []).map((candidate) => [candidate.agentId, candidate]));
  const scoreById = new Map(scoreEntries.map((entry) => [entry.agent_id, entry]));
  const detailedIds = [...new Set([...scoreById.keys(), ...candidateById.keys()])];
  const hasDetails = decision.reason || decision.decisionModelUsed || detailedIds.length > 0 || zeroScores > 0 ||
    finiteScore(decision.runnerUpScore) !== undefined || decision.candidateCount > 0;
  const latency = finiteScore(decision.latencyMs);
  const latencyLabel = latency === undefined ? undefined : latency >= 1000
    ? `${(latency / 1000).toLocaleString(undefined, { maximumFractionDigits: 1 })}s`
    : `${latency}ms`;
  const isFastPath = decision.source === "general_fallback"
    && !decision.decisionModelUsed
    && decision.candidateCount === 0
    && generalScore === 1;

  return (
    <TraceRow label="Routing">
      <TraceItems>
        {winnerName && (
          <span className="text-secondary">
            {winnerName}
            {!isFastPath && winnerScore !== undefined && (
              <> <span title={String(winnerScore)} className="font-mono text-mint tabular-nums">{winnerScore.toFixed(2)}</span></>
            )}
          </span>
        )}
        {isFastPath ? <span>fast path</span> : decision.userIntent && <span>{decision.userIntent}</span>}
        {latencyLabel && <span title={`${latency} ms`} className="font-mono tabular-nums">{latencyLabel}</span>}
        {visible.map(({ id: candidateId, name, score }) => (
          <span key={candidateId} title={String(score)}>{name} <span className="font-mono tabular-nums">{score.toFixed(2)}</span></span>
        ))}
        {hasDetails && (
          <button type="button" aria-controls={id} aria-expanded={expanded} onClick={() => setExpanded(!expanded)} className={traceLinkClass}>
            {zeroScores > 0 ? <><span className="font-mono tabular-nums">+{zeroScores}</span> {zeroScores === 1 ? "other" : "others"}</> : "Details"}
          </button>
        )}
      </TraceItems>
      {hasDetails && (
        <ul id={id} hidden={!expanded} aria-label="Routing details" className="mt-0.5 font-mono text-muted tabular-nums">
          <li>{decision.source.replace(/_/g, " ")}</li>
          {decision.decisionModelUsed && <li className="wrap-anywhere">Model {redactSecrets(decision.decisionModelUsed)}</li>}
          {decision.reason && <li className="wrap-anywhere">{redactSecrets(decision.reason)}</li>}
          {finiteScore(decision.runnerUpScore) !== undefined && <li>Runner-up score {decision.runnerUpScore}</li>}
          {decision.candidateCount > 0 && <li>{decision.candidateCount} retrieved</li>}
          {detailedIds.map((candidateId) => {
            const score = scoreById.get(candidateId);
            const candidate = candidateById.get(candidateId);
            return (
              <li key={candidateId} className="wrap-anywhere">
                {nameFor(candidateId)}{score && ` ${score.score.toFixed(2)}`}
                {score?.reason && ` · ${redactSecrets(score.reason)}`}
                {finiteScore(candidate?.confidence) !== undefined && ` · confidence ${candidate?.confidence}`}
                {finiteScore(candidate?.retrievalScore) !== undefined && ` · retrieval ${candidate?.retrievalScore}`}
              </li>
            );
          })}
          {selectedId && generalScore?.toFixed(2) === "0.00" && <li>General chat {generalScore.toFixed(2)}</li>}
        </ul>
      )}
    </TraceRow>
  );
}
