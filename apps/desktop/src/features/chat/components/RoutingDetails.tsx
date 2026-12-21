import { Sparkles } from "lucide-react";
import type { RoutingDecision } from "../../../types/chat";
import { formatAgentDisplayName } from "../chat";

const INTENT_LABELS: Record<NonNullable<RoutingDecision["userIntent"]>, string> = {
  informational_advice: "Informational advice",
  generate_visual_asset: "Generate a visual asset",
  execute_tool_workflow: "Execute a tool workflow",
  code_workspace_task: "Code workspace task",
  general_conversation: "General conversation",
};

export function RoutingBanner({
  decision, running, onGeneral,
}: {
  decision: RoutingDecision;
  running?: boolean;
  onGeneral?: () => void;
}) {
  if (!decision.selectedAgentName) return null;
  const score = decision.winnerScore;
  return (
    <div className="flex flex-wrap items-center gap-2 text-[11px] text-secondary">
      <span className="inline-flex items-center gap-1.5 rounded-full border border-border-subtle bg-surface px-2.5 py-1">
        <Sparkles className="h-3 w-3 text-mint" strokeWidth={1.75} />
        {formatAgentDisplayName(decision.selectedAgentName)} selected
        {score !== null && <span className="font-mono">({score.toFixed(2)})</span>}
        {running && <span className="text-mint">· Running</span>}
      </span>
      {onGeneral && (
        <button type="button" className="text-muted underline underline-offset-2 hover:text-primary" onClick={onGeneral}>
          Run as general chat
        </button>
      )}
    </div>
  );
}

export function RoutingScores({ decision }: { decision: RoutingDecision }) {
  const scoreById = new Map(decision.scores.map((entry) => [entry.agent_id, entry]));
  return (
    <div className="space-y-2 border-t border-border-subtle pt-2.5 text-[11px] text-secondary">
      <div className="font-medium text-primary">Routing scores</div>
      <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
        <dt className="text-muted">Detected intent</dt><dd>{decision.userIntent ? INTENT_LABELS[decision.userIntent] : "—"}</dd>
        <dt className="text-muted">General chat score</dt><dd className="tabular-nums">{decision.generalChatScore?.toFixed(2) ?? "—"}</dd>
        <dt className="text-muted">Decision model</dt><dd className="break-all">{decision.decisionModelUsed ?? "—"}</dd>
        <dt className="text-muted">RAG candidates</dt><dd>{decision.candidateCount}</dd>
        <dt className="text-muted">Latency</dt><dd>{decision.latencyMs} ms</dd>
        <dt className="text-muted">Reason</dt><dd className="break-words">{decision.reason}</dd>
      </dl>
      {decision.candidates.length > 0 && (
        <table className="w-full text-left">
          <thead>
            <tr className="text-muted">
              <th scope="col">Agent</th><th scope="col">Local match</th><th scope="col">Score</th>
            </tr>
          </thead>
          <tbody>
            {decision.candidates.map((candidate) => {
              const entry = scoreById.get(candidate.agentId);
              return (
                <tr key={candidate.agentId} className="border-t border-border-subtle">
                  <td className="py-1 font-mono break-all">{candidate.agentId}</td>
                  <td className="tabular-nums">{candidate.retrievalScore.toFixed(2)}</td>
                  <td className="tabular-nums" title={entry?.reason}>
                    {entry?.score.toFixed(2) ?? "—"}
                    {candidate.agentId === decision.selectedAgentId && <span className="text-mint"> (selected)</span>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}
